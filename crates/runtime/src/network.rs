//! One map's network side: its onion service, dialing its other members and
//! one sync session per peer (ADR 0007).
//!
//! A single task per map owns all of it: it listens, runs handshakes, keeps
//! track of each peer and starts a session task per accepted connection.
//! Sessions only move bytes. Every sync message goes to the map's actor,
//! which owns the document and each peer's sync state, the same way edits do.
//! Presence never goes near the actor: the network task keeps the online list
//! ([`PresenceBook`]), and sessions pass it on ([`online_sharing`]). Which
//! members to dial and which sessions to close is up to
//! [`connections`](crate::connections) (ADR 0022). Nor do kills go near it:
//! sessions pass them on straight from and to the member's
//! ([`kill_sharing`](crate::kill_sharing)).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use polarized_core::{Acl, MapId, RoleSnapshots, RosterEntry, Timestamp};
use polarized_net::{
    Accepted, BoxFuture, BoxedStream, FrameError, FrameReader, GateReason, Gatekeeper,
    HANDSHAKE_TIMEOUT, HandshakeError, MapSecret, Membership, OnionAddr, OnlineEntry, PeerMsg,
    Refusal, Transport, write_msg,
};
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::affiliation::{Checked, Verdict};
use crate::connections::{
    Connections, Live, MAX_SESSIONS, Members, Peer, TARGET_SESSIONS, open_sessions, soonest,
};
use crate::dropped::{self, Contact, DROPPED_REDIAL};
use crate::gate::{MAX_GATE_CHECKS, MapGate, Outgoing, OwnCharacters, PeerGate, Rechecked};
use crate::heard_of::HeardOf;
use crate::idle::IdleReader;
use crate::kill_sharing::{KillsToSend, PeerHas};
use crate::member::{Member, SessionOutcome, SessionStart, Status};
use crate::online_sharing::{ReportsHeld, ReportsToSend};
use crate::pace::{Pace, sleep_until};
use crate::peer_characters::{Answer, CheckStarted, Dropped, Gone, PeerCharacters, TokenChecked};
use crate::presence::PresenceBook;
use crate::roster_addresses::RosterAddresses;
use crate::switching::OffReason;
use crate::{PeerState, RefusalReason, kill_sharing, now, online_sharing};

/// How long a disconnected peer waits before it is dialed again at first
/// (see [`MAX_REDIAL_INTERVAL`](crate::MAX_REDIAL_INTERVAL)), and how long a
/// failed listen waits before it is tried again.
pub const REDIAL_INTERVAL: Duration = Duration::from_secs(60);

/// How often a member of a map with an owner key that has no character
/// switched on for it dials its known peers, only to fetch their signed
/// snapshots (ADR 0018): so it learns of an ACL that lets one of its
/// characters back in. With [`RecheckTiming::Every`](crate::RecheckTiming),
/// that interval instead.
pub const ROLES_FETCH_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// How long stopping a map (quit, leave) waits for its sessions to send
/// peers that it is gone before closing them anyway.
pub(crate) const GOODBYE_TIMEOUT: Duration = Duration::from_secs(1);

/// How often the network task looks whether the computer has slept.
const WAKE_CHECK: Duration = Duration::from_secs(10);
/// How much later than that it must look, for the computer to have slept.
const SLEPT: Duration = Duration::from_secs(60);

/// What the network task needs to run one map.
pub(crate) struct Network {
    pub map_id: MapId,
    pub nickname: String,
    pub secret: MapSecret,
    /// A gated map's access policy and gate services; `None` for an
    /// ungated map.
    pub gate: Option<MapGate>,
    pub transport: Arc<dyn Transport>,
    pub member: Member,
    /// The addresses saved for the map besides its known peers.
    pub heard_of: HeardOf,
    /// The addresses of each further invite to the map, which are known peers
    /// by then.
    pub invited: mpsc::UnboundedReceiver<Vec<OnionAddr>>,
    /// Turns `true` when the map stops: each session tells its peer that
    /// this member is gone and closes, then the task returns.
    pub closing: watch::Receiver<bool>,
}

/// What a session tells the network task.
struct FromSession {
    peer: OnionAddr,
    id: u64,
    news: News,
}

enum News {
    /// Entries of the online list it took from its peer.
    Heard(Vec<OnlineEntry>),
    /// Something happened to its peer's gate characters. What stands now is
    /// read from them, since the network task may have changed them since.
    Gate,
}

/// A finished background job of the network task.
enum Event {
    /// A handshake ended. `dialed` is the peer we dialed, `None` for an
    /// incoming connection.
    Handshake {
        dialed: Option<OnionAddr>,
        result: Result<Accepted<BoxedStream>, HandshakeError>,
        /// A gated map's gate side for the peer, kept for the session.
        gate: Option<Box<PeerGate>>,
    },
    SessionEnded {
        peer: OnionAddr,
        id: u64,
        why: Ended,
    },
    /// The addresses heard of have been saved, or this member's own address
    /// has been taken off its known peers, or that couldn't be done.
    Saved,
    /// A dial only to fetch signed snapshots ended, either way.
    Fetched,
    /// A peer refused after its handshake has been told, or couldn't be.
    TurnedAway,
    /// A re-check of a gated map's characters ended: `own` were this
    /// member's switched-on characters among them, and `started` is from
    /// before it for each session live then. `None` if it failed.
    Rechecked {
        own: Vec<u64>,
        started: BTreeMap<u64, CheckStarted>,
        result: Option<Rechecked>,
    },
}

/// Why a session ended.
#[derive(Debug, Clone, Copy)]
enum Ended {
    /// A `GateDrop` ended it, sent or received.
    Refused(RefusalReason),
    /// One of the two has more sessions than it keeps, and said so
    /// (ADR 0022).
    Surplus,
    /// Anything else, such as a lost connection.
    Lost,
}

/// A live session's gate side, as the network task keeps it.
#[derive(Debug)]
pub(crate) struct LiveGate {
    theirs: PeerCharacters,
    /// Whether the peer was dropped, and that was carried out.
    drop_carried_out: bool,
    /// Whether the session was closed because this member disconnected.
    disconnected: bool,
}

/// Why the network task closes a session.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Close {
    /// None of the peer's characters pass: `GateDrop(reason)`.
    Drop(GateReason),
    /// This member has no character switched on any more (ADR 0014):
    /// it says goodbye, keeps its copy, and only still hears whether the
    /// peer refuses it.
    Disconnect,
    /// This member has more sessions than it keeps (ADR 0022).
    Surplus,
}

/// What the network task keeps of the map's other members.
struct Links {
    me: OnionAddr,
    peers: BTreeMap<OnionAddr, Peer>,
    /// The members on the online list, but for this one.
    listed: BTreeSet<OnionAddr>,
    /// When the list next changes by itself, as of its last change.
    list_changes: Option<Instant>,
    heard_of: HeardOf,
    on_roster: RosterAddresses,
    connections: Connections,
}

impl Links {
    fn is_known(&self, addr: &OnionAddr) -> bool {
        self.peers.get(addr).is_some_and(|p| p.known)
    }

    fn known(&self) -> BTreeSet<OnionAddr> {
        let known = self.peers.iter().filter(|(_, p)| p.known);
        known.map(|(addr, _)| addr.clone()).collect()
    }

    /// The peers with a session.
    fn live(&self) -> Vec<OnionAddr> {
        let live = self.peers.iter().filter(|(_, p)| p.live.is_some());
        live.map(|(addr, _)| addr.clone()).collect()
    }

    /// `addr`'s session, if it is still the one with `id`.
    fn session(&mut self, addr: &OnionAddr, id: u64) -> Option<&mut Live> {
        let live = self.peers.get_mut(addr)?.live.as_mut()?;
        (live.id == id).then_some(live)
    }

    /// How a known peer stands that this member has no session with, and
    /// that it hasn't refused: online, if others say so.
    fn state_without_session(&self, addr: &OnionAddr) -> PeerState {
        match self.listed.contains(addr) {
            true => PeerState::OnlineIndirect,
            false => PeerState::Unreachable { since: now() },
        }
    }

    fn members(&self) -> Members<'_> {
        Members {
            me: &self.me,
            peers: &self.peers,
            listed: &self.listed,
            heard_of: &self.heard_of,
            on_roster: &self.on_roster,
        }
    }
}

/// Notices when the computer has slept. The clock goes on meanwhile. So does
/// [`Instant`] on Windows, but not on Linux or macOS.
struct Sleeps {
    clock: Timestamp,
    at: Instant,
}

impl Sleeps {
    fn new(clock: Timestamp) -> Self {
        let at = Instant::now();
        Self { clock, at }
    }

    /// Whether the computer slept since the last call, which was about
    /// [`WAKE_CHECK`] ago, now that it is `clock`. If so, how much time
    /// [`Instant`] missed.
    fn check(&mut self, clock: Timestamp) -> Option<Duration> {
        let before = std::mem::replace(self, Self::new(clock));
        let by_clock = u64::try_from(clock.0.saturating_sub(before.clock.0)).unwrap_or_default();
        let (by_clock, counted) = (Duration::from_millis(by_clock), before.at.elapsed());
        let missed = by_clock.saturating_sub(counted);
        (missed > SLEPT || counted > WAKE_CHECK + SLEPT).then_some(missed)
    }
}

impl Network {
    /// Runs until `closing` (once every session has said goodbye), until
    /// aborted, or until the member's actor stops.
    pub async fn run(mut self) {
        let mut closing = self.closing.clone();
        self.show_dropped_peers().await;
        let listen = async {
            loop {
                match self.transport.listen(self.map_id, &self.nickname).await {
                    Ok(listener) => break listener,
                    Err(_) => tokio::time::sleep(REDIAL_INTERVAL).await,
                }
            }
        };
        let mut listener = tokio::select! {
            listener = listen => listener,
            () = until_closing(&mut closing) => return,
        };
        let me = listener.onion_addr().clone();
        let policy = self.gate.as_ref().map(|g| &g.policy);
        let keys = self.member.owner_and_signing_key();
        let keys = keys.as_ref().map(|(owner, key)| (*owner, key));
        let membership = Membership::for_map(self.map_id, &self.secret, policy, keys, me.clone());
        let gatekeeper = Arc::new(Gatekeeper::new(membership.clone()));
        // First, as invites wait for it: saving the binding can take
        // seconds on a slow disk (#653).
        self.member.set_own_addr(me.clone());
        self.member.bind_own_addr(&me).await;

        let start = Instant::now();
        let mut heard_of = std::mem::take(&mut self.heard_of);
        heard_of.forget(&me);
        let mut links = Links {
            me: me.clone(),
            peers: BTreeMap::new(),
            listed: BTreeSet::new(),
            list_changes: None,
            heard_of,
            on_roster: RosterAddresses::default(),
            connections: Connections::new(),
        };
        for addr in self.member.known_peers() {
            if addr != me {
                // An invite may have added it just before the map last stopped.
                links.heard_of.is_known_now(&addr);
                let mut peer = Peer {
                    known: true,
                    ..Peer::default()
                };
                // A dropped peer still waits after a restart.
                peer.redial.held = self.retry_instant(&addr);
                peer.redial.refused = peer.redial.held.is_some();
                links.peers.insert(addr, peer);
            }
        }
        // A gated map's member with no character switched on for it is
        // disconnected from it (ADR 0014) until one is switched on: from the
        // start, or once it switches off its last one.
        let mut disconnected = self.member.is_disconnected();
        self.update_list(&mut links, |book| {
            book.set_own_addr(me.clone());
            book.set_away(disconnected);
            for addr in self.member.dropped_peers().keys() {
                book.drop_member(addr);
            }
        });

        let mut tasks: JoinSet<Event> = JoinSet::new();
        let member = self.member.clone();
        tasks.spawn(async move {
            member.forget_own_addr(me).await;
            Event::Saved
        });
        let mut next_session = 0u64;
        let mut listening = true;
        let mut relisten_at = None;
        let (news_tx, mut news_rx) = mpsc::unbounded_channel::<FromSession>();
        // A gated map re-checks its characters and its peers' (ADR 0014):
        // the first time an hour after start (as its timing says), or
        // sooner once a peer's checks go stale.
        let mut next_recheck = self
            .gate
            .as_ref()
            .map(|gate| start + gate.timing().fresh_for());
        let mut in_grace = false;
        let mut switches = self.member.switches_changed();
        let mut roles = self.member.roles_changed().filter(|_| self.gate.is_some());
        let mut acl = acl_in_force(&roles);
        let mut roster = self.member.roster_changed();
        self.follow_roster(&mut links, &mut roster);
        let mut sleeps = Sleeps::new(self.member.clock());
        // While disconnected, a map with an owner key still fetches its
        // known peers' snapshots now and then (ADR 0018): first at once.
        let fetches = keys.is_some();
        let mut next_fetch = (fetches && disconnected).then_some(start);
        loop {
            let mut decide_at = self.close_surplus(&mut links);
            if !disconnected {
                let dials = self.dial_members(&mut links, &membership, &mut tasks);
                soonest(&mut decide_at, dials);
            }
            let own_due = self.member.presence_book().borrow().own_due();
            tokio::select! {
                () = until_closing(&mut closing) => {
                    drop(listener);
                    say_goodbye(&mut links.peers, &mut tasks).await;
                    // What was heard of since the last save isn't worth a
                    // write now: stopping has little time, and peers say it
                    // again.
                    return;
                }
                Some(news) = news_rx.recv() => self.take_news(&mut links, news),
                Some(invited) = self.invited.recv() => self.take_invited(&mut links, &invited),
                () = sleep_until(links.list_changes) => {
                    self.update_list(&mut links, PresenceBook::expire);
                }
                () = sleep_until(own_due) => {
                    self.update_list(&mut links, PresenceBook::renew_own);
                }
                // To close surplus sessions or dial, above.
                () = sleep_until(decide_at) => {}
                () = tokio::time::sleep_until(sleeps.at + WAKE_CHECK) => {
                    if let Some(missed) = sleeps.check(self.member.clock()) {
                        self.woke_up(&mut links, missed);
                    }
                    self.forget_old(&mut links);
                }
                () = sleep_until(links.heard_of.save_at()) => {
                    let (member, saved) = (self.member.clone(), links.heard_of.save());
                    tasks.spawn(async move {
                        member.save_heard_of(saved).await;
                        Event::Saved
                    });
                }
                () = sleep_until(next_recheck) => {
                    next_recheck = None;
                    self.recheck(&links.peers, &mut tasks);
                }
                Ok(()) = switches.changed(), if self.gate.is_some() => {
                    let was = disconnected;
                    disconnected = self.member.is_disconnected();
                    let now = Instant::now();
                    next_fetch = match (fetches && disconnected, was) {
                        (false, _) => None,
                        (true, true) => next_fetch,
                        (true, false) => Some(now + self.fetch_interval()),
                    };
                    self.update_list(&mut links, |book| book.set_away(disconnected));
                    for peer in links.peers.values_mut() {
                        if disconnected {
                            if let Some(Live { gate: Some(gate), close, .. }) = &mut peer.live
                                && let Some(close) = close.take()
                            {
                                gate.disconnected = true;
                                let _ = close.send(Close::Disconnect);
                            }
                        } else if peer.known && peer.live.is_none() && peer.dialing.is_none() {
                            // Back with a character: dial at once.
                            peer.redial.at_once();
                        }
                    }
                }
                Ok(()) = changed(&mut roles) => {
                    let before = std::mem::replace(&mut acl, acl_in_force(&roles));
                    if acl != before {
                        self.forgive(&mut links);
                    }
                    // At once, with no ESI (ADR 0018). (This member's own
                    // characters are switched off by `keep_admitted`.)
                    for addr in links.live() {
                        self.carry_out(&mut links, &addr);
                    }
                    // It also decides which characters that were passed on
                    // are shown.
                    self.update_list(&mut links, |_| ());
                    self.follow_roster(&mut links, &mut roster);
                }
                Ok(()) = roster.changed() => self.follow_roster(&mut links, &mut roster),
                incoming = listener.accept(), if listening => match incoming {
                    // With no character switched on for a gated map, this
                    // member is disconnected from it.
                    Some(_) if disconnected => {}
                    Some(stream) => {
                        let gatekeeper = gatekeeper.clone();
                        let epoch = self.member.epoch();
                        let mut gate = self.peer_gate();
                        tasks.spawn(async move {
                            let result = match &mut gate {
                                Some(gate) => gatekeeper.accept_gated(stream, epoch, gate.as_mut()).await,
                                None => gatekeeper.accept(stream, epoch).await,
                            };
                            Event::Handshake { dialed: None, result, gate }
                        });
                    }
                    None => {
                        listening = false;
                        relisten_at = Some(Instant::now() + REDIAL_INTERVAL);
                    }
                },
                () = sleep_until(relisten_at) => {
                    relisten_at = None;
                    match self.transport.listen(self.map_id, &self.nickname).await {
                        Ok(l) => { listener = l; listening = true; }
                        Err(_) => relisten_at = Some(Instant::now() + REDIAL_INTERVAL),
                    }
                }
                () = sleep_until(next_fetch) => {
                    next_fetch = Some(Instant::now() + self.fetch_interval());
                    for (addr, peer) in &links.peers {
                        if peer.known && peer.live.is_none() && peer.dialing.is_none() {
                            tasks.spawn(fetch(
                                self.transport.clone(),
                                self.map_id,
                                membership.clone(),
                                addr.clone(),
                                self.peer_gate(),
                            ));
                        }
                    }
                }
                Some(joined) = tasks.join_next(), if !tasks.is_empty() => {
                    let Ok(event) = joined else { continue };
                    match event {
                        Event::Handshake { dialed, result, gate } => {
                            if let Some(addr) = &dialed {
                                links.peers.entry(addr.clone()).or_default().dialing = None;
                            }
                            let stopped = self.handshaken(
                                dialed, result, gate, &mut links, &mut tasks,
                                &mut next_session, &news_tx, &mut next_recheck,
                            ).await;
                            if stopped {
                                return;
                            }
                        }
                        Event::Fetched | Event::TurnedAway | Event::Saved => {}
                        Event::Rechecked { own, started, result } => {
                            let next_in = match result {
                                Some(rechecked) => {
                                    self.rechecked(
                                        &rechecked, &started, &mut links, &mut in_grace,
                                    );
                                    self.switch_off_own(&own, &rechecked.checked).await;
                                    rechecked.next_in
                                }
                                None => {
                                    // The ACL needs no check.
                                    self.switch_off_own(&own, &BTreeMap::new()).await;
                                    self.gate.as_ref().map_or(
                                        crate::gate::RECHECK_RETRY,
                                        |gate| gate.timing().retry(),
                                    )
                                }
                            };
                            next_recheck = Some(Instant::now() + next_in);
                        }
                        Event::SessionEnded { peer, id, why } => {
                            // What the session took before it ended (such
                            // as a goodbye) counts, before the disconnect.
                            while let Ok(news) = news_rx.try_recv() {
                                self.take_news(&mut links, news);
                            }
                            self.member.close_session(peer.clone(), id).await;
                            if links.session(&peer, id).is_some() {
                                let was_disconnected =
                                    self.session_ended(&mut links, &peer, why).await;
                                // Back with a character while the session was
                                // still ending: dial at once.
                                if was_disconnected
                                    && !disconnected
                                    && let Some(peer) = links.peers.get_mut(&peer)
                                    && peer.known
                                {
                                    peer.redial.at_once();
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// The live session with `addr` ended. Returns whether that is because
    /// this member had disconnected.
    async fn session_ended(&self, links: &mut Links, addr: &OnionAddr, why: Ended) -> bool {
        // A peer already dropped stays dropped, also if it hung up before its
        // `GateDrop` went out.
        let answer = self.carry_out(links, addr);
        let dropped = answer.as_ref().and_then(Answer::dropped);
        let live = links.peers.get_mut(addr).and_then(|peer| peer.live.take());
        let live = live.expect("the session was live");
        let closed_here = live.surplus;
        let why = match (dropped, why) {
            (Some(dropped), _) => {
                Ended::Refused(RefusalReason::TheirCharactersRefused(dropped.reason))
            }
            (None, Ended::Lost) if closed_here => Ended::Surplus,
            (None, why) => why,
        };
        let surplus = matches!(why, Ended::Surplus);
        if !closed_here {
            match surplus {
                true => links.connections.was_surplus(),
                false => links.connections.lost_one(),
            }
        }
        self.update_list(links, |book| book.disconnected(addr, surplus));
        let state = match why {
            Ended::Refused(reason) => PeerState::Refused(reason),
            Ended::Surplus | Ended::Lost => PeerState::Unreachable { since: now() },
        };
        self.failed(links, addr, state, false, dropped).await;
        live.gate.is_some_and(|gate| gate.disconnected)
    }

    /// Changes the online list with `f`, and carries out what that changes:
    /// what is shown of the members, and when they are dialed.
    fn update_list<T>(&self, links: &mut Links, f: impl FnOnce(&mut PresenceBook) -> T) -> T {
        let mut result = None;
        let online = self.member.presence_book();
        online.send_modify(|book| result = Some(f(book)));
        let (listed, view) = {
            let book = online.borrow();
            // First: a member that goes stale after this is taken in by it.
            links.list_changes = book.next_deadline();
            (book.listed(), book.view(|id| self.member.admits(id)))
        };
        self.member.publish_presence(view);
        for addr in listed.difference(&links.listed) {
            if let Some(peer) = links.peers.get_mut(addr)
                && peer.live.is_none()
            {
                peer.redial.start_over();
            }
        }
        links.listed = listed;
        for (addr, peer) in &links.peers {
            if !peer.known || peer.is_open() {
                continue;
            }
            let state = self.member.peer_state(addr);
            let changes = match state {
                None | Some(PeerState::Connecting | PeerState::Unreachable { .. }) => {
                    links.listed.contains(addr)
                }
                Some(PeerState::OnlineIndirect) => !links.listed.contains(addr),
                Some(PeerState::Connected | PeerState::Refused(_)) => false,
            };
            if changes {
                let state = links.state_without_session(addr);
                self.member.set_peer_state(addr, state);
            }
        }
        result.expect("the change was made")
    }

    /// Closes the sessions that are more than this member keeps (ADR 0022).
    /// If there is one it can't close yet, returns when it can.
    fn close_surplus(&self, links: &mut Links) -> Option<Instant> {
        while open_sessions(&links.peers) > TARGET_SESSIONS {
            match links.members().surplus(false) {
                Ok(addr) => self.close_as_surplus(links, &addr),
                Err(at) => return at,
            }
        }
        None
    }

    fn close_as_surplus(&self, links: &mut Links, addr: &OnionAddr) {
        let Some(peer) = links.peers.get_mut(addr) else {
            return;
        };
        if let Some(live) = &mut peer.live {
            live.surplus = true;
            if let Some(close) = live.close.take() {
                let _ = close.send(Close::Surplus);
            }
        }
        (self.member).set_peer_state(addr, links.state_without_session(addr));
    }

    /// Dials whom this member is to connect to now (ADR 0022). Returns when
    /// to decide again.
    fn dial_members(
        &self,
        links: &mut Links,
        membership: &Membership,
        tasks: &mut JoinSet<Event>,
    ) -> Option<Instant> {
        let members = Members {
            me: &links.me,
            peers: &links.peers,
            listed: &links.listed,
            heard_of: &links.heard_of,
            on_roster: &links.on_roster,
        };
        let dials = (links.connections).dials(&members, self.member.clock());
        for (addr, source) in dials.now {
            let peer = links.peers.entry(addr.clone()).or_default();
            peer.dialing = Some(source);
            peer.redial.dialing();
            if peer.known && self.member.peer_state(&addr).is_none() {
                self.member.set_peer_state(&addr, PeerState::Connecting);
            }
            tasks.spawn(dial(
                self.transport.clone(),
                self.map_id,
                membership.clone(),
                addr,
                self.member.epoch(),
                self.peer_gate(),
            ));
        }
        dials.next
    }

    /// The known peers that stay dropped until they pass, if they were. Not
    /// those that were forgotten as they were dropped and are known only from
    /// a further invite since: nothing is saved of their wait.
    fn dropped_until_they_pass(&self, links: &Links) -> BTreeSet<OnionAddr> {
        let drops = self.member.gate_drops();
        let saved = |addr: &OnionAddr| dropped::retry_at(&drops, addr.as_str()).is_some();
        let known = links.peers.iter().filter(|(_, p)| p.known);
        (known.filter(|(addr, p)| p.redial.held.is_none() || saved(addr)))
            .map(|(addr, _)| addr.clone())
            .collect()
    }

    /// The ACL has changed, so it may admit those again that this member
    /// refused and then forgot, or never knew: they don't wait any longer.
    fn forgive(&self, links: &mut Links) {
        let staying = self.dropped_until_they_pass(links);
        let undropped = self.update_list(links, |book| book.undrop(&staying, Duration::ZERO));
        for addr in undropped {
            if let Some(peer) = links.peers.get_mut(&addr) {
                peer.redial.held = None;
            }
        }
    }

    /// Takes the addresses to dial from the map's `roster`. In a map with an
    /// ACL, only those of members with a character on it.
    fn follow_roster(&self, links: &mut Links, roster: &mut watch::Receiver<Vec<RosterEntry>>) {
        let roster = roster.borrow_and_update();
        (links.on_roster).update(&roster, &links.me, |id| self.member.admits(id));
    }

    /// A further invite to the map lists `invited`: those that weren't known
    /// peers are from now on, and it dials them all as soon as it may.
    fn take_invited(&self, links: &mut Links, invited: &[OnionAddr]) {
        let known = self.member.known_peers();
        let invited = invited.iter();
        for addr in invited.filter(|addr| **addr != links.me && known.contains(addr)) {
            if !links.is_known(addr) {
                links.heard_of.is_known_now(addr);
            }
            let saved_wait = self.retry_instant(addr);
            let peer = links.peers.entry(addr.clone()).or_default();
            peer.known = true;
            // One that either side dropped or refused waits as before.
            peer.redial.held = peer.redial.held.max(saved_wait);
            peer.redial.refused |= saved_wait.is_some();
            if peer.live.is_none() && !peer.redial.refused {
                peer.redial.at_once();
            }
        }
        // Shows those that others say are online.
        self.update_list(links, |_| ());
    }

    /// The computer has woken up, and [`Instant`] `missed` some of the time.
    fn woke_up(&self, links: &mut Links, missed: Duration) {
        self.update_list(links, |book| book.slept(missed));
        for (addr, peer) in &mut links.peers {
            let held = peer.redial.held;
            peer.redial.at_once();
            // An hour is an hour, slept or not. Only the wait of a peer that
            // was known when it was dropped is saved.
            let held = held.and_then(|at| at.checked_sub(missed));
            peer.redial.held = self.retry_instant(addr).or(held);
        }
    }

    /// Forgets addresses that nothing is known of any more, and that a peer
    /// it doesn't know was dropped.
    fn forget_old(&self, links: &mut Links) {
        if self.gate.is_some() {
            let staying = self.dropped_until_they_pass(links);
            self.update_list(links, |book| book.undrop(&staying, DROPPED_REDIAL));
        }
        links.heard_of.drop_old(self.member.clock());
        let (listed, heard_of) = (&links.listed, &links.heard_of);
        let on_roster = &links.on_roster;
        links.peers.retain(|addr, peer| {
            peer.known
                || peer.live.is_some()
                || peer.dialing.is_some()
                || !peer.redial.is_over()
                || listed.contains(addr)
                || heard_of.contains(addr)
                // Or a dead one would seem never to have been tried.
                || on_roster.contains(addr)
        });
    }

    /// Starts a re-check of this member's switched-on characters and every
    /// live peer's passing ones, in one batch for the map (ADR 0014).
    /// Runs as a task: ESI is never awaited here.
    fn recheck(&self, peers: &BTreeMap<OnionAddr, Peer>, tasks: &mut JoinSet<Event>) {
        let Some(gate) = self.gate.clone() else {
            return;
        };
        let own = self.member.switched_on();
        let mut ids: BTreeSet<u64> = own.iter().copied().collect();
        let mut started = BTreeMap::new();
        for peer in peers.values() {
            if let Some(Live {
                id,
                gate: Some(gate),
                ..
            }) = &peer.live
            {
                started.insert(*id, gate.theirs.check_started());
                ids.extend(gate.theirs.now().passing);
            }
        }
        tasks.spawn(async move {
            let result = gate.recheck(ids.into_iter().collect()).await;
            Event::Rechecked {
                own,
                started,
                result,
            }
        });
    }

    /// Acts on a re-check (ADR 0014) of each live peer's characters;
    /// reports ESI being unreachable within the grace period.
    fn rechecked(
        &self,
        rechecked: &Rechecked,
        started: &BTreeMap<u64, CheckStarted>,
        links: &mut Links,
        in_grace: &mut bool,
    ) {
        let checked = &rechecked.checked;
        for addr in links.live() {
            if let Some(Live {
                id,
                gate: Some(gate),
                ..
            }) = &links.peers[&addr].live
            {
                gate.theirs.rechecked(started.get(id), checked);
                self.carry_out(links, &addr);
            }
        }
        let grace: Vec<u64> = checked
            .iter()
            .filter(|(_, c)| c.in_grace)
            .map(|(id, _)| *id)
            .collect();
        if !grace.is_empty() && !*in_grace {
            self.member.report(Status::EsiUnreachableInGrace {
                characters: grace.clone(),
            });
        }
        *in_grace = !grace.is_empty();
    }

    /// Switches off this member's characters among `own` that a re-check
    /// found outside the policy, and those off the ACL that an earlier try
    /// couldn't.
    async fn switch_off_own(&self, own: &[u64], checked: &BTreeMap<u64, Checked>) {
        for &id in own {
            let verdict = checked.get(&id).map(|c| c.verdict);
            let why = if !self.member.admits(id) {
                OffReason::NotAdmitted
            } else if verdict == Some(Verdict::NotAllowed) {
                OffReason::NotAllowed
            } else {
                continue;
            };
            self.member.switch_off_failing(id, why).await;
        }
    }

    /// Carries out what stands for a live peer's gate characters (ADR 0014):
    /// shows their checks, and the presence only of those that pass. The
    /// first time that is a drop, whatever the reason, it reports the peer
    /// refused and has its session close with `GateDrop`; the rest follows
    /// once the session has ended ([`failed`](Self::failed)). Returns what it
    /// carried out, in a gated map.
    fn carry_out(&self, links: &mut Links, addr: &OnionAddr) -> Option<Answer> {
        let live = links.peers.get_mut(addr)?.live.as_mut()?;
        let gate = live.gate.as_mut()?;
        let answer = gate.theirs.now();
        if let Some(&Dropped { reason, .. }) = answer.dropped()
            && !gate.drop_carried_out
        {
            gate.drop_carried_out = true;
            if let Some(close) = live.close.take() {
                let _ = close.send(Close::Drop(reason));
            }
            let state = PeerState::Refused(RefusalReason::TheirCharactersRefused(reason));
            self.member.set_peer_state(addr, state);
            self.member.report(Status::PeerDropped {
                peer: addr.clone(),
                reason,
            });
        }
        self.update_list(links, |book| match answer.dropped() {
            Some(_) => book.drop_member(addr),
            None => book.show_only(addr, &answer.passing),
        });
        self.member.update_gate_characters(addr, |characters| {
            characters.clone_from(&answer.shown);
        });
        Some(answer)
    }

    /// Takes in what a session told, if that session is still the peer's
    /// live one.
    fn take_news(&self, links: &mut Links, news: FromSession) {
        let FromSession {
            peer: addr,
            id,
            news,
        } = news;
        let Some(live) = links.session(&addr, id) else {
            return;
        };
        match news {
            News::Heard(entries) => {
                let passing = live.gate.as_ref().map(|gate| gate.theirs.now().passing);
                let known = links.known();
                let online = self.update_list(links, |book| {
                    book.heard(&addr, entries, passing.as_ref(), &known)
                });
                let clock = self.member.clock().0;
                for (member, age) in online {
                    let ago = i64::try_from(age.as_millis()).unwrap_or(i64::MAX);
                    let at = Timestamp(clock.saturating_sub(ago));
                    let is_known = known.contains(&member);
                    let on_list = |addr: &OnionAddr| links.listed.contains(addr);
                    links
                        .heard_of
                        .saw_online(&member, &addr, at, is_known, on_list);
                }
            }
            News::Gate => {
                self.carry_out(links, &addr);
            }
        }
    }

    /// A dial or a handshake with a peer failed, or its session ended:
    /// records how it stands, and when it may be dialed again. `dialed` is
    /// whether this member dialed it; `dropped` why this member's gate turned
    /// the peer down, if it did.
    async fn failed(
        &self,
        links: &mut Links,
        addr: &OnionAddr,
        state: PeerState,
        dialed: bool,
        dropped: Option<&Dropped>,
    ) {
        let peer = links.peers.entry(addr.clone()).or_default();
        if peer.live.is_some() {
            return;
        }
        match dialed {
            true => peer.redial.failed(),
            false => peer.redial.wait(),
        }
        peer.redial.refused |= matches!(state, PeerState::Refused(_));
        let known = peer.known;
        // How long one that isn't a known peer waits after a refusal that
        // stands. (Known ones have rules of their own.)
        let in_an_hour = Some(Instant::now() + DROPPED_REDIAL);
        // One that is only heard of stays on the list if this member couldn't
        // check it, or it would never be dialed again.
        if let PeerState::Refused(RefusalReason::TheirCharactersRefused(reason)) = state
            && (known || is_final(reason))
        {
            self.update_list(links, |book| book.drop_member(addr));
        }
        if known {
            let contact = match state {
                PeerState::Refused(RefusalReason::TheirCharactersRefused(
                    GateReason::NotAllowed,
                )) => Contact::NotAllowed {
                    characters: dropped.map(|d| d.characters.clone()).unwrap_or_default(),
                    fresh_until: dropped.and_then(|d| d.fresh_until),
                },
                PeerState::Refused(RefusalReason::TheirCharactersRefused(
                    GateReason::NotAdmitted,
                )) => Contact::NotAdmitted,
                PeerState::Refused(RefusalReason::OurCharactersRefused(GateReason::NotAllowed)) => {
                    Contact::DroppedUs
                }
                _ => Contact::Other,
            };
            let forgotten = self.contact(addr, contact, dialed).await;
            if let Some(peer) = links.peers.get_mut(addr) {
                peer.known = !forgotten;
                peer.redial.held = match forgotten {
                    true => in_an_hour,
                    false => self.retry_instant(addr),
                };
            }
            if forgotten {
                // It is only checked again if it dials in, or if it is on the
                // map's roster.
                links.heard_of.forget(addr);
                return;
            }
        } else {
            let (for_good, by_us) = match state {
                PeerState::Refused(RefusalReason::TheirCharactersRefused(reason)) => {
                    (is_final(reason), true)
                }
                PeerState::Refused(RefusalReason::OurCharactersRefused(reason)) => {
                    (is_final(reason), false)
                }
                _ => (false, false),
            };
            if for_good && by_us {
                links.heard_of.forget(addr);
            }
            // As with a known peer that dropped this member.
            if for_good && let Some(peer) = links.peers.get_mut(addr) {
                peer.redial.held = in_an_hour;
            }
            // One that was only heard of, or is only on the roster, isn't
            // shown until it connects.
            if dialed {
                return;
            }
        }
        let state = match state {
            PeerState::Unreachable { .. } if links.listed.contains(addr) => {
                PeerState::OnlineIndirect
            }
            state => state,
        };
        self.member.set_peer_state(addr, state);
    }

    /// In a gated map, records a contact with a known peer for the
    /// dropped-peer rules (ADR 0014). `true` if the peer is now
    /// forgotten.
    async fn contact(&self, addr: &OnionAddr, contact: Contact, dialed: bool) -> bool {
        let Some(gate) = &self.gate else {
            return false;
        };
        let now = gate.services.now();
        self.member
            .update_gate_drops(addr, |drops| {
                dropped::record(drops, addr.as_str(), contact, dialed, now) == dropped::Fate::Forget
            })
            .await
    }

    /// How often a disconnected member fetches snapshots.
    fn fetch_interval(&self) -> Duration {
        match self.gate.as_ref().map(MapGate::timing) {
            Some(crate::RecheckTiming::Every(interval)) => interval,
            _ => ROLES_FETCH_INTERVAL,
        }
    }

    /// When a dropped peer may be dialed again, if it is one.
    fn retry_instant(&self, addr: &OnionAddr) -> Option<Instant> {
        let now = self.gate.as_ref()?.services.now();
        let at = dropped::retry_at(&self.member.gate_drops(), addr.as_str())?;
        Some(Instant::now() + at.duration_since(now).unwrap_or_default())
    }

    /// Shows each dropped peer's last gate characters, as the map's cache
    /// has them, after a restart: they are shown until it is forgotten.
    async fn show_dropped_peers(&self) {
        let Some(gate) = &self.gate else {
            return;
        };
        for (addr, dropped) in self.member.dropped_peers() {
            let checked = gate.cached(&dropped.characters).await;
            self.member
                .update_gate_characters(&addr, |characters| characters.extend(checked));
        }
    }

    /// Shows `peer`'s gate characters as a handshake's gate step checked
    /// them, if it checked any.
    fn show_handshake_checks(&self, peer: &OnionAddr, answer: Option<&Answer>) {
        if let Some(answer) = answer.filter(|answer| !answer.shown.is_empty()) {
            self.member.update_gate_characters(peer, |characters| {
                characters.clone_from(&answer.shown);
            });
        }
    }

    /// A gated map's gate side for one new handshake, showing the
    /// characters switched on right now.
    fn peer_gate(&self) -> Option<Box<PeerGate>> {
        let gate = self.gate.as_ref()?;
        Some(Box::new(
            gate.peer(self.member.switched_on(), self.member.clone()),
        ))
    }

    /// Deals with a finished handshake. Returns `true` if the actor has
    /// stopped.
    ///
    /// In a gated map, a handshake only succeeds once the peer has passed
    /// the gate, so a peer becomes a known peer only then (ADR 0014).
    #[allow(clippy::too_many_arguments)]
    async fn handshaken(
        &self,
        dialed: Option<OnionAddr>,
        result: Result<Accepted<BoxedStream>, HandshakeError>,
        gate: Option<Box<PeerGate>>,
        links: &mut Links,
        tasks: &mut JoinSet<Event>,
        next_session: &mut u64,
        news: &mpsc::UnboundedSender<FromSession>,
        next_recheck: &mut Option<Instant>,
    ) -> bool {
        let was_dialed = dialed.is_some();
        let accepted = match result {
            Ok(accepted) => accepted,
            Err(HandshakeError::Refused { peer, refusal }) => {
                let answer = gate.map(|gate| gate.theirs().now());
                self.show_handshake_checks(&peer, answer.as_ref());
                let state = PeerState::Refused(refusal.into());
                let dropped = answer.as_ref().and_then(Answer::dropped);
                self.failed(links, &peer, state, was_dialed, dropped).await;
                return false;
            }
            // A peer with no character switched on fetched our snapshots
            // (ADR 0018): no refusal, and nothing to remember it by.
            Err(HandshakeError::Fetched { .. }) => return false,
            Err(e) => {
                // An incoming connection that failed says nothing about any
                // peer: its claimed address isn't proven.
                if let Some(addr) = dialed {
                    let state = match e {
                        HandshakeError::BadProof => PeerState::Refused(RefusalReason::NotAMember),
                        HandshakeError::Unsupported { peer, .. } => {
                            PeerState::Refused(RefusalReason::UnsupportedVersion(peer))
                        }
                        _ => PeerState::Unreachable {
                            since: match self.member.peer_state(&addr) {
                                Some(PeerState::Unreachable { since }) => since,
                                _ => now(),
                            },
                        },
                    };
                    self.failed(links, &addr, state, true, None).await;
                }
                return false;
            }
        };

        let peer = accepted.peer;
        if peer == links.me {
            return false;
        }
        // The ACL may have changed since the handshake checked it, and the
        // peer hasn't got that one. A change from now on is acted on after
        // this returns, when the session is live.
        let answer = gate.as_ref().map(|gate| gate.theirs().registered());
        if let Some(dropped) = answer.as_ref().and_then(Answer::dropped) {
            self.show_handshake_checks(&peer, answer.as_ref());
            let reason = dropped.reason;
            let state = PeerState::Refused(RefusalReason::TheirCharactersRefused(reason));
            self.failed(links, &peer, state, was_dialed, Some(dropped))
                .await;
            tasks.spawn(turn_away(accepted.stream, self.member.clone(), reason));
            return false;
        }
        let dialer = if dialed.is_some() {
            links.me.clone()
        } else {
            peer.clone()
        };
        let id = *next_session;
        *next_session += 1;
        let (out_tx, out_rx) = mpsc::unbounded_channel();
        let opened = self
            .member
            .open_session(SessionStart {
                peer: peer.clone(),
                me: links.me.clone(),
                dialer,
                epoch: accepted.epoch,
                id,
                out: out_tx,
            })
            .await;
        match opened {
            SessionOutcome::Opened => {
                self.show_handshake_checks(&peer, answer.as_ref());
                let is_open = links.peers.get(&peer).is_some_and(Peer::is_open);
                if !is_open && open_sessions(&links.peers) >= MAX_SESSIONS {
                    // Full: another one makes room for it.
                    if let Ok(surplus) = links.members().surplus(true) {
                        self.close_as_surplus(links, &surplus);
                    }
                }
                let (close, closed) = oneshot::channel();
                let live_gate = gate.as_ref().map(|gate| {
                    // Re-checked once the handshake's checks go stale.
                    let due = Instant::now() + gate.due_in();
                    *next_recheck = Some(next_recheck.map_or(due, |t| t.min(due)));
                    LiveGate {
                        theirs: gate.theirs().clone(),
                        drop_carried_out: false,
                        disconnected: false,
                    }
                });
                if !links.is_known(&peer) {
                    links.heard_of.is_known_now(&peer);
                }
                let entry = links.peers.entry(peer.clone()).or_default();
                entry.known = true;
                entry.redial.connected();
                entry.live = Some(Live {
                    id,
                    since: Instant::now(),
                    close: Some(close),
                    surplus: false,
                    gate: live_gate,
                });
                self.update_list(links, |book| book.connected(peer.clone()));
                self.contact(&peer, Contact::Passed, was_dialed).await;
                self.member.set_peer_state(&peer, PeerState::Connected);
                self.member.connected_to(&peer).await;
                tasks.spawn(session(
                    accepted.stream,
                    out_rx,
                    self.member.clone(),
                    peer,
                    id,
                    news.clone(),
                    self.closing.clone(),
                    gate,
                    closed,
                ));
            }
            SessionOutcome::Duplicate => {}
            SessionOutcome::Refused(refusal) => {
                let state = PeerState::Refused(refusal.into());
                self.failed(links, &peer, state, was_dialed, None).await;
            }
            SessionOutcome::Failed => {
                let state = PeerState::Unreachable { since: now() };
                self.failed(links, &peer, state, was_dialed, None).await;
            }
            SessionOutcome::Stopped => return true,
        }
        false
    }
}

/// Whether a refusal for `reason` stands until something changes, rather than
/// being down to a check that didn't work out.
fn is_final(reason: GateReason) -> bool {
    match reason {
        GateReason::NotAllowed | GateReason::NotAdmitted => true,
        GateReason::BadToken | GateReason::Unverifiable => false,
    }
}

/// The ACL in force, if there is one (ADR 0018).
fn acl_in_force(held: &Option<watch::Receiver<RoleSnapshots>>) -> Option<Acl> {
    held.as_ref()?.borrow().roles().acl().cloned()
}

/// Waits for `watch` to change; never, without one.
async fn changed<T>(watch: &mut Option<watch::Receiver<T>>) -> Result<(), watch::error::RecvError> {
    match watch {
        Some(watch) => watch.changed().await,
        None => std::future::pending().await,
    }
}

/// Waits for `future`'s result; never, without one.
async fn finished<T>(future: &mut Option<BoxFuture<'_, T>>) -> T {
    match future {
        Some(future) => future.await,
        None => std::future::pending().await,
    }
}

/// Waits until the map is stopping. Never returns if the map can no longer
/// be stopped that way.
async fn until_closing(closing: &mut watch::Receiver<bool>) {
    if closing.wait_for(|c| *c).await.is_err() {
        std::future::pending::<()>().await;
    }
}

/// The map is stopping: waits until every session has told its peer that this
/// member is gone, and closed.
async fn say_goodbye(peers: &mut BTreeMap<OnionAddr, Peer>, tasks: &mut JoinSet<Event>) {
    while peers.values().any(|p| p.live.is_some()) {
        match tasks.join_next().await {
            Some(Ok(Event::SessionEnded { peer, id, .. })) => {
                if let Some(p) = peers.get_mut(&peer) {
                    p.live.take_if(|live| live.id == id);
                }
            }
            Some(_) => {}
            None => return,
        }
    }
}

/// Waits until one of `characters`' tokens is due to be checked again;
/// never, in an ungated map.
async fn retry_due(characters: Option<&PeerCharacters>) {
    match characters {
        Some(characters) => characters.retry_due().await,
        None => std::future::pending().await,
    }
}

async fn dial(
    transport: Arc<dyn Transport>,
    map_id: MapId,
    membership: Membership,
    peer: OnionAddr,
    epoch: Option<polarized_core::Epoch>,
    mut gate: Option<Box<PeerGate>>,
) -> Event {
    let result = match transport.dial(map_id, &peer).await {
        Ok(stream) => match &mut gate {
            Some(gate) => {
                polarized_net::dial_gated(stream, &membership, &peer, epoch, gate.as_mut()).await
            }
            None => polarized_net::dial(stream, &membership, &peer, epoch).await,
        },
        Err(e) => Err(HandshakeError::Frame(FrameError::Io(e))),
    };
    Event::Handshake {
        dialed: Some(peer),
        result,
        gate,
    }
}

/// Dials `peer` only to swap signed snapshots (ADR 0018); `gate` keeps
/// what the peer shows. Either way, nothing else comes of it.
async fn fetch(
    transport: Arc<dyn Transport>,
    map_id: MapId,
    membership: Membership,
    peer: OnionAddr,
    gate: Option<Box<PeerGate>>,
) -> Event {
    if let (Some(mut gate), Ok(stream)) = (gate, transport.dial(map_id, &peer).await) {
        let _ = polarized_net::fetch_roles(stream, &membership, &peer, gate.as_mut()).await;
    }
    Event::Fetched
}

/// Refuses a peer whose handshake succeeded, before any session with it:
/// sends the signed snapshots, so it learns of the ACL that refuses it
/// (ADR 0018), then `GateDrop`.
async fn turn_away(mut stream: BoxedStream, member: Member, reason: GateReason) -> Event {
    let telling = async {
        if let Some(mut held) = member.roles_changed() {
            send_roles(&mut stream, &mut held).await?;
        }
        write_msg(&mut stream, &PeerMsg::GateDrop(reason)).await?;
        stream.shutdown().await.map_err(FrameError::Io)
    };
    let _ = tokio::time::timeout(HANDSHAKE_TIMEOUT, telling).await;
    Event::TurnedAway
}

/// Moves sync messages between one peer's stream and the map's actor until
/// either side closes. The actor closes its side by dropping the sender of
/// `out` (a duplicate connection, or garbage from the peer).
///
/// Also sends the online list, with the member's own presence: first thing,
/// then what is news to the peer (at most once per
/// [`PRESENCE_INTERVAL`](crate::PRESENCE_INTERVAL)), and that this member is
/// gone when the map stops. Takes the peer's at the allowed rate, and drops
/// the rest.
///
/// Sends the peer the map's kills it doesn't have, after everything else, and
/// takes its kills, dropping messages that come too fast (ADR 0019).
///
/// Reads the next message only once the actor has handled the last one and
/// the peer's [`Pace`] allows it, and ends once nothing has arrived for
/// [`IDLE_TIMEOUT`](crate::IDLE_TIMEOUT). The rest goes on while reading
/// waits.
///
/// In a gated map, `gate` is the peer's gate side from the handshake, held
/// for the whole session so its token check keeps owners pinned (ADR 0014):
/// - the peer's `GateToken`s renew its characters' tokens, or add a
///   character once it is looked up; its `GateForget`s remove one; a
///   character whose token lapses is dropped. What that means for the
///   peer is up to its [`PeerCharacters`], and the network task carries it
///   out.
/// - this member's tokens are renewed before they expire, and its
///   characters switched on and off are sent as they change.
///
/// In a map with an owner key (ADR 0018), it sends the member's signed
/// snapshots once at the start and again whenever they change, and hands
/// the peer's to the member to keep. A peer sending snapshots in any other
/// map is closed on.
///
/// `close` closes the session: with `GateDrop` (ADR 0014), with a goodbye
/// when this member has disconnected, or with `Surplus` when it has too many
/// (ADR 0022). A `GateDrop` or `Surplus` from the peer closes it too.
///
/// This member often disconnects because of the very ACL its peer is about to
/// drop it for (ADR 0018). So after that goodbye, as after a failed write, it
/// goes on reading for the peer's `GateDrop`, for up to
/// [`LAST_WORDS_TIMEOUT`]. A disconnected member takes in only that and
/// signed snapshots, and nothing of the map.
#[allow(clippy::too_many_arguments)]
async fn session(
    stream: BoxedStream,
    mut out: mpsc::UnboundedReceiver<Vec<u8>>,
    member: Member,
    peer: OnionAddr,
    id: u64,
    news: mpsc::UnboundedSender<FromSession>,
    mut closing: watch::Receiver<bool>,
    gate: Option<Box<PeerGate>>,
    mut close: oneshot::Receiver<Close>,
) -> Event {
    let gated = gate.is_some();
    let mut stopping = closing.clone();
    // In a map with an owner key, the signed snapshots (ADR 0018).
    let mut roles = member.roles_changed();
    let owner = member.owner_key();
    let (theirs, mut ours) = gate.map(|g| g.into_session()).unzip();
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = FrameReader::new(IdleReader::new(reader));
    let phase = watch::Sender::new(Phase::Open);
    let peer_has = PeerHas::default();
    let reports_held = ReportsHeld::default();
    let read = async {
        let mut online_pace = online_sharing::pace_received();
        let tell = |what: News| {
            let _ = news.send(FromSession {
                peer: peer.clone(),
                id,
                news: what,
            });
        };
        // The peer's tokens being checked: lookups run here, off the loop,
        // so sync, presence and lapses carry on meanwhile.
        let mut checking: JoinSet<Option<TokenChecked>> = JoinSet::new();
        // The actor's work on the last message, if it needs any: nothing
        // more is read until it is done, so a peer has at most one message
        // in the actor's queue, which this member's own edits share. `false`
        // if the actor has stopped.
        let mut handling: Option<BoxFuture<'_, bool>> = None;
        let mut pace = Pace::of_received();
        let mut kills_pace = kill_sharing::pace_received();
        // Whether the peer sent kills while this member was disconnected.
        let mut left_out_kills = false;
        // Since when this member has been reading, while it does.
        let mut reading_since: Option<Instant> = None;
        let mut phases = phase.subscribe();
        // When it stops waiting for the peer's last words. Time it spends on
        // a message itself, such as on a slow disk, doesn't count.
        let mut give_up_at: Option<Instant> = None;
        let mut handling_since: Option<Instant> = None;
        loop {
            handling_since = handling
                .is_some()
                .then(|| handling_since.unwrap_or_else(Instant::now));
            // Slows a peer down that sends too fast. Only reading waits: the
            // rest of the session carries on.
            let wait = pace
                .wait_until()
                .filter(|_| *phase.borrow() != Phase::HungUp);
            let reading = handling.is_none() && wait.is_none();
            // Silence counts from the last bytes, or from when reading went
            // on after a wait: the peer may have sent some meanwhile.
            reading_since = reading.then(|| reading_since.unwrap_or_else(Instant::now));
            let idle_at = reading_since.map(|since| reader.get_ref().idle_at(since));
            let characters = theirs.as_ref().map(|theirs| &theirs.characters);
            let lapse = characters.and_then(PeerCharacters::next_lapse);
            let msg = tokio::select! {
                msg = reader.read(), if reading => {
                    pace.count_one();
                    msg
                }
                () = sleep_until(wait) => continue,
                () = sleep_until(idle_at) => {
                    // Bytes may have arrived in the same instant.
                    match tokio::time::timeout(Duration::ZERO, reader.read()).await {
                        Ok(msg) => {
                            pace.count_one();
                            msg
                        }
                        Err(_) => {
                            let since = reading_since.expect("only idle while reading");
                            if reader.get_ref().idle_at(since) > Instant::now() {
                                // Part of a message has arrived meanwhile.
                                continue;
                            }
                            // No goodbye: a write to a dead connection
                            // could hang.
                            return End::Ended(Ended::Lost);
                        }
                    }
                }
                running = finished(&mut handling) => {
                    if !running {
                        return End::Ended(Ended::Lost);
                    }
                    handling = None;
                    let took = handling_since.map_or(Duration::ZERO, |since| since.elapsed());
                    give_up_at = give_up_at.map(|at| at + took);
                    continue;
                }
                Ok(()) = phases.changed() => {
                    if matches!(*phases.borrow_and_update(), Phase::Disconnected | Phase::HungUp) {
                        give_up_at = Some(Instant::now() + LAST_WORDS_TIMEOUT);
                        handling_since = None;
                    }
                    continue;
                }
                () = sleep_until(give_up_at), if handling.is_none() => return End::Ended(Ended::Lost),
                () = retry_due(characters) => {
                    let theirs = theirs.as_ref().expect("only gated sessions retry");
                    for token in theirs.characters.due_retries() {
                        if checking.len() < MAX_GATE_CHECKS {
                            checking.spawn(theirs.check(token));
                        }
                    }
                    continue;
                }
                Some(done) = checking.join_next(), if !checking.is_empty() => {
                    if let Ok(Some(token)) = done {
                        let characters = characters.expect("only gated sessions check tokens");
                        characters.token_checked(token);
                        tell(News::Gate);
                    }
                    continue;
                }
                () = sleep_until(lapse) => {
                    let answer = characters.expect("only gated sessions lapse").lapse();
                    tell(News::Gate);
                    // (A peer dropped before this is still read, so its
                    // session ends if it hangs up or switches off.)
                    if answer.gone.is_some() && answer.changed {
                        // Too late to tell it.
                        if give_up_at.is_some() {
                            return End::Ended(Ended::Lost);
                        }
                        // Nothing more is taken from it while it is told.
                        let (mut unread, _) = reader.into_parts();
                        let since = reading_since.unwrap_or_else(Instant::now);
                        // (The last message it took is still seen through.)
                        let handled = async {
                            if let Some(handling) = handling {
                                handling.await;
                            }
                        };
                        let silent = async {
                            tokio::select! {
                                () = unread.until_silent(since) => {}
                                // It can't be told any more.
                                Ok(_) = phases.wait_for(|p| *p != Phase::Open) => {}
                            }
                        };
                        tokio::join!(silent, handled);
                        return End::Ended(Ended::Lost);
                    }
                    continue;
                }
            };
            let phase = *phase.borrow();
            match msg {
                // Disconnected, it takes in nothing of the map (ADR 0014).
                Ok(
                    PeerMsg::Sync(_)
                    | PeerMsg::Online(_)
                    | PeerMsg::Kills(_)
                    | PeerMsg::GateToken { .. },
                ) if phase.disconnected()
                    || (phase == Phase::HungUp && member.is_disconnected()) =>
                {
                    // On again, it gets those in the next session.
                    if !member.is_disconnected() {
                        return End::Ended(Ended::Lost);
                    }
                }
                Ok(PeerMsg::Sync(bytes)) => {
                    handling = Some(Box::pin(member.receive(peer.clone(), id, bytes)));
                }
                Ok(PeerMsg::GateDrop(reason)) if gated => {
                    return End::Ended(Ended::Refused(RefusalReason::OurCharactersRefused(reason)));
                }
                Ok(PeerMsg::Surplus) => return End::Ended(Ended::Surplus),
                Ok(PeerMsg::Online(entries)) => {
                    if online_pace.wait_until().is_none() {
                        online_pace.count_one();
                        reports_held.sent_us(&entries);
                        tell(News::Heard(entries));
                    }
                }
                // Disconnected, it takes none (ADR 0020). The session is about
                // to end, once its goodbye is written.
                Ok(PeerMsg::Kills(_)) if member.is_disconnected() => left_out_kills = true,
                // On again before that. The peer won't send those again in
                // this session, but in the next one it does.
                Ok(PeerMsg::Kills(_)) if left_out_kills => return End::Ended(Ended::Lost),
                Ok(PeerMsg::Kills(news)) => {
                    // A gated map takes them only from a peer that passes
                    // the gate (ADR 0019).
                    let passes = characters.is_none_or(|theirs| theirs.now().gone.is_none());
                    if passes && kills_pace.wait_until().is_none() {
                        kills_pace.count_one();
                        member.kills_heard(&news, &peer_has);
                    } else {
                        member.drop_kills_heard(&news, &peer_has);
                    }
                }
                Ok(PeerMsg::GateToken { token }) if gated => {
                    // Any more are left unchecked, until they are renewed.
                    if checking.len() < MAX_GATE_CHECKS {
                        checking.spawn(theirs.as_ref().expect("gated").check(token));
                    }
                }
                Ok(PeerMsg::Roles { entries }) if owner.is_some() => {
                    let owner = owner.expect("matched");
                    let entries = entries.iter().map(Vec::as_slice);
                    let theirs = RoleSnapshots::from_entries(member.map_id(), owner, entries);
                    let member = &member;
                    handling = Some(Box::pin(async move {
                        member.insert_snapshots(&theirs).await.is_ok()
                    }));
                }
                Ok(PeerMsg::GateForget { character_id }) if gated => {
                    let answer = characters.expect("gated").switched_off(character_id);
                    tell(News::Gate);
                    match answer.gone {
                        // It is disconnecting.
                        Some(Gone::SwitchedOff) => return End::Ended(Ended::Lost),
                        // It may have switched off for the ACL it is dropped
                        // for, and waits to hear so.
                        Some(Gone::Dropped(dropped)) => return End::Dropped(dropped.reason),
                        None => {}
                    }
                }
                // Includes an oversized online list, a gate frame in an
                // ungated map, and snapshots in a map without an owner key.
                Ok(
                    PeerMsg::GateDrop(_)
                    | PeerMsg::GateToken { .. }
                    | PeerMsg::GateForget { .. }
                    | PeerMsg::Roles { .. },
                )
                | Err(_) => return End::Ended(Ended::Lost),
            }
        }
    };
    let write = async {
        enum Next {
            Sync(Vec<u8>),
            Online,
            Gate(Outgoing),
            Roles,
            Kills,
            Goodbye,
            Close(Close),
            Done,
        }
        let mut switches = member.switches_changed();
        // The online list goes before the first sync message.
        let mut reports = ReportsToSend::new(&reports_held, member.presence_book().subscribe());
        if reports.send(&mut writer).await.is_err() {
            return End::HungUp;
        }
        // The snapshots go once more after the handshake, in case they
        // changed in between, then on every change.
        let mut roles_due = roles.is_some();
        let mut close_open = true;
        let mut phases = phase.subscribe();
        // Characters switched on or off since the handshake are sent first.
        let mut switched = gated;
        let mut kills = member.kills();
        let mut kills_to_send = KillsToSend::new(&peer_has);
        kills_to_send.take_in(&kills.borrow_and_update());
        loop {
            let renewal = ours.as_ref().and_then(OwnCharacters::next_renewal);
            let reports_due = reports.due();
            let next = tokio::select! {
                biased;
                () = until_closing(&mut closing) => Next::Goodbye,
                closed = &mut close, if close_open => match closed {
                    Ok(how) => Next::Close(how),
                    Err(_) => {
                        close_open = false;
                        continue;
                    }
                },
                reason = dropping(&mut phases) => Next::Close(Close::Drop(reason)),
                () = std::future::ready(()), if switched => {
                    switched = false;
                    let characters = member.switched_on();
                    let ours = ours.as_mut().expect("only gated sessions switch");
                    Next::Gate(ours.switched(&characters).await)
                }
                Ok(()) = switches.changed(), if gated => {
                    switched = true;
                    continue;
                }
                () = std::future::ready(()), if roles_due => {
                    roles_due = false;
                    Next::Roles
                }
                Ok(()) = changed(&mut roles), if roles.is_some() => {
                    roles_due = true;
                    continue;
                }
                () = sleep_until(renewal) => {
                    let ours = ours.as_mut().expect("only gated sessions renew");
                    Next::Gate(ours.renew().await)
                }
                Ok(()) = reports.changed() => continue,
                Ok(()) = kills.changed() => {
                    kills_to_send.take_in(&kills.borrow_and_update());
                    continue;
                }
                () = sleep_until(reports_due) => Next::Online,
                bytes = out.recv() => bytes.map_or(Next::Done, Next::Sync),
                // Last, so that catching up on kills never delays the map.
                () = sleep_until(kills_to_send.due()) => Next::Kills,
            };
            let written = match next {
                Next::Sync(bytes) => write_msg(&mut writer, &PeerMsg::Sync(bytes)).await,
                Next::Online => reports.send(&mut writer).await,
                Next::Gate(outgoing) => send_gate(&mut writer, outgoing).await,
                Next::Roles => {
                    let held = roles.as_mut().expect("only maps with an owner key");
                    send_roles(&mut writer, held).await
                }
                Next::Kills => kills_to_send.send(&mut writer).await,
                Next::Close(Close::Drop(reason)) => {
                    // Snapshots not sent yet go first: a new ACL that drops
                    // the peer must reach it, or it never learns why, nor
                    // stops dialing with characters off it (ADR 0018).
                    if let Some(held) = roles.as_mut()
                        && (roles_due || held.has_changed().unwrap_or(false))
                    {
                        let _ = send_roles(&mut writer, held).await;
                    }
                    let _ = write_msg(&mut writer, &PeerMsg::GateDrop(reason)).await;
                    let _ = writer.shutdown().await;
                    return End::Ended(Ended::Refused(RefusalReason::TheirCharactersRefused(
                        reason,
                    )));
                }
                Next::Close(Close::Disconnect) => {
                    phase.send_replace(Phase::Disconnecting);
                    // The peer hangs up once it knows that every character
                    // is off. Shutting down the stream would tell it too, but
                    // over Tor nothing more would arrive then.
                    if let Some(ours) = &mut ours {
                        let _ = send_gate(&mut writer, ours.switched(&[]).await).await;
                    }
                    let _ = reports.say_goodbye(&mut writer).await;
                    return End::Disconnected;
                }
                Next::Close(Close::Surplus) => {
                    let _ = write_msg(&mut writer, &PeerMsg::Surplus).await;
                    let _ = writer.shutdown().await;
                    return End::Ended(Ended::Surplus);
                }
                Next::Goodbye => {
                    let _ = reports.say_goodbye(&mut writer).await;
                    break;
                }
                Next::Done => break,
            };
            if written.is_err() {
                return End::HungUp;
            }
        }
        let _ = writer.shutdown().await;
        End::Ended(Ended::Lost)
    };
    let why = 'ended: {
        let mut read = std::pin::pin!(read);
        let mut write = std::pin::pin!(write);
        let ended = tokio::select! {
            end = &mut read => end,
            end = &mut write => end,
        };
        phase.send_replace(match ended {
            End::Ended(why) => break 'ended why,
            End::Dropped(reason) => {
                phase.send_replace(Phase::Dropping(reason));
                let _ = tokio::time::timeout(GATE_DROP_TIMEOUT, write).await;
                break 'ended Ended::Lost;
            }
            End::Disconnected => Phase::Disconnected,
            // What the peer sent before it hung up is still read: a peer that
            // drops this member sends the new ACL and its `GateDrop`, then
            // hangs up, and a write meanwhile mustn't lose them (ADR 0018).
            End::HungUp => Phase::HungUp,
        });
        tokio::select! {
            end = read => match end {
                End::Ended(why) => why,
                _ => Ended::Lost,
            },
            () = until_closing(&mut stopping) => Ended::Lost,
        }
    };
    Event::SessionEnded { peer, id, why }
}

/// How a session's reading or writing ended.
enum End {
    /// It is over.
    Ended(Ended),
    /// This member said goodbye, as it has disconnected.
    Disconnected,
    /// The peer, which this member drops, switched its last character off.
    Dropped(GateReason),
    /// A write failed: the peer hung up.
    HungUp,
}

/// How far a session has come in ending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Open,
    /// This member has disconnected, and is saying goodbye.
    Disconnecting,
    /// It has said goodbye, and hears the peer's last words.
    Disconnected,
    /// The peer has hung up: its last words are read without slowing it down.
    HungUp,
    /// All that is left is to tell the peer that it is dropped.
    Dropping(GateReason),
}

impl Phase {
    fn disconnected(self) -> bool {
        matches!(self, Phase::Disconnecting | Phase::Disconnected)
    }
}

/// Waits until all that is left is to tell the peer why it is dropped.
async fn dropping(phases: &mut watch::Receiver<Phase>) -> GateReason {
    loop {
        if let Phase::Dropping(reason) = *phases.borrow_and_update() {
            return reason;
        }
        if phases.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// How long a session that is over for this member goes on reading what the
/// peer sent, or is about to: its peer hung up, or this member disconnected.
const LAST_WORDS_TIMEOUT: Duration = Duration::from_secs(5);

/// How long a session waits for its `GateDrop` to be written, once the peer
/// has switched off: long enough unless the peer has stopped reading.
const GATE_DROP_TIMEOUT: Duration = Duration::from_millis(500);

/// Sends every snapshot `held` has now, and marks them seen.
async fn send_roles<W>(
    writer: &mut W,
    held: &mut watch::Receiver<RoleSnapshots>,
) -> Result<(), FrameError>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    let entries = held.borrow_and_update().to_entries();
    write_msg(writer, &PeerMsg::Roles { entries }).await
}

/// Sends this member's gate characters' forgets and tokens.
async fn send_gate<W>(writer: &mut W, outgoing: Outgoing) -> Result<(), FrameError>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    for character_id in outgoing.forget {
        write_msg(writer, &PeerMsg::GateForget { character_id }).await?;
    }
    for token in outgoing.tokens {
        write_msg(writer, &PeerMsg::GateToken { token }).await?;
    }
    Ok(())
}

impl From<Refusal> for RefusalReason {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::NoDocument => RefusalReason::NoDocument,
            Refusal::EpochMismatch { ours, theirs } => {
                RefusalReason::EpochMismatch { ours, theirs }
            }
            Refusal::GateRefusedUs(reason) => RefusalReason::OurCharactersRefused(reason),
            Refusal::GateRefusedPeer(reason) => RefusalReason::TheirCharactersRefused(reason),
            Refusal::NoGateToken => RefusalReason::NoGateToken,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn a_sleep_is_noticed_whether_or_not_instants_count_it() {
        let two_hours = Duration::from_secs(2 * 60 * 60);
        let at = |d: Duration| Timestamp(i64::try_from(d.as_millis()).unwrap());
        let mut sleeps = Sleeps::new(at(Duration::ZERO));
        tokio::time::advance(WAKE_CHECK).await;
        assert_eq!(sleeps.check(at(WAKE_CHECK)), None);
        // As on Linux and macOS.
        let woke = WAKE_CHECK + two_hours;
        assert_eq!(sleeps.check(at(woke)), Some(two_hours));
        // As on Windows.
        tokio::time::advance(two_hours).await;
        assert_eq!(sleeps.check(at(woke + two_hours)), Some(Duration::ZERO));
        tokio::time::advance(WAKE_CHECK).await;
        assert_eq!(sleeps.check(at(woke + two_hours + WAKE_CHECK)), None);
    }
}
