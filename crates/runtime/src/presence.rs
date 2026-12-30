//! Presence between the members of a map (Decide: presence, #30), and with
//! it the online list: which members are online (ADR 0022).
//!
//! In memory only: nothing here ever touches the map's document or its files.
//! [`PresenceBook`] holds what this member knows, and each session sends its
//! peer what is news to it ([`online_sharing`](crate::online_sharing)).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use polarized_core::Timestamp;
use polarized_net::{
    CharacterPresence, MAX_PRESENCE_BYTES, OnionAddr, OnlineEntry, Presence, PresenceSnapshot,
    Reported, Ship, presence_bytes,
};
use polarized_store::{PresenceShown, ShipShown};
use tokio::time::Instant;

/// The shortest time between two online messages sent to a peer: changes
/// within it are combined. Peers drop messages that come faster than this,
/// after a burst of [`PRESENCE_BURST`].
pub const PRESENCE_INTERVAL: Duration = Duration::from_secs(1);
/// How many online messages a peer may send back to back before the rest
/// that come faster than one per [`PRESENCE_INTERVAL`] are dropped. Tor can
/// deliver several at once that were sent apart.
pub const PRESENCE_BURST: u32 = 10;
/// A member reports its unchanged presence again this long after its last
/// report.
pub const PRESENCE_HEARTBEAT: Duration = Duration::from_secs(60);
/// A member's characters are stale this long after it made its last report,
/// whoever passed that on (or as soon as its connection drops).
pub const PRESENCE_STALE_AFTER: Duration = Duration::from_secs(150);
/// A member's characters are removed, and it is forgotten here, this long
/// after it made its last report.
pub const PRESENCE_EXPIRES_AFTER: Duration = Duration::from_secs(600);
/// How many members the online list holds at most, besides this one, its
/// known peers and those connected to it.
pub const MAX_LISTED: usize = 250;
/// How many members that no other connected peer lists are taken from one
/// peer.
pub const MAX_LISTED_BY_ONE: usize = 50;
/// Ship names are cut to this many bytes before they are sent.
pub const MAX_SHIP_NAME: usize = 64;

/// How many members this one has dropped it remembers, to leave them out.
const MAX_DROPPED: usize = 1000;

/// One of another member's characters, as seen on [`Member::presence`].
///
/// [`Member::presence`]: crate::Member::presence
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerCharacter {
    /// The member that reported this, whether it is connected to this one or
    /// another passed it on. If several members report the character: one
    /// that isn't stale before a stale one, then one that has it online,
    /// then the one whose report of it changed last.
    pub peer: OnionAddr,
    pub character: CharacterPresence,
    /// When it made that report, by this machine's clock.
    pub last_heard_at: Timestamp,
    /// The member's last report is [`PRESENCE_STALE_AFTER`] old, or its
    /// connection dropped. Stale characters are still listed until
    /// [`PRESENCE_EXPIRES_AFTER`].
    pub stale: bool,
}

/// Cuts ship names to [`MAX_SHIP_NAME`] bytes.
pub(crate) fn tidy(mut characters: Vec<CharacterPresence>) -> Vec<CharacterPresence> {
    for character in &mut characters {
        if let Reported::Known(Ship {
            name: Some(name), ..
        }) = &mut character.ship
            && name.len() > MAX_SHIP_NAME
        {
            let mut end = MAX_SHIP_NAME;
            while !name.is_char_boundary(end) {
                end -= 1;
            }
            name.truncate(end);
        }
    }
    characters
}

/// `character` as the map's peers get it: what `shown` hides is
/// [`Reported::Hidden`], whether it was known or not, so peers can't tell
/// a hidden ship from one not polled yet.
pub(crate) fn as_shown(
    mut character: CharacterPresence,
    shown: PresenceShown,
) -> CharacterPresence {
    if !shown.location {
        character.system = Reported::Hidden;
    }
    match shown.ship {
        ShipShown::WithName => {}
        ShipShown::WithoutName => {
            if let Reported::Known(ship) = &mut character.ship {
                ship.name = None;
            }
        }
        ShipShown::Hidden => character.ship = Reported::Hidden,
    }
    character
}

/// `characters` without those at the end that don't fit in one entry of the
/// online list.
fn fitting(mut characters: Vec<CharacterPresence>) -> Vec<CharacterPresence> {
    while presence_bytes(&characters) > MAX_PRESENCE_BYTES {
        characters.pop();
    }
    characters
}

/// Which of a member's reports is newer: its run, then its number in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Order {
    pub run: u64,
    pub seq: u64,
}

impl Order {
    pub fn of(snapshot: &PresenceSnapshot) -> Self {
        Self {
            run: snapshot.run,
            seq: snapshot.seq,
        }
    }
}

/// What this member knows of who is online in the map, itself included: each
/// member's last report. Its network task changes it, and its sessions read
/// it.
#[derive(Debug)]
pub(crate) struct PresenceBook {
    /// Every time in here is in milliseconds since this. A report can be
    /// from before it.
    since: Instant,
    own: Own,
    members: BTreeMap<OnionAddr, Heard>,
    /// The members connected to this one, and whether each has reported
    /// itself in its session: from then on, only it says what it does.
    sessions: BTreeMap<OnionAddr, bool>,
    /// The members this one's gate turned down (ADR 0014), and when: nothing
    /// about them is taken, shown or passed on until they pass.
    dropped: BTreeMap<OnionAddr, i64>,
}

/// This member's own report.
#[derive(Debug)]
struct Own {
    /// Once its onion service is up. It has no session before.
    addr: Option<OnionAddr>,
    order: Order,
    characters: Vec<CharacterPresence>,
    /// Whether it has disconnected from the map (ADR 0014).
    away: bool,
    made: i64,
}

/// Another member's last report.
#[derive(Debug)]
struct Heard {
    order: Order,
    /// All of its characters, also those that aren't shown now. `None` if it
    /// is gone: kept, so that no older report brings it back.
    characters: Option<Vec<Report>>,
    /// In a gated map, the characters that passed this member's own check,
    /// if it reported itself: only they are shown and passed on (ADR 0014).
    passing: Option<BTreeSet<u64>>,
    made: i64,
    /// `made`, by this machine's clock.
    made_at: Timestamp,
    /// Whether its connection to this member dropped since.
    disconnected: bool,
    /// The connected peers that listed it.
    listed_by: BTreeSet<OnionAddr>,
    /// While it is connected and speaks for itself, the newest report of it
    /// that others passed on, if it is newer than its own: it counts once
    /// the session has ended. So a goodbye that only reached others isn't
    /// lost.
    passed_on: Option<PassedOn>,
}

/// A report that a connected peer passed on.
#[derive(Debug)]
struct PassedOn {
    by: OnionAddr,
    snapshot: PresenceSnapshot,
    made: i64,
}

/// What a member says about one character.
#[derive(Debug)]
struct Report {
    character: CharacterPresence,
    /// When it made the first report that said this. Repeats don't count.
    changed: i64,
}

impl Heard {
    fn is_stale(&self, now: i64) -> bool {
        self.disconnected || now >= self.made + millis(PRESENCE_STALE_AFTER)
    }

    fn is_online(&self, now: i64) -> bool {
        self.characters.is_some() && !self.is_stale(now)
    }

    /// Its characters, without those that failed this member's own check.
    fn passing(&self) -> impl Iterator<Item = &Report> {
        self.characters.iter().flatten().filter(|r| {
            let passing = self.passing.as_ref();
            passing.is_none_or(|p| p.contains(&r.character.character_id))
        })
    }
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

impl PresenceBook {
    /// Nothing heard yet. `run` is higher each time the member starts.
    pub fn new(run: u64) -> Self {
        Self {
            since: Instant::now(),
            own: Own {
                addr: None,
                order: Order { run, seq: 1 },
                characters: Vec::new(),
                away: false,
                made: 0,
            },
            members: BTreeMap::new(),
            sessions: BTreeMap::new(),
            dropped: BTreeMap::new(),
        }
    }

    fn now(&self) -> i64 {
        millis(self.since.elapsed())
    }

    fn instant(&self, at: i64) -> Instant {
        self.since + Duration::from_millis(u64::try_from(at).unwrap_or_default())
    }

    /// This member's address is `addr`.
    pub fn set_own_addr(&mut self, addr: OnionAddr) {
        self.own.addr = Some(addr);
    }

    /// This member's own characters are `characters` now. `true` if that is
    /// news.
    pub fn set_own(&mut self, characters: Vec<CharacterPresence>) -> bool {
        let characters = fitting(characters);
        if self.own.characters == characters {
            return false;
        }
        self.own.characters = characters;
        self.renew_own();
        true
    }

    /// Whether this member has disconnected from the map: it is gone for the
    /// others while it has.
    pub fn set_away(&mut self, away: bool) {
        if self.own.away != away {
            self.own.away = away;
            self.renew_own();
        }
    }

    /// Reports this member's own presence again.
    pub fn renew_own(&mut self) {
        self.own.order.seq += 1;
        self.own.made = self.now();
    }

    /// When this member's own presence is to be reported again.
    pub fn own_due(&self) -> Option<Instant> {
        let due = self.own.made + millis(PRESENCE_HEARTBEAT);
        (!self.own.away).then(|| self.instant(due))
    }

    /// This member's own entry, with a report of `presence` made at `made`.
    fn own_entry(&self, order: Order, presence: Presence, made: i64) -> Option<OnlineEntry> {
        let addr = self.own.addr.as_ref()?;
        Some(entry(addr, order, presence, self.now() - made))
    }

    /// What this member tells a peer when it quits, leaves or disconnects.
    pub fn goodbye(&self) -> Option<OnlineEntry> {
        let mut order = self.own.order;
        // Once it is away, its last report says so already.
        if !self.own.away {
            order.seq += 1;
        }
        self.own_entry(order, Presence::Gone, self.now())
    }

    /// A session with `peer` started, so it passed the gate, if there is
    /// one.
    pub fn connected(&mut self, peer: OnionAddr) {
        self.dropped.remove(&peer);
        self.sessions.insert(peer, false);
    }

    /// The session with `peer` ended. Unless it was only `surplus`, nothing
    /// says that the peer is still online, so its characters are stale until
    /// there is a newer report.
    pub fn disconnected(&mut self, peer: &OnionAddr, surplus: bool) {
        self.sessions.remove(peer);
        for heard in self.members.values_mut() {
            heard.listed_by.remove(peer);
        }
        let Some(heard) = self.members.get_mut(peer) else {
            return;
        };
        heard.disconnected |= !surplus;
        if let Some(PassedOn { by, snapshot, made }) = heard.passed_on.take()
            && self.now() < made + millis(PRESENCE_EXPIRES_AFTER)
        {
            self.take(peer.clone(), snapshot, made, Some(&by), None);
        }
    }

    /// This member's gate turned `peer` down.
    pub fn drop_member(&mut self, peer: &OnionAddr) {
        self.members.remove(peer);
        if self.dropped.len() < MAX_DROPPED {
            self.dropped.insert(peer.clone(), self.now());
        }
    }

    /// Takes in again what is said of the members this one dropped at least
    /// `ago` ago, but for the `known` peers, and returns those. This member
    /// dials known peers until they pass, but others only if they are listed
    /// or on the map's roster.
    pub fn undrop(&mut self, known: &BTreeSet<OnionAddr>, ago: Duration) -> Vec<OnionAddr> {
        let since = self.now() - millis(ago);
        let again = |addr: &OnionAddr, at: &mut _| !known.contains(addr) && *at <= since;
        let undropped = self.dropped.extract_if(.., again);
        undropped.map(|(addr, _)| addr).collect()
    }

    /// Takes in what connected `peer` lists, and gives the members it had
    /// newer reports of that are online, with the age of each. In a gated
    /// map, `passing` are the peer's own characters that pass the gate.
    /// `known` are the known peers, which always have a place.
    pub fn heard(
        &mut self,
        peer: &OnionAddr,
        entries: Vec<OnlineEntry>,
        passing: Option<&BTreeSet<u64>>,
        known: &BTreeSet<OnionAddr>,
    ) -> Vec<(OnionAddr, Duration)> {
        let now = self.now();
        let mut online = Vec::new();
        for entry in entries {
            let addr = OnionAddr::from_public_key(entry.member);
            let age = Duration::from_millis(entry.age_ms.into());
            let order = Order::of(&entry.snapshot);
            if self.own.addr.as_ref() == Some(&addr) {
                self.catch_up(order);
                continue;
            }
            if age >= PRESENCE_EXPIRES_AFTER || self.dropped.contains_key(&addr) {
                continue;
            }
            let made = now - millis(age);
            let direct = addr == *peer;
            if direct {
                // Its first report in a session always counts, even if its
                // clock went back since the one held.
                let reported = self.sessions.insert(addr.clone(), true) == Some(true);
                let held = self.members.get(&addr);
                if reported && held.is_some_and(|held| held.order >= order) {
                    continue;
                }
            } else {
                let speaks_for_itself = self.sessions.get(&addr) == Some(&true);
                let held = self.members.get_mut(&addr);
                let is_held = held.is_some();
                if let Some(held) = held
                    && (speaks_for_itself || held.order >= order)
                {
                    held.listed_by.insert(peer.clone());
                    let newest = held.passed_on.as_ref().map(|p| Order::of(&p.snapshot));
                    if order > newest.unwrap_or(held.order) {
                        held.passed_on = Some(PassedOn {
                            by: peer.clone(),
                            snapshot: entry.snapshot,
                            made,
                        });
                    }
                    continue;
                }
                if speaks_for_itself || !(is_held || self.has_room(peer, &addr, known)) {
                    continue;
                }
            }
            let via = (!direct).then_some(peer);
            let passing = passing.filter(|_| direct).cloned();
            self.take(addr.clone(), entry.snapshot, made, via, passing);
            if self.members[&addr].is_online(now) {
                online.push((addr, age));
            }
        }
        online
    }

    /// Takes in the member at `addr`'s report, which `via` passed on, if it
    /// isn't its own.
    fn take(
        &mut self,
        addr: OnionAddr,
        snapshot: PresenceSnapshot,
        made: i64,
        via: Option<&OnionAddr>,
        passing: Option<BTreeSet<u64>>,
    ) {
        let order = Order::of(&snapshot);
        let before = self.members.remove(&addr);
        let (before, mut listed_by, passed_on) = before
            .map(|held| (held.characters, held.listed_by, held.passed_on))
            .unwrap_or_default();
        listed_by.extend(via.cloned());
        let characters = match snapshot.presence {
            Presence::Gone => None,
            Presence::Online(characters) => Some(characters),
        };
        let reports = characters.map(|characters| {
            let before = before.unwrap_or_default();
            let changed = |character: &CharacterPresence| {
                let same = before.iter().find(|r| r.character == *character);
                same.map_or(made, |r| r.changed)
            };
            let report = |character| Report {
                changed: changed(&character),
                character,
            };
            characters.into_iter().map(report).collect()
        });
        let heard = Heard {
            order,
            characters: reports,
            passing,
            made,
            made_at: Timestamp(crate::now().0 - (self.now() - made)),
            disconnected: false,
            listed_by,
            passed_on: passed_on.filter(|p| Order::of(&p.snapshot) > order),
        };
        self.members.insert(addr, heard);
    }

    /// Someone lists this member itself with a report of `order`. If that is
    /// newer than its own, its clock went back since it started last: goes
    /// on from there, or its own reports would count as old.
    fn catch_up(&mut self, order: Order) {
        if order > self.own.order
            && let Some(run) = order.run.checked_add(1)
        {
            self.own.order.run = run;
            self.renew_own();
        }
    }

    /// Makes room for the member at `addr`, which only `peer` lists. `false`
    /// if there is none. A known peer always has a place.
    fn has_room(
        &mut self,
        peer: &OnionAddr,
        addr: &OnionAddr,
        known: &BTreeSet<OnionAddr>,
    ) -> bool {
        if known.contains(addr) {
            return true;
        }
        let only_by_peer =
            |heard: &Heard| heard.listed_by.len() == 1 && heard.listed_by.contains(peer);
        let unproven = (self.members.iter())
            .filter(|(addr, _)| !known.contains(*addr) && !self.sessions.contains_key(*addr));
        let from_it = unproven.clone().filter(|(_, h)| only_by_peer(h)).count();
        if from_it >= MAX_LISTED_BY_ONE {
            return false;
        }
        if unproven.clone().count() < MAX_LISTED {
            return true;
        }
        let oldest = unproven
            .filter(|(_, h)| h.listed_by.is_empty() || only_by_peer(h))
            .min_by_key(|(_, h)| h.made)
            .map(|(addr, _)| addr.clone());
        oldest.is_some_and(|addr| self.members.remove(&addr).is_some())
    }

    /// In a gated map, connected `peer`'s characters in `passing` pass now:
    /// only they are shown. The rest are kept, so one that passes again is
    /// shown as the peer last reported it.
    pub fn show_only(&mut self, peer: &OnionAddr, passing: &BTreeSet<u64>) {
        if self.sessions.get(peer) == Some(&true)
            && let Some(heard) = self.members.get_mut(peer)
        {
            heard.passing = Some(passing.clone());
        }
    }

    /// When the list next changes by itself (a member going stale or
    /// expiring).
    pub fn next_deadline(&self) -> Option<Instant> {
        let now = self.now();
        let deadline = |heard: &Heard| match heard.is_online(now) {
            true => heard.made + millis(PRESENCE_STALE_AFTER),
            false => heard.made + millis(PRESENCE_EXPIRES_AFTER),
        };
        let next = self.members.values().map(deadline).min();
        next.map(|at| self.instant(at))
    }

    /// Forgets members whose last report is [`PRESENCE_EXPIRES_AFTER`] old.
    pub fn expire(&mut self) {
        let now = self.now();
        self.members
            .retain(|_, heard| now < heard.made + millis(PRESENCE_EXPIRES_AFTER));
    }

    /// The computer slept for `slept`, which [`Instant`] doesn't count:
    /// every report is that much older.
    pub fn slept(&mut self, slept: Duration) {
        let slept = millis(slept);
        for heard in self.members.values_mut() {
            heard.made -= slept;
            for report in heard.characters.iter_mut().flatten() {
                report.changed -= slept;
            }
            if let Some(passed_on) = &mut heard.passed_on {
                passed_on.made -= slept;
            }
        }
        self.expire();
        self.renew_own();
    }

    /// The other members that are online.
    pub fn listed(&self) -> BTreeSet<OnionAddr> {
        let now = self.now();
        let online = self.members.iter().filter(|(_, h)| h.is_online(now));
        online.map(|(addr, _)| addr.clone()).collect()
    }

    /// Whether there is any report for a peer that has those in `has`.
    pub fn has_news_for(&self, has: &BTreeMap<OnionAddr, Order>) -> bool {
        self.news_for(has).next().is_some()
    }

    /// The entries that are news to a peer that has the reports in `has`:
    /// this member's own first, then those of the members connected to it.
    pub fn news_for<'a>(
        &'a self,
        has: &'a BTreeMap<OnionAddr, Order>,
    ) -> impl Iterator<Item = (Order, OnlineEntry)> + 'a {
        let now = self.now();
        let is_news = move |addr: &OnionAddr, order| has.get(addr).is_none_or(|has| *has < order);
        let own = (self.own.addr.iter())
            .filter(move |addr| is_news(addr, self.own.order))
            .filter_map(move |_| {
                let presence = match self.own.away {
                    true => Presence::Gone,
                    false => Presence::Online(self.own.characters.clone()),
                };
                let order = self.own.order;
                Some((order, self.own_entry(order, presence, self.own.made)?))
            });
        let expired = move |heard: &Heard| now >= heard.made + millis(PRESENCE_EXPIRES_AFTER);
        let others = move |connected: bool| {
            (self.members.iter())
                .filter(move |(addr, heard)| {
                    self.sessions.contains_key(*addr) == connected
                        && is_news(addr, heard.order)
                        && !expired(heard)
                })
                .map(move |(addr, heard)| {
                    let presence = match heard.characters {
                        None => Presence::Gone,
                        Some(_) => {
                            Presence::Online(heard.passing().map(|r| r.character.clone()).collect())
                        }
                    };
                    (
                        heard.order,
                        entry(addr, heard.order, presence, now - heard.made),
                    )
                })
        };
        own.chain(others(true)).chain(others(false))
    }

    /// Whether anything is held about the member at `addr`.
    pub fn holds(&self, addr: &OnionAddr) -> bool {
        self.own.addr.as_ref() == Some(addr) || self.members.contains_key(addr)
    }

    /// The other members' characters that are shown, by character ID, each
    /// once. Only those the map's ACL `admits` are: nobody checked the ones
    /// that were passed on. If several members report one, such as one
    /// person's two installations, [`PeerCharacter::peer`] says which report
    /// is taken. It goes by when a report last changed, not when it arrived,
    /// so a member that only repeats itself never undoes another's newer
    /// change (#681).
    pub fn view(&self, admits: impl Fn(u64) -> bool) -> Vec<PeerCharacter> {
        let now = self.now();
        let mut best: BTreeMap<u64, ((bool, bool, i64), PeerCharacter)> = BTreeMap::new();
        for (peer, heard) in &self.members {
            let stale = heard.is_stale(now);
            for report in heard.passing() {
                let id = report.character.character_id;
                let rank = (!stale, report.character.online, report.changed);
                if !admits(id) || best.get(&id).is_some_and(|(other, _)| *other >= rank) {
                    continue;
                }
                let shown = PeerCharacter {
                    peer: peer.clone(),
                    character: report.character.clone(),
                    last_heard_at: heard.made_at,
                    stale,
                };
                best.insert(id, (rank, shown));
            }
        }
        best.into_values().map(|(_, c)| c).collect()
    }
}

/// The entry of the member at `addr` with a report made `age` milliseconds
/// ago.
fn entry(addr: &OnionAddr, order: Order, presence: Presence, age: i64) -> OnlineEntry {
    let Order { run, seq } = order;
    OnlineEntry {
        member: addr.public_key(),
        age_ms: u32::try_from(age.max(0)).unwrap_or(u32::MAX),
        snapshot: PresenceSnapshot { run, seq, presence },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(n: u32) -> OnionAddr {
        let mut key = [0; 32];
        key[..4].copy_from_slice(&n.to_be_bytes());
        OnionAddr::from_public_key(key)
    }

    fn order(run: u64, seq: u64) -> Order {
        Order { run, seq }
    }

    fn online(n: u32, seq: u64) -> OnlineEntry {
        entry(&addr(n), order(1, seq), Presence::Online(Vec::new()), 0)
    }

    /// Member 0, connected to `peers`, which have reported themselves.
    fn book(peers: &[u32]) -> PresenceBook {
        let mut book = PresenceBook::new(1);
        book.set_own_addr(addr(0));
        for &n in peers {
            book.connected(addr(n));
            hears(&mut book, n, vec![online(n, 1)]);
        }
        book
    }

    fn hears(book: &mut PresenceBook, from: u32, entries: Vec<OnlineEntry>) {
        book.heard(&addr(from), entries, None, &BTreeSet::new());
    }

    fn made_up(range: std::ops::Range<u32>) -> Vec<OnlineEntry> {
        range.map(|n| online(n, 1)).collect()
    }

    #[tokio::test(start_paused = true)]
    async fn made_up_members_do_not_push_out_those_others_list_nor_the_known_ones() {
        let mut book = book(&[1, 2, 3, 4, 5, 6, 7]);
        // Four peers fill the list up; the fifth lists some of the same.
        for (i, from) in (1..=5).enumerate() {
            let first = 100 + 50 * i as u32;
            hears(&mut book, from, made_up(first..first + 50));
        }
        hears(&mut book, 6, made_up(100..200));
        assert_eq!(book.members.len(), 7 + MAX_LISTED);
        let known = BTreeSet::from([addr(9000)]);
        book.heard(&addr(6), vec![online(9000, 1)], None, &known);
        assert!(book.listed().contains(&addr(9000)));

        for round in 0..20 {
            let first = 10_000 + 100 * round;
            hears(&mut book, 7, made_up(first..first + 100));
        }
        assert!(book.members.len() <= 7 + MAX_LISTED + 1);
        let listed = book.listed();
        assert!((100..200).all(|n| listed.contains(&addr(n))));
        assert!((1..=7).all(|n| listed.contains(&addr(n))));
        assert!(listed.contains(&addr(9000)));
    }

    #[tokio::test(start_paused = true)]
    async fn one_peer_gets_50_members_in_that_no_other_lists() {
        let mut book = book(&[1, 2]);
        hears(&mut book, 1, made_up(100..200));
        assert_eq!(book.listed().len(), 2 + MAX_LISTED_BY_ONE);
        hears(&mut book, 2, made_up(300..310));
        assert_eq!(book.listed().len(), 2 + MAX_LISTED_BY_ONE + 10);
    }

    #[tokio::test(start_paused = true)]
    async fn a_connected_members_own_report_beats_what_others_say_of_it() {
        let mut book = book(&[1, 2]);
        let gone = entry(&addr(1), order(9, 9), Presence::Gone, 0);
        hears(&mut book, 2, vec![gone]);
        assert!(book.listed().contains(&addr(1)));
        // Once it isn't connected any more, a newer report counts, also one
        // from before.
        book.disconnected(&addr(1), false);
        assert!(!book.listed().contains(&addr(1)));
        // An older one doesn't bring it back.
        hears(&mut book, 2, vec![online(1, 8)]);
        assert!(!book.listed().contains(&addr(1)));
        // Its own does, though its clock went back.
        book.connected(addr(1));
        hears(&mut book, 1, vec![online(1, 1)]);
        assert!(book.listed().contains(&addr(1)));
    }

    #[tokio::test(start_paused = true)]
    async fn an_older_report_that_was_passed_on_does_not_count_once_the_session_has_ended() {
        let mut book = book(&[1, 2]);
        let gone = entry(&addr(1), order(1, 5), Presence::Gone, 0);
        hears(&mut book, 2, vec![gone]);
        hears(&mut book, 1, vec![online(1, 6)]);
        book.disconnected(&addr(1), true);
        assert!(book.listed().contains(&addr(1)));
    }

    #[tokio::test(start_paused = true)]
    async fn a_dropped_member_that_is_not_a_known_peer_is_heard_of_again_later() {
        let hour = Duration::from_secs(60 * 60);
        let mut book = book(&[1]);
        let known = BTreeSet::from([addr(2)]);
        book.drop_member(&addr(2));
        book.drop_member(&addr(3));
        for (waited, listed) in [(Duration::ZERO, vec![]), (hour, vec![addr(3)])] {
            tokio::time::advance(waited).await;
            book.undrop(&known, hour);
            hears(&mut book, 1, vec![online(1, 9), online(2, 1), online(3, 1)]);
            let mut now = book.listed();
            now.remove(&addr(1));
            assert_eq!(now.into_iter().collect::<Vec<_>>(), listed);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_member_whose_clock_went_back_goes_on_from_its_last_report_that_others_have() {
        let mut book = book(&[1]);
        hears(
            &mut book,
            1,
            vec![entry(&addr(0), order(7, 3), Presence::Gone, 0)],
        );
        let has = BTreeMap::from([(addr(0), order(7, 3))]);
        let (newer, own) = book.news_for(&has).next().unwrap();
        assert_eq!((newer.run, own.member), (8, addr(0).public_key()));
        // The highest there is can't be passed.
        let last = entry(&addr(0), order(u64::MAX, 1), Presence::Gone, 0);
        hears(&mut book, 1, vec![last]);
        assert_eq!(book.own.order.run, 8);
    }

    #[tokio::test(start_paused = true)]
    async fn sleeping_makes_reports_older() {
        let mut book = book(&[1]);
        book.slept(PRESENCE_STALE_AFTER);
        assert!(book.listed().is_empty());
        assert_eq!(book.members.len(), 1);
        book.slept(PRESENCE_EXPIRES_AFTER);
        assert!(book.members.is_empty());
    }
}
