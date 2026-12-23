//! One map's network side: its onion service, dialing its known peers and
//! one sync session per peer (ADR 0007).
//!
//! A single task per map owns all of it: it listens, runs handshakes, keeps
//! track of each peer and starts a session task per accepted connection.
//! Sessions only move bytes. Every sync message goes to the map's actor,
//! which owns the document and each peer's sync state, the same way edits do.
//! Presence never goes near the actor: sessions send the member's own
//! snapshot, and the network task keeps the peers' snapshots.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use polarized_core::{MapId, RoleSnapshots};
use polarized_net::{
    Accepted, BoxedStream, FrameError, FrameReader, GateReason, Gatekeeper, HANDSHAKE_TIMEOUT,
    HandshakeError, MAX_GATE_CHARACTERS, MapSecret, Membership, OnionAddr, PeerMsg,
    PresenceSnapshot, Refusal, Transport, write_msg,
};
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::affiliation::{Checked, Verdict};
use crate::dropped::{self, Contact};
use crate::gate::{
    Change, LastCheck, MapGate, Outgoing, OwnCharacters, Passing, PeerGate, Rechecked,
    TheirCharacters, TokenChecked, recheck_peer,
};
use crate::member::{Member, SessionOutcome, SessionStart, Status};
use crate::presence::{
    Admission, PRESENCE_HEARTBEAT, PRESENCE_INTERVAL, PresenceBook, send_snapshot,
};
use crate::switching::OffReason;
use crate::{PeerState, RefusalReason, now};

/// How long a disconnected known peer waits before it is dialed again, and
/// how long a failed listen waits before it is tried again.
pub const REDIAL_INTERVAL: Duration = Duration::from_secs(60);

/// How often a member of a map with an owner key that has no character
/// switched on for it dials its known peers, only to fetch their signed
/// snapshots (ADR 0018): so it learns of an ACL that lets one of its
/// characters back in. With [`RecheckTiming::Every`](crate::RecheckTiming),
/// that interval instead.
pub const ROLES_FETCH_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// How long stopping a map (quit, leave) waits for its sessions to send
/// peers an empty presence snapshot before closing them anyway.
pub(crate) const GOODBYE_TIMEOUT: Duration = Duration::from_secs(1);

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
    /// Turns `true` when the map stops: each session sends an empty
    /// presence snapshot and closes, then the task returns.
    pub closing: watch::Receiver<bool>,
}

/// A snapshot a session took from its peer.
struct Heard {
    peer: OnionAddr,
    id: u64,
    snapshot: PresenceSnapshot,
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
        /// Why it ended, if a `GateDrop` ended it, sent or received.
        refusal: Option<RefusalReason>,
    },
    /// A dial only to fetch signed snapshots ended, either way.
    Fetched,
    /// A peer refused after its handshake has been told, or couldn't be.
    TurnedAway,
    /// A re-check of a gated map's characters ended: `own` were this
    /// member's switched-on characters among them. `None` if it failed.
    Rechecked {
        own: Vec<u64>,
        result: Option<Rechecked>,
    },
}

/// A live session's gate side, as the network task keeps it.
#[derive(Debug)]
struct LiveGate {
    passing: Passing,
    /// Closes the session.
    close: Option<oneshot::Sender<Close>>,
}

/// Why the network task closes a gated map's session.
#[derive(Debug, Clone, Copy)]
enum Close {
    /// None of the peer's characters pass: `GateDrop(reason)`.
    Drop(GateReason),
    /// This member has no character switched on any more (ADR 0014):
    /// it says goodbye and keeps its copy.
    Disconnect,
}

#[derive(Debug, Default)]
struct Peer {
    /// Whether it is a known peer, dialed whenever disconnected.
    known: bool,
    /// The session running with it, if any.
    live: Option<u64>,
    dialing: bool,
    next_dial: Option<Instant>,
    /// In a gated map, the live session's gate side.
    gate: Option<LiveGate>,
    /// In a gated map, why a re-check or a new ACL dropped the peer, and
    /// its characters then, until its session has ended.
    dropped: Option<(GateReason, LastCheck)>,
}

impl Network {
    /// Runs until `closing` (once every session has said goodbye), until
    /// aborted, or until the member's actor stops.
    pub async fn run(self) {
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
        self.member.bind_own_addr(&me).await;
        self.member.set_own_addr(me.clone());

        let mut peers: BTreeMap<OnionAddr, Peer> = BTreeMap::new();
        let start = Instant::now();
        for addr in self.member.known_peers() {
            if addr != me {
                // A dropped peer still waits after a restart.
                let next_dial = self.retry_instant(&addr).map_or(start, |at| at.max(start));
                peers.insert(
                    addr,
                    Peer {
                        known: true,
                        next_dial: Some(next_dial),
                        ..Peer::default()
                    },
                );
            }
        }

        let mut tasks: JoinSet<Event> = JoinSet::new();
        let mut next_session = 0u64;
        let mut listening = true;
        let mut relisten_at = None;
        let (heard_tx, mut heard_rx) = mpsc::unbounded_channel::<Heard>();
        let mut book = PresenceBook::default();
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
        // A gated map's member with no character switched on for it is
        // disconnected from it (ADR 0014) until one is switched on: from the
        // start, or once it switches off its last one.
        let mut disconnected = self.gate.is_some() && self.member.switched_on().is_empty();
        // While disconnected, a map with an owner key still fetches its
        // known peers' snapshots now and then (ADR 0018): first at once.
        let fetches = keys.is_some();
        let mut next_fetch = (fetches && disconnected).then_some(start);
        loop {
            let next_dial = peers.values().filter_map(|p| p.next_dial).min();
            tokio::select! {
                () = until_closing(&mut closing) => {
                    drop(listener);
                    say_goodbye(&mut peers, &mut tasks).await;
                    return;
                }
                Some(heard) = heard_rx.recv() => {
                    if take_heard(&peers, &mut book, heard) {
                        self.member.publish_presence(book.view());
                    }
                }
                () = sleep_until(book.next_deadline()) => {
                    book.expire();
                    self.member.publish_presence(book.view());
                }
                () = sleep_until(next_recheck) => {
                    next_recheck = None;
                    self.recheck(&peers, &mut tasks);
                }
                Ok(()) = switches.changed(), if self.gate.is_some() => {
                    let was = disconnected;
                    disconnected = self.member.switched_on().is_empty();
                    let now = Instant::now();
                    next_fetch = match (fetches && disconnected, was) {
                        (false, _) => None,
                        (true, true) => next_fetch,
                        (true, false) => Some(now + self.fetch_interval()),
                    };
                    for peer in peers.values_mut() {
                        if disconnected {
                            if let Some(close) = peer.gate.as_mut().and_then(|g| g.close.take()) {
                                let _ = close.send(Close::Disconnect);
                            }
                        } else if peer.known && peer.live.is_none() && !peer.dialing {
                            // Back with a character: dial at once.
                            peer.next_dial = Some(now);
                        }
                    }
                }
                Ok(()) = changed(&mut roles) => {
                    self.acl_changed(&mut peers, &mut book);
                }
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
                    for (addr, peer) in &peers {
                        if peer.known && peer.live.is_none() && !peer.dialing {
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
                () = sleep_until(next_dial) => {
                    let now = Instant::now();
                    for (addr, peer) in &mut peers {
                        if peer.next_dial.is_some_and(|t| t <= now) {
                            peer.next_dial = None;
                            // Dialed again once a character is switched on.
                            if peer.live.is_some() || peer.dialing || disconnected {
                                continue;
                            }
                            peer.dialing = true;
                            if self.member.peer_state(addr).is_none() {
                                self.member.set_peer_state(addr, PeerState::Connecting);
                            }
                            tasks.spawn(dial(
                                self.transport.clone(),
                                self.map_id,
                                membership.clone(),
                                addr.clone(),
                                self.member.epoch(),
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
                                peers.entry(addr.clone()).or_default().dialing = false;
                            }
                            let stopped = self.handshaken(
                                &me, dialed, result, gate, &mut peers, &mut tasks,
                                &mut next_session, &heard_tx, &mut next_recheck,
                            ).await;
                            if stopped {
                                return;
                            }
                        }
                        Event::Fetched | Event::TurnedAway => {}
                        Event::Rechecked { own, result } => {
                            let next_in = match result {
                                Some(rechecked) => {
                                    self.rechecked(&rechecked, &mut peers, &mut book, &mut in_grace);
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
                        Event::SessionEnded { peer, id, refusal } => {
                            // What the session took before it ended (such
                            // as a goodbye) counts, before the disconnect.
                            while let Ok(heard) = heard_rx.try_recv() {
                                take_heard(&peers, &mut book, heard);
                            }
                            self.member.close_session(peer.clone(), id).await;
                            let entry = peers.entry(peer.clone()).or_default();
                            if entry.live == Some(id) {
                                entry.live = None;
                                entry.gate = None;
                                book.disconnected(&peer);
                                self.member.publish_presence(book.view());
                                // A peer already dropped stays dropped, also
                                // if it hung up before its `GateDrop` went out.
                                let (dropped, check) = entry.dropped.take().unzip();
                                let refusal = dropped
                                    .map(RefusalReason::TheirCharactersRefused)
                                    .or(refusal);
                                let state = match refusal {
                                    Some(reason) => PeerState::Refused(reason),
                                    None => PeerState::Unreachable { since: now() },
                                };
                                self.failed(&mut peers, &peer, state, false, check.as_ref()).await;
                            }
                        }
                    }
                }
            }
        }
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
        for peer in peers.values() {
            if let Some(live) = &peer.gate {
                ids.extend(lock(&live.passing).iter());
            }
        }
        tasks.spawn(async move {
            let result = gate.recheck(ids.into_iter().collect()).await;
            Event::Rechecked { own, result }
        });
    }

    /// Acts on a re-check (ADR 0014): drops each peer's
    /// characters that fail, and closes the session with `GateDrop` when
    /// none pass; reports ESI being unreachable within the grace period.
    fn rechecked(
        &self,
        rechecked: &Rechecked,
        peers: &mut BTreeMap<OnionAddr, Peer>,
        book: &mut PresenceBook,
        in_grace: &mut bool,
    ) {
        let checked = &rechecked.checked;
        let mut presence_changed = false;
        for (addr, peer) in peers.iter_mut() {
            let Some(live) = &mut peer.gate else {
                continue;
            };
            let (outcome, before) = {
                let mut passing = lock(&live.passing);
                let before: BTreeMap<u64, _> = passing
                    .iter()
                    .filter_map(|id| Some((*id, *checked.get(id)?)))
                    .collect();
                let outcome = recheck_peer(&passing, checked);
                *passing = outcome.clone().unwrap_or_default();
                (outcome, before)
            };
            if let Err(reason) = outcome {
                peer.dropped = Some((reason, LastCheck::of(&before)));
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
            self.member
                .update_gate_characters(addr, |characters| characters.extend(before));
            let passing = lock(&live.passing);
            presence_changed |= book.keep_only(addr, |id| passing.contains(&id));
        }
        if presence_changed {
            self.member.publish_presence(book.view());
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

    /// Acts on a change of the signed snapshots at once, with no ESI
    /// (ADR 0018): drops each live peer's characters the ACL in force no
    /// longer admits, and closes the session with `GateDrop(NotAdmitted)`
    /// when none are left. (This member's own are switched off by
    /// [`keep_admitted`](crate::switching::keep_admitted).)
    fn acl_changed(&self, peers: &mut BTreeMap<OnionAddr, Peer>, book: &mut PresenceBook) {
        let Some(gate) = &self.gate else {
            return;
        };
        let reason = GateReason::NotAdmitted;
        let mut presence_changed = false;
        for (addr, peer) in peers.iter_mut() {
            let Some(live) = &mut peer.gate else {
                continue;
            };
            let (removed, none_left) = {
                let mut passing = lock(&live.passing);
                let removed: Vec<u64> = passing
                    .iter()
                    .copied()
                    .filter(|&id| !gate.admits(id))
                    .collect();
                passing.retain(|id| !removed.contains(id));
                (removed, passing.is_empty())
            };
            if removed.is_empty() {
                continue;
            }
            let checks: BTreeMap<u64, _> = removed
                .iter()
                .map(|&id| (id, crate::gate::not_admitted()))
                .collect();
            if none_left {
                peer.dropped = Some((reason, LastCheck::of(&checks)));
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
            self.member
                .update_gate_characters(addr, |characters| characters.extend(checks));
            let passing = lock(&live.passing);
            presence_changed |= book.keep_only(addr, |id| passing.contains(&id));
        }
        if presence_changed {
            self.member.publish_presence(book.view());
        }
    }

    /// A peer failed a handshake, or its session ended: records how it
    /// stands, and when it is dialed again if it is known. `dialed` is
    /// whether this member dialed it; `check` the peer's characters this
    /// member checked, if it did.
    async fn failed(
        &self,
        peers: &mut BTreeMap<OnionAddr, Peer>,
        addr: &OnionAddr,
        state: PeerState,
        dialed: bool,
        check: Option<&LastCheck>,
    ) {
        let peer = peers.entry(addr.clone()).or_default();
        if peer.live.is_some() {
            return;
        }
        if peer.known {
            let contact = match state {
                PeerState::Refused(RefusalReason::TheirCharactersRefused(
                    GateReason::NotAllowed,
                )) => {
                    let check = check.cloned().unwrap_or_default();
                    Contact::NotAllowed {
                        characters: check.characters,
                        fresh_until: check.fresh_until,
                    }
                }
                PeerState::Refused(RefusalReason::TheirCharactersRefused(
                    GateReason::NotAdmitted,
                )) => Contact::NotAdmitted,
                PeerState::Refused(RefusalReason::OurCharactersRefused(GateReason::NotAllowed)) => {
                    Contact::DroppedUs
                }
                _ => Contact::Other,
            };
            if self.contact(addr, contact, dialed).await {
                // Forgotten: it is only checked again if it dials in.
                peer.known = false;
                peer.next_dial = None;
                return;
            }
            peer.next_dial = Some(self.redial_at(addr));
        }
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

    /// When a known peer that just failed or disconnected is dialed again.
    fn redial_at(&self, addr: &OnionAddr) -> Instant {
        let soonest = Instant::now() + REDIAL_INTERVAL;
        self.retry_instant(addr)
            .map_or(soonest, |at| at.max(soonest))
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
    fn checked_gate_characters(&self, peer: &OnionAddr, check: Option<&LastCheck>) {
        let Some(check) = check.filter(|c| !c.checked.is_empty()) else {
            return;
        };
        self.member
            .update_gate_characters(peer, |characters| characters.clone_from(&check.checked));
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
        me: &OnionAddr,
        dialed: Option<OnionAddr>,
        result: Result<Accepted<BoxedStream>, HandshakeError>,
        mut gate: Option<Box<PeerGate>>,
        peers: &mut BTreeMap<OnionAddr, Peer>,
        tasks: &mut JoinSet<Event>,
        next_session: &mut u64,
        heard: &mpsc::UnboundedSender<Heard>,
        next_recheck: &mut Option<Instant>,
    ) -> bool {
        let was_dialed = dialed.is_some();
        let check = gate.as_ref().map(|g| g.last_check().clone());
        let accepted = match result {
            Ok(accepted) => accepted,
            Err(HandshakeError::Refused { peer, refusal }) => {
                self.checked_gate_characters(&peer, check.as_ref());
                let state = PeerState::Refused(refusal.into());
                self.failed(peers, &peer, state, was_dialed, check.as_ref())
                    .await;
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
                    self.failed(peers, &addr, state, true, None).await;
                }
                return false;
            }
        };

        let peer = accepted.peer;
        if peer == *me {
            return false;
        }
        // `acl_changed` only reaches live sessions, so the ACL is tested
        // again here. A change from now on is acted on after this returns,
        // when the session is live.
        let retested = gate.as_mut().map_or(Ok(()), |gate| gate.retest_acl());
        let check = gate.as_ref().map(|g| g.last_check().clone());
        if let Err(reason) = retested {
            self.checked_gate_characters(&peer, check.as_ref());
            let state = PeerState::Refused(RefusalReason::TheirCharactersRefused(reason));
            self.failed(peers, &peer, state, was_dialed, check.as_ref())
                .await;
            tasks.spawn(turn_away(accepted.stream, self.member.clone(), reason));
            return false;
        }
        let dialer = if dialed.is_some() {
            me.clone()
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
                me: me.clone(),
                dialer,
                epoch: accepted.epoch,
                id,
                out: out_tx,
            })
            .await;
        match opened {
            SessionOutcome::Opened => {
                self.checked_gate_characters(&peer, check.as_ref());
                let (gate_close, closed) = oneshot::channel();
                let entry = peers.entry(peer.clone()).or_default();
                entry.live = Some(id);
                entry.next_dial = None;
                entry.known = true;
                // Why a session this one replaces was dropped says nothing
                // about this one.
                entry.dropped = None;
                entry.gate = gate.as_ref().map(|gate| {
                    // Re-checked once the handshake's checks go stale.
                    let due = Instant::now() + gate.due_in();
                    *next_recheck = Some(next_recheck.map_or(due, |t| t.min(due)));
                    LiveGate {
                        passing: gate.passing(),
                        close: Some(gate_close),
                    }
                });
                self.contact(&peer, Contact::Passed, was_dialed).await;
                self.member.set_peer_state(&peer, PeerState::Connected);
                self.member.connected_to(&peer).await;
                tasks.spawn(session(
                    accepted.stream,
                    out_rx,
                    self.member.clone(),
                    peer,
                    id,
                    heard.clone(),
                    self.closing.clone(),
                    gate,
                    closed,
                ));
            }
            SessionOutcome::Duplicate => {}
            SessionOutcome::Refused(refusal) => {
                let state = PeerState::Refused(refusal.into());
                self.failed(peers, &peer, state, was_dialed, None).await;
            }
            SessionOutcome::Failed => {
                let state = PeerState::Unreachable { since: now() };
                self.failed(peers, &peer, state, was_dialed, None).await;
            }
            SessionOutcome::Stopped => return true,
        }
        false
    }
}

/// Records a snapshot a session took, if that session is still the peer's
/// live one. `true` if it was recorded.
fn take_heard(peers: &BTreeMap<OnionAddr, Peer>, book: &mut PresenceBook, heard: Heard) -> bool {
    let Some(peer) = peers.get(&heard.peer).filter(|p| p.live == Some(heard.id)) else {
        return false;
    };
    let mut snapshot = heard.snapshot;
    if let Some(gate) = &peer.gate {
        // Only the peer's characters that pass (ADR 0014).
        let passing = lock(&gate.passing);
        snapshot
            .characters
            .retain(|c| passing.contains(&c.character_id));
    }
    book.heard(heard.peer, snapshot);
    true
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Waits for `watch` to change; never, without one.
async fn changed<T>(watch: &mut Option<watch::Receiver<T>>) -> Result<(), watch::error::RecvError> {
    match watch {
        Some(watch) => watch.changed().await,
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

/// The map is stopping: waits until every session has sent its peer an
/// empty presence snapshot and closed.
async fn say_goodbye(peers: &mut BTreeMap<OnionAddr, Peer>, tasks: &mut JoinSet<Event>) {
    while peers.values().any(|p| p.live.is_some()) {
        match tasks.join_next().await {
            Some(Ok(Event::SessionEnded { peer, id, .. })) => {
                if let Some(p) = peers.get_mut(&peer).filter(|p| p.live == Some(id)) {
                    p.live = None;
                }
            }
            Some(_) => {}
            None => return,
        }
    }
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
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
/// Also sends the member's own presence: first thing, then on each change
/// (at most once per [`PRESENCE_INTERVAL`]) and every
/// [`PRESENCE_HEARTBEAT`], and an empty snapshot when the map stops. Takes
/// the peer's snapshots in order and at the allowed rate, and drops the
/// rest.
///
/// In a gated map, `gate` is the peer's gate side from the handshake, held
/// for the whole session so its token check keeps owners pinned (ADR 0014):
/// - the peer's `GateToken`s renew its characters' tokens, or add a
///   character once it is looked up; its `GateForget`s remove one; a
///   character whose token lapses is dropped, and when that leaves none,
///   the session closes with `GateDrop(BadToken)`. The network task takes
///   presence only for the characters that pass.
/// - this member's tokens are renewed before they expire, and its
///   characters switched on and off are sent as they change.
///
/// In a map with an owner key (ADR 0018), it sends the member's signed
/// snapshots once at the start and again whenever they change, and hands
/// the peer's to the member to keep. A peer sending snapshots in any other
/// map is closed on.
///
/// `close` closes the session: with `GateDrop` (ADR 0014), or with a
/// goodbye when this member has disconnected. A `GateDrop` from the peer
/// closes it too.
#[allow(clippy::too_many_arguments)]
async fn session(
    stream: BoxedStream,
    mut out: mpsc::UnboundedReceiver<Vec<u8>>,
    member: Member,
    peer: OnionAddr,
    id: u64,
    heard: mpsc::UnboundedSender<Heard>,
    mut closing: watch::Receiver<bool>,
    gate: Option<Box<PeerGate>>,
    mut close: oneshot::Receiver<Close>,
) -> Event {
    let gated = gate.is_some();
    // In a map with an owner key, the signed snapshots (ADR 0018).
    let mut roles = member.roles_changed();
    let owner = member.owner_key();
    let (mut theirs, mut ours) = gate.map(|g| g.into_session()).unzip();
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = FrameReader::new(reader);
    let read = async {
        let mut admission = Admission::default();
        // The peer's last snapshot, sent again to the network task when
        // which of its characters pass changes (it keeps only those).
        let mut last: Option<PresenceSnapshot> = None;
        let take = |snapshot: PresenceSnapshot| {
            let _ = heard.send(Heard {
                peer: peer.clone(),
                id,
                snapshot,
            });
        };
        // The peer's tokens being checked: lookups run here, off the loop,
        // so sync, presence and lapses carry on meanwhile.
        let mut checking: JoinSet<Option<TokenChecked>> = JoinSet::new();
        loop {
            let lapse = theirs.as_ref().and_then(TheirCharacters::next_lapse);
            let retry = theirs.as_ref().and_then(TheirCharacters::next_retry);
            let msg = tokio::select! {
                msg = reader.read() => msg,
                () = sleep_until(retry) => {
                    let theirs = theirs.as_mut().expect("only gated sessions retry");
                    for token in theirs.due_retries() {
                        if checking.len() < MAX_GATE_CHARACTERS {
                            checking.spawn(theirs.check_token(token));
                        }
                    }
                    continue;
                }
                Some(done) = checking.join_next(), if !checking.is_empty() => {
                    let theirs = theirs.as_mut().expect("only gated sessions check tokens");
                    let Ok(Some(token)) = done else {
                        continue;
                    };
                    let (change, looked_up) = theirs.apply(token);
                    if let Some((id, checked)) = looked_up {
                        member.update_gate_characters(&peer, |characters| {
                            characters.insert(id, checked);
                        });
                    }
                    if change == Change::Passing
                        && let Some(last) = &last
                    {
                        take(last.clone());
                    }
                    continue;
                }
                () = sleep_until(lapse) => {
                    let theirs = theirs.as_mut().expect("only gated sessions lapse");
                    let (change, lapsed) = theirs.lapse();
                    member.update_gate_characters(&peer, |characters| {
                        characters.retain(|id, _| !lapsed.contains(id));
                    });
                    match change {
                        Change::NonePass => {
                            let reason = GateReason::BadToken;
                            member.report(Status::PeerDropped {
                                peer: peer.clone(),
                                reason,
                            });
                            return Some(RefusalReason::TheirCharactersRefused(reason));
                        }
                        Change::Passing => {
                            if let Some(last) = &last {
                                take(last.clone());
                            }
                        }
                        Change::None => {}
                    }
                    continue;
                }
            };
            let change = match msg {
                Ok(PeerMsg::Sync(bytes)) => {
                    if !member.receive(peer.clone(), id, bytes).await {
                        return None;
                    }
                    Change::None
                }
                Ok(PeerMsg::GateDrop(reason)) if gated => {
                    return Some(RefusalReason::OurCharactersRefused(reason));
                }
                Ok(PeerMsg::Presence(snapshot)) => {
                    if admission.admit(&snapshot) {
                        if gated {
                            last = Some(snapshot.clone());
                        }
                        take(snapshot);
                    }
                    Change::None
                }
                Ok(PeerMsg::GateToken { token }) if gated => {
                    let theirs = theirs.as_ref().expect("gated");
                    // A peer has at most one token per character in flight;
                    // any more are left unchecked.
                    if checking.len() < MAX_GATE_CHARACTERS {
                        checking.spawn(theirs.check_token(token));
                    }
                    Change::None
                }
                Ok(PeerMsg::Roles { entries }) if owner.is_some() => {
                    let owner = owner.expect("matched");
                    let entries = entries.iter().map(Vec::as_slice);
                    let theirs = RoleSnapshots::from_entries(member.map_id(), owner, entries);
                    if member.insert_snapshots(&theirs).await.is_err() {
                        // The actor stopped.
                        return None;
                    }
                    Change::None
                }
                Ok(PeerMsg::GateForget { character_id }) if gated => {
                    let theirs = theirs.as_mut().expect("gated");
                    member.update_gate_characters(&peer, |characters| {
                        characters.remove(&character_id);
                    });
                    theirs.forget(character_id)
                }
                // Includes an oversized presence frame, a gate frame in an
                // ungated map, and snapshots in a map without an owner key.
                Ok(
                    PeerMsg::GateDrop(_)
                    | PeerMsg::GateToken { .. }
                    | PeerMsg::GateForget { .. }
                    | PeerMsg::Roles { .. },
                )
                | Err(_) => return None,
            };
            match change {
                // It switched its last character off: it is disconnecting.
                Change::NonePass => return None,
                Change::Passing => {
                    if let Some(last) = &last {
                        take(last.clone());
                    }
                }
                Change::None => {}
            }
        }
    };
    let write = async {
        enum Next {
            Sync(Vec<u8>),
            Presence,
            Gate(Outgoing),
            Roles,
            Goodbye,
            Close(Close),
            Done,
        }
        let mut own = member.own_presence();
        let mut switches = member.switches_changed();
        let mut seq = 1;
        // Presence goes before the first sync message.
        let first = own.borrow_and_update().clone();
        if send_snapshot(&mut writer, seq, first).await.is_err() {
            return WriteEnd::HungUp;
        }
        // The snapshots go once more after the handshake, in case they
        // changed in between, then on every change.
        let mut roles_due = roles.is_some();
        let mut sent_at = Instant::now();
        let mut own_changed = false;
        let mut close_open = gated;
        // Characters switched on or off since the handshake are sent first.
        let mut switched = gated;
        loop {
            let due = sent_at
                + if own_changed {
                    PRESENCE_INTERVAL
                } else {
                    PRESENCE_HEARTBEAT
                };
            let renewal = ours.as_ref().and_then(OwnCharacters::next_renewal);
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
                Ok(()) = own.changed(), if !own_changed => {
                    own_changed = true;
                    continue;
                }
                () = tokio::time::sleep_until(due) => Next::Presence,
                bytes = out.recv() => bytes.map_or(Next::Done, Next::Sync),
            };
            let written = match next {
                Next::Sync(bytes) => write_msg(&mut writer, &PeerMsg::Sync(bytes)).await,
                Next::Presence => {
                    seq += 1;
                    own_changed = false;
                    sent_at = Instant::now();
                    let characters = own.borrow_and_update().clone();
                    send_snapshot(&mut writer, seq, characters).await
                }
                Next::Gate(outgoing) => send_gate(&mut writer, outgoing).await,
                Next::Roles => {
                    let held = roles.as_mut().expect("only maps with an owner key");
                    send_roles(&mut writer, held).await
                }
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
                    return WriteEnd::Ended(Some(RefusalReason::TheirCharactersRefused(reason)));
                }
                Next::Close(Close::Disconnect) | Next::Goodbye => {
                    let _ = send_snapshot(&mut writer, seq + 1, Vec::new()).await;
                    break;
                }
                Next::Done => break,
            };
            if written.is_err() {
                return WriteEnd::HungUp;
            }
        }
        let _ = writer.shutdown().await;
        WriteEnd::Ended(None)
    };
    let (refusal, from_read) = {
        let mut read = std::pin::pin!(read);
        match tokio::select! {
            refusal = &mut read => Ok(refusal),
            end = write => Err(end),
        } {
            Ok(refusal) => (refusal, true),
            Err(WriteEnd::Ended(refusal)) => (refusal, false),
            // What the peer sent before it hung up is still read: a peer that
            // drops this member sends the new ACL and its `GateDrop`, then
            // hangs up, and a write meanwhile mustn't lose them (ADR 0018).
            Err(WriteEnd::HungUp) => {
                let refusal = tokio::time::timeout(LAST_WORDS_TIMEOUT, &mut read).await;
                (refusal.ok().flatten(), true)
            }
        }
    };
    if from_read && let Some(RefusalReason::TheirCharactersRefused(reason)) = refusal {
        // The peer's last token lapsed.
        let _ = write_msg(&mut writer, &PeerMsg::GateDrop(reason)).await;
        let _ = writer.shutdown().await;
    }
    Event::SessionEnded { peer, id, refusal }
}

/// How a session's writing ended.
enum WriteEnd {
    /// This member ended it, refusing the peer if `Some`.
    Ended(Option<RefusalReason>),
    /// A write failed: the peer hung up.
    HungUp,
}

/// How long a session whose peer hung up goes on reading what the peer
/// sent before it did.
const LAST_WORDS_TIMEOUT: Duration = Duration::from_secs(5);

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
