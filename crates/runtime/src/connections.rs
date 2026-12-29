//! Which of a map's members this one connects to (ADR 0022).
//!
//! Each member keeps about [`TARGET_SESSIONS`] sessions. With no more
//! others online than that, everyone connects to everyone. Above it, the
//! online members' addresses form a ring: each member dials the
//! [`RING_NEIGHBOURS`] after its own, which keeps the map in one piece, and
//! fills the rest with random online members. While it has too few, it also
//! tries addresses that aren't on the online list: its known peers and
//! those it has saved ([`HeardOf`]).
//!
//! This module only decides, from what the map's network task knows.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound::{Excluded, Unbounded};
use std::time::Duration;

use polarized_core::Timestamp;
use polarized_net::OnionAddr;
use tokio::sync::oneshot;
use tokio::time::Instant;

use crate::heard_of::HeardOf;
use crate::network::{Close, LiveGate, REDIAL_INTERVAL};
use crate::pace::Pace;
use crate::random_below;

/// How many live sessions a member aims for in each map.
pub const TARGET_SESSIONS: usize = 10;
/// How many live sessions a member has at most in each map.
pub const MAX_SESSIONS: usize = 15;
/// How many members after its own address in the ring a member dials.
pub const RING_NEIGHBOURS: usize = 3;
/// How long a new session is left alone before it may be closed as surplus:
/// long enough for the peer to get the online list and find other members.
/// Only a member with [`MAX_SESSIONS`], all of them new, closes one sooner.
pub const SURPLUS_GRACE: Duration = Duration::from_secs(30);
/// About how often an address that isn't on the online list is dialed even
/// with enough sessions, so that groups that found each other separately
/// join up. Each time it is up to [`PROBE_SPREAD`] more or less.
pub const PROBE_INTERVAL: Duration = Duration::from_secs(30 * 60);
/// See [`PROBE_INTERVAL`].
pub const PROBE_SPREAD: Duration = Duration::from_secs(5 * 60);
/// The longest an unreachable peer waits to be dialed again: the wait
/// starts at [`REDIAL_INTERVAL`] and doubles with each failure.
pub const MAX_REDIAL_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// How many addresses that were only heard of are dialed at once, besides
/// the one every [`PROBE_INTERVAL`].
pub const HEARD_OF_DIALS: usize = 10;
/// Past a burst of [`HEARD_OF_DIAL_BURST`], one address that was only heard
/// of is dialed per this long: peers can make up any number of them.
pub const HEARD_OF_DIAL_INTERVAL: Duration = Duration::from_secs(5);
/// How many addresses that were only heard of are dialed back to back before
/// [`HEARD_OF_DIAL_INTERVAL`] applies.
pub const HEARD_OF_DIAL_BURST: u32 = 20;

/// What the network task keeps of one peer.
#[derive(Debug, Default)]
pub(crate) struct Peer {
    /// Whether it is a known peer. One that isn't has only been heard of, or
    /// has been refused.
    pub known: bool,
    /// The session running with it, if any.
    pub live: Option<Live>,
    pub dialing: bool,
    pub redial: Redial,
}

/// A live session.
#[derive(Debug)]
pub(crate) struct Live {
    pub id: u64,
    pub since: Instant,
    /// Closes the session.
    pub close: Option<oneshot::Sender<Close>>,
    /// Whether it is being closed as surplus: it doesn't count any more.
    pub surplus: bool,
    /// In a gated map, its gate side.
    pub gate: Option<LiveGate>,
}

/// When a peer without a session may be dialed again.
#[derive(Debug, Default)]
pub(crate) struct Redial {
    /// Dials that failed in a row.
    failures: u32,
    dialed_at: Option<Instant>,
    /// Not before this.
    next: Option<Instant>,
    /// Nor before this, by the rules for dropped peers (ADR 0014), which
    /// nothing heard of the peer changes.
    pub held: Option<Instant>,
    /// Whether one of the two refused or dropped the other, and they haven't
    /// connected since. It is then dialed however many sessions there are:
    /// what others say of a peer this member dropped doesn't count, so
    /// nothing else would show that the two get on again.
    pub refused: bool,
}

impl Redial {
    /// A dial failed.
    pub fn failed(&mut self) {
        self.failures = self.failures.saturating_add(1);
        self.wait();
    }

    /// Not dialed at once, though no dial failed: a session ended, say.
    pub fn wait(&mut self) {
        let doublings = self.failures.saturating_sub(1).min(16);
        let wait = REDIAL_INTERVAL * 2u32.pow(doublings);
        self.next = Some(Instant::now() + wait.min(MAX_REDIAL_INTERVAL));
    }

    /// It is being dialed.
    pub fn dialing(&mut self) {
        self.dialed_at = Some(Instant::now());
        self.next = None;
    }

    /// It connected.
    pub fn connected(&mut self) {
        self.failures = 0;
        self.next = None;
        self.held = None;
        self.refused = false;
    }

    /// It is online after all, as a connected peer says: starts over, but
    /// never dials it twice within [`REDIAL_INTERVAL`].
    pub fn start_over(&mut self) {
        self.failures = 0;
        self.next = self.dialed_at.map(|at| at + REDIAL_INTERVAL);
    }

    /// It may be dialed at once, whatever happened.
    pub fn at_once(&mut self) {
        *self = Self {
            refused: self.refused,
            ..Self::default()
        };
    }

    /// Whether it may be dialed now.
    fn is_due(&self, now: Instant) -> bool {
        self.wait_until(now).is_none()
    }

    /// Whether it doesn't have to wait any more, so nothing would be lost by
    /// forgetting it.
    pub fn is_over(&self) -> bool {
        self.is_due(Instant::now())
    }

    /// When it may be dialed, if that isn't now.
    fn wait_until(&self, now: Instant) -> Option<Instant> {
        self.next.max(self.held).filter(|at| *at > now)
    }
}

impl Peer {
    /// Whether it has a session that is to stay.
    pub fn is_open(&self) -> bool {
        self.live.as_ref().is_some_and(|live| !live.surplus)
    }

    fn is_idle(&self) -> bool {
        self.live.is_none() && !self.dialing
    }
}

/// How many of `peers` have a session that is to stay.
pub(crate) fn open_sessions(peers: &BTreeMap<OnionAddr, Peer>) -> usize {
    peers.values().filter(|p| p.is_open()).count()
}

/// Decides who is dialed, over time.
#[derive(Debug)]
pub(crate) struct Connections {
    /// How many sessions to dial for. One less than the target once a full
    /// peer closed one: if everyone made up for it at once, members with an
    /// odd number between them would close and dial for ever.
    goal: usize,
    heard_of_pace: Pace,
    probe_at: Instant,
    /// Whether the next address off the online list is one that was online
    /// around this time of day, so that every other one is.
    by_hour: bool,
}

/// Whom to dial now, and when to decide again if nothing happens before.
#[derive(Debug, Default)]
pub(crate) struct Dials {
    pub now: Vec<OnionAddr>,
    pub next: Option<Instant>,
}

/// What a decision about sessions goes by: the map's other members.
pub(crate) struct Members<'a> {
    pub me: &'a OnionAddr,
    pub peers: &'a BTreeMap<OnionAddr, Peer>,
    /// The members on the online list, but for this one.
    pub listed: &'a BTreeSet<OnionAddr>,
}

impl Members<'_> {
    /// The other members online: listed, or with a session.
    fn others(&self) -> BTreeSet<&OnionAddr> {
        let open = self.peers.iter().filter(|(_, p)| p.is_open());
        self.listed.iter().chain(open.map(|(a, _)| a)).collect()
    }

    /// This member's neighbours in the ring: those after its own address,
    /// and those before it, which dial it. Addresses it couldn't reach are
    /// passed over, or made-up ones could take every place.
    fn neighbours(&self) -> (Vec<&OnionAddr>, Vec<&OnionAddr>) {
        let others = self.others();
        let ring: Vec<&OnionAddr> = others
            .into_iter()
            .filter(|addr| {
                let peer = self.peers.get(*addr);
                peer.is_none_or(|p| p.is_open() || p.redial.failures == 0)
            })
            .collect();
        let split = ring.partition_point(|addr| *addr < self.me);
        let (before, after) = ring.split_at(split);
        let next = after.iter().chain(before).take(RING_NEIGHBOURS);
        let previous = before.iter().rev().chain(after.iter().rev());
        (
            next.copied().collect(),
            previous.take(RING_NEIGHBOURS).copied().collect(),
        )
    }

    /// The members after its own address that this one couldn't reach, and
    /// that would be its neighbours in the ring otherwise: at most
    /// [`RING_NEIGHBOURS`] of them. It still tries them when they are due, or
    /// one failed dial would cost them their place for good.
    fn lost_neighbours(&self) -> Vec<&OnionAddr> {
        let last = self.neighbours().0.last().copied();
        let failed = |addr: &&OnionAddr| {
            let peer = self.peers.get(*addr);
            peer.is_some_and(|p| !p.is_open() && p.redial.failures > 0)
        };
        let others = self.others();
        let after = others.range::<OnionAddr, _>((Excluded(self.me), Unbounded));
        let before = others.range::<OnionAddr, _>((Unbounded, Excluded(self.me)));
        (after.chain(before).copied())
            .take_while(|addr| Some(*addr) != last)
            .filter(failed)
            .take(RING_NEIGHBOURS)
            .collect()
    }

    /// The known peers and the saved addresses that aren't on the online
    /// list.
    fn off_list<'a>(&'a self, heard_of: &'a HeardOf) -> impl Iterator<Item = &'a OnionAddr> {
        let known = self.peers.iter().filter(|(_, p)| p.known);
        (known.map(|(addr, _)| addr))
            .chain(heard_of.addresses())
            .filter(|addr| !self.listed.contains(*addr))
    }

    /// The session to close as surplus now that there are more than the
    /// target: a random one, but never with a neighbour in the ring. Only
    /// one older than [`SURPLUS_GRACE`], unless it is `urgent` and there is
    /// none. Without one, when there may be.
    pub fn surplus(&self, urgent: bool) -> Result<OnionAddr, Option<Instant>> {
        let now = Instant::now();
        let (next, previous) = self.neighbours();
        let open: Vec<(&OnionAddr, Instant)> = (self.peers.iter())
            .filter(|(addr, _)| !next.contains(addr) && !previous.contains(addr))
            .filter_map(|(addr, p)| {
                let live = p.live.as_ref().filter(|live| !live.surplus)?;
                Some((addr, live.since + SURPLUS_GRACE))
            })
            .collect();
        let old = open.iter().filter(|(_, until)| *until <= now);
        let mut choice: Vec<_> = old.collect();
        if choice.is_empty() && urgent {
            choice = open.iter().collect();
        }
        match choice.is_empty() {
            true => Err(open.iter().map(|(_, until)| *until).min()),
            false => Ok(choice[random_below(choice.len())].0.clone()),
        }
    }
}

impl Connections {
    pub fn new() -> Self {
        Self {
            goal: TARGET_SESSIONS,
            heard_of_pace: Pace::new(HEARD_OF_DIAL_INTERVAL, HEARD_OF_DIAL_BURST),
            probe_at: next_probe(),
            by_hour: true,
        }
    }

    /// A full peer closed a session with this member as surplus.
    pub fn was_surplus(&mut self) {
        self.goal = TARGET_SESSIONS - 1;
    }

    /// A session ended otherwise.
    pub fn lost_one(&mut self) {
        self.goal = TARGET_SESSIONS;
    }

    /// Whom to dial now. `time` is the time of day.
    pub fn dials(&mut self, members: &Members<'_>, heard_of: &HeardOf, time: Timestamp) -> Dials {
        let now = Instant::now();
        let busy = |p: &&Peer| p.is_open() || p.dialing;
        let mut round = Round {
            members,
            pace: &mut self.heard_of_pace,
            busy: members.peers.values().filter(busy).count(),
            heard_of_dials: (members.peers.values())
                .filter(|p| p.dialing && !p.known)
                .count(),
            now,
            dials: Dials::default(),
        };

        // Those it always connects to.
        let others = members.others();
        let everyone = others.len() <= TARGET_SESSIONS;
        let wanted = match everyone {
            true => others.into_iter().collect(),
            false => members.neighbours().0,
        };
        let lost = members.lost_neighbours();
        // And those that refused it or that it dropped, until they get on.
        let refused = (members.peers.iter())
            .filter(|(_, p)| p.known && p.redial.refused)
            .map(|(addr, _)| addr);
        for addr in wanted.into_iter().chain(lost).chain(refused) {
            if round.busy < MAX_SESSIONS {
                round.dial(addr);
            }
        }
        // Then random online members.
        let listed = members.listed.iter().collect();
        round.fill(self.goal, listed, &mut false, |_| true);
        // Then others that may be online, unknown to the members it has. The
        // ones only heard of are tried again only while it has no session at
        // all: they are many, and most will be long gone.
        let alone = !members.peers.values().any(Peer::is_open);
        let worth_a_try = |addr: &&OnionAddr| {
            let peer = members.peers.get(*addr);
            alone || peer.is_none_or(|p| p.known || p.redial.failures == 0)
        };
        if round.busy < self.goal {
            let around = |addr: &OnionAddr| heard_of.online_around(addr, time);
            let choice = members.off_list(heard_of).filter(worth_a_try).collect();
            round.fill(self.goal, choice, &mut self.by_hour, around);
        }
        // And one of them now and then, unless it has all the sessions it can.
        if now >= self.probe_at {
            self.probe_at = next_probe();
            let may_be_dialed = |addr: &&OnionAddr| {
                let peer = members.peers.get(*addr);
                !round.dials.now.contains(addr)
                    && peer.is_none_or(|p| p.is_idle() && p.redial.held.is_none_or(|at| at <= now))
            };
            let choice: Vec<_> = members.off_list(heard_of).filter(may_be_dialed).collect();
            if round.busy < MAX_SESSIONS && !choice.is_empty() {
                let addr = choice[random_below(choice.len())];
                round.dials.now.push(addr.clone());
            }
        }
        let mut dials = round.dials;
        soonest(&mut dials.next, Some(self.probe_at));
        dials
    }
}

/// One decision whom to dial.
struct Round<'a> {
    members: &'a Members<'a>,
    pace: &'a mut Pace,
    /// The sessions there are or may be soon.
    busy: usize,
    /// How many of them are dials to addresses only heard of.
    heard_of_dials: usize,
    now: Instant,
    dials: Dials,
}

impl Round<'_> {
    /// Whether `addr` may be dialed now. If only time has to pass, notes
    /// when it may.
    fn may_dial(&mut self, addr: &OnionAddr) -> bool {
        let peer = self.members.peers.get(addr);
        if peer.is_some_and(|p| !p.is_idle()) || self.dials.now.contains(addr) {
            return false;
        }
        if let Some(at) = peer.and_then(|p| p.redial.wait_until(self.now)) {
            soonest(&mut self.dials.next, Some(at));
            return false;
        }
        if peer.is_some_and(|p| p.known) {
            return true;
        }
        let wait = self.pace.wait_until();
        soonest(&mut self.dials.next, wait);
        wait.is_none() && self.heard_of_dials < HEARD_OF_DIALS
    }

    /// Dials `addr` if it may be dialed now.
    fn dial(&mut self, addr: &OnionAddr) {
        if !self.may_dial(addr) {
            return;
        }
        if !self.members.peers.get(addr).is_some_and(|p| p.known) {
            self.pace.count_one();
            self.heard_of_dials += 1;
        }
        self.busy += 1;
        self.dials.now.push(addr.clone());
    }

    /// Dials random ones of `choice` until there are `goal` sessions. Every
    /// other one, by `turn`, is one of the `first`, while there are any.
    fn fill(
        &mut self,
        goal: usize,
        mut choice: Vec<&OnionAddr>,
        turn: &mut bool,
        first: impl Fn(&OnionAddr) -> bool,
    ) {
        if self.busy >= goal {
            return;
        }
        choice.retain(|addr| self.may_dial(addr));
        while self.busy < goal && !choice.is_empty() {
            let addr = pick(&mut choice, |addr| !*turn || first(addr));
            *turn = !*turn;
            self.dial(addr);
        }
    }
}

/// Takes a random one out of `choice`, which isn't empty: one of those that
/// are `first`, if there are any.
fn pick<'a>(choice: &mut Vec<&'a OnionAddr>, first: impl Fn(&OnionAddr) -> bool) -> &'a OnionAddr {
    let firsts: Vec<usize> = (0..choice.len()).filter(|i| first(choice[*i])).collect();
    let index = match firsts.is_empty() {
        true => random_below(choice.len()),
        false => firsts[random_below(firsts.len())],
    };
    choice.swap_remove(index)
}

fn next_probe() -> Instant {
    let spread = u64::try_from(2 * PROBE_SPREAD.as_millis()).unwrap_or(u64::MAX);
    let more = random_below(usize::try_from(spread).unwrap_or(usize::MAX));
    Instant::now() + PROBE_INTERVAL - PROBE_SPREAD + Duration::from_millis(more as u64)
}

/// Moves `next` forward to `at`, if that is sooner.
pub(crate) fn soonest(next: &mut Option<Instant>, at: Option<Instant>) {
    *next = next.map(Reverse).max(at.map(Reverse)).map(|Reverse(at)| at);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-12-24T12:00:00Z.
    const NOON: Timestamp = Timestamp(1_798_113_600_000);

    /// Addresses in the order of the ring.
    fn ring(n: u8) -> Vec<OnionAddr> {
        let mut ring: Vec<_> = (0..n)
            .map(|i| OnionAddr::from_public_key([i; 32]))
            .collect();
        ring.sort();
        ring
    }

    fn open() -> Peer {
        Peer {
            known: true,
            live: Some(Live {
                id: 0,
                since: Instant::now(),
                close: None,
                surplus: false,
                gate: None,
            }),
            ..Peer::default()
        }
    }

    fn known() -> Peer {
        Peer {
            known: true,
            ..Peer::default()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn above_the_target_it_dials_the_next_three_in_the_ring_and_fills_up_at_random() {
        let ring = ring(30);
        let me = &ring[28];
        let listed: BTreeSet<_> = ring.iter().filter(|a| *a != me).cloned().collect();
        let peers = BTreeMap::new();
        let members = Members {
            me,
            peers: &peers,
            listed: &listed,
        };
        let dials = Connections::new().dials(&members, &HeardOf::default(), NOON);
        assert_eq!(dials.now.len(), TARGET_SESSIONS);
        assert_eq!(
            dials.now[..3],
            [ring[29].clone(), ring[0].clone(), ring[1].clone()]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_ring_neighbour_out_of_reach_is_passed_over() {
        let ring = ring(30);
        let listed: BTreeSet<_> = ring[1..].iter().cloned().collect();
        let mut failing = Peer::default();
        failing.redial.failed();
        let peers = BTreeMap::from([(ring[2].clone(), failing)]);
        let members = Members {
            me: &ring[0],
            peers: &peers,
            listed: &listed,
        };
        let (next, _) = members.neighbours();
        assert_eq!(next, [&ring[1], &ring[3], &ring[4]]);
        assert_eq!(members.lost_neighbours(), [&ring[2]]);
    }

    /// Whom a member with enough sessions dials over a day, when nobody
    /// answers. `prepare` changes the members it has none with.
    async fn dials_in_a_day(listed: bool, prepare: impl Fn(&mut Peer)) -> Vec<usize> {
        let ring = ring(30);
        let open_with = 10..10 + TARGET_SESSIONS;
        let mut peers: BTreeMap<_, _> = (ring[1..].iter())
            .map(|addr| (addr.clone(), known()))
            .collect();
        for addr in &ring[open_with.clone()] {
            peers.insert(addr.clone(), open());
        }
        prepare(peers.get_mut(&ring[2]).unwrap());
        let on_list = ring[1..].iter().filter(|_| listed).cloned().collect();
        let mut connections = Connections::new();
        let mut dials = vec![0; ring.len()];
        let end = Instant::now() + Duration::from_secs(24 * 60 * 60);
        while Instant::now() < end {
            let members = Members {
                me: &ring[0],
                peers: &peers,
                listed: &on_list,
            };
            let round = connections.dials(&members, &HeardOf::default(), NOON);
            for addr in round.now {
                dials[ring.iter().position(|a| *a == addr).unwrap()] += 1;
                let redial = &mut peers.get_mut(&addr).unwrap().redial;
                redial.dialing();
                redial.failed();
                if redial.held.is_some() {
                    redial.held = Some(Instant::now() + Duration::from_secs(60 * 60));
                }
            }
            tokio::time::advance(Duration::from_secs(10)).await;
        }
        dials
    }

    #[tokio::test(start_paused = true)]
    async fn a_dropped_peer_is_dialed_hourly_however_many_sessions_there_are() {
        let dials = dials_in_a_day(false, |peer| {
            peer.redial.held = Some(Instant::now());
            peer.redial.refused = true;
        })
        .await;
        assert!((23..=24).contains(&dials[2]), "{dials:?}");
        // The others only by a probe every half hour or so.
        let others: usize = dials.iter().sum::<usize>() - dials[2];
        assert!((35..=60).contains(&others), "{dials:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_ring_neighbour_that_could_not_be_reached_is_tried_again() {
        let dials = dials_in_a_day(true, |peer| peer.redial.failed()).await;
        // Every 15 minutes, in the end.
        assert!(dials[2] > 90, "{dials:?}");
        let tried = dials.iter().filter(|n| **n > 0).count();
        assert!(tried > RING_NEIGHBOURS, "{dials:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_surplus_session_is_never_one_with_a_ring_neighbour_nor_a_new_one() {
        let ring = ring(12);
        let listed: BTreeSet<_> = ring[1..].iter().cloned().collect();
        let mut peers: BTreeMap<_, _> = ring[1..].iter().map(|a| (a.clone(), open())).collect();
        let grace_ends = Instant::now() + SURPLUS_GRACE;
        let surplus = |peers: &BTreeMap<_, _>, urgent| {
            let members = Members {
                me: &ring[0],
                peers,
                listed: &listed,
            };
            members.surplus(urgent)
        };
        assert_eq!(surplus(&peers, false), Err(Some(grace_ends)));
        let not_neighbours = &ring[4..9];
        for _ in 0..100 {
            assert!(not_neighbours.contains(&surplus(&peers, true).unwrap()));
        }
        tokio::time::advance(SURPLUS_GRACE).await;
        peers.insert(ring[4].clone(), open());
        for _ in 0..100 {
            assert!(not_neighbours[1..].contains(&surplus(&peers, false).unwrap()));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn at_startup_half_of_the_dials_go_to_addresses_seen_around_this_hour() {
        let addrs = ring(60);
        let (me, addrs) = addrs.split_first().unwrap();
        let mut heard_of = HeardOf::default();
        // Thirty are known peers. Every fifth has been online at noon, the
        // others in the evening.
        for (i, addr) in addrs.iter().enumerate() {
            let hour = if i % 5 == 0 { 0 } else { 8 };
            let at = Timestamp(NOON.0 - (24 - hour) * 60 * 60 * 1000);
            let via = OnionAddr::from_public_key([100 + (i % 2) as u8; 32]);
            heard_of.saw_online(addr, &via, at, i < 30, |_| false);
        }
        let peers: BTreeMap<_, _> = addrs[..30].iter().map(|a| (a.clone(), known())).collect();
        let members = Members {
            me,
            peers: &peers,
            listed: &BTreeSet::new(),
        };
        let mut around = 0;
        for _ in 0..20 {
            let dials = Connections::new().dials(&members, &heard_of, NOON).now;
            assert_eq!(dials.len(), TARGET_SESSIONS);
            let at_noon = |a: &&OnionAddr| heard_of.online_around(a, NOON);
            let these = dials.iter().filter(at_noon).count();
            assert!(these >= 5, "{these}");
            around += these;
        }
        // The other half is random, not all of these too.
        assert!(around < 20 * 9, "{around}");
    }

    #[tokio::test(start_paused = true)]
    async fn an_unreachable_peer_waits_twice_as_long_each_time_up_to_15_minutes() {
        let mut redial = Redial::default();
        let mut waits = Vec::new();
        for _ in 0..7 {
            redial.dialing();
            redial.failed();
            waits.push((redial.next.unwrap() - Instant::now()).as_secs());
            tokio::time::sleep_until(redial.next.unwrap()).await;
        }
        assert_eq!(waits, [60, 120, 240, 480, 900, 900, 900]);
        // Listed as online: at once, as the last dial was long enough ago.
        redial.start_over();
        assert!(redial.is_over());
        redial.dialing();
        redial.failed();
        redial.start_over();
        assert_eq!(redial.next, Some(Instant::now() + REDIAL_INTERVAL));
    }
}
