//! One map's network side: its onion service, dialing its known peers and
//! one sync session per peer (ADR 0007).
//!
//! A single task per map owns all of it: it listens, runs handshakes, keeps
//! track of each peer and starts a session task per accepted connection.
//! Sessions only move bytes. Every sync message goes to the map's actor,
//! which owns the document and each peer's sync state, the same way edits do.
//! Presence never goes near the actor: sessions send the member's own
//! snapshot, and the network task keeps the peers' snapshots. Nor do kills:
//! sessions pass them on straight from and to the member's
//! ([`kill_sharing`](crate::kill_sharing)).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use polarized_core::{MapId, RoleSnapshots};
use polarized_net::{
    Accepted, BoxFuture, BoxedStream, FrameError, FrameReader, GateReason, Gatekeeper,
    HANDSHAKE_TIMEOUT, HandshakeError, MapSecret, Membership, OnionAddr, PeerMsg, PresenceSnapshot,
    Refusal, Transport, write_msg,
};
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::affiliation::{Checked, Verdict};
use crate::dropped::{self, Contact};
use crate::gate::{MAX_GATE_CHECKS, MapGate, Outgoing, OwnCharacters, PeerGate, Rechecked};
use crate::idle::IdleReader;
use crate::kill_sharing::{KillsToSend, PeerHas};
use crate::member::{Member, SessionOutcome, SessionStart, Status};
use crate::pace::{Pace, sleep_until};
use crate::peer_characters::{Answer, CheckStarted, Dropped, Gone, PeerCharacters, TokenChecked};
use crate::presence::{
    Admission, PRESENCE_HEARTBEAT, PRESENCE_INTERVAL, PresenceBook, send_snapshot,
};
use crate::switching::OffReason;
use crate::{PeerState, RefusalReason, kill_sharing, now};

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

/// What a session tells the network task.
struct FromSession {
    peer: OnionAddr,
    id: u64,
    news: News,
}

enum News {
    /// A snapshot it took from its peer.
    Heard(PresenceSnapshot),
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
        /// Why it ended, if a `GateDrop` ended it, sent or received.
        refusal: Option<RefusalReason>,
    },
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

/// A live session's gate side, as the network task keeps it.
#[derive(Debug)]
struct LiveGate {
    theirs: PeerCharacters,
    /// Closes the session.
    close: Option<oneshot::Sender<Close>>,
    /// Whether the peer was dropped, and that was carried out.
    drop_carried_out: bool,
    /// Whether the session was closed because this member disconnected.
    disconnected: bool,
}

/// Why the network task closes a gated map's session.
#[derive(Debug, Clone, Copy)]
enum Close {
    /// None of the peer's characters pass: `GateDrop(reason)`.
    Drop(GateReason),
    /// This member has no character switched on any more (ADR 0014):
    /// it says goodbye, keeps its copy, and only still hears whether the
    /// peer refuses it.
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
        // First, as invites wait for it: saving the binding can take seconds on a
        // slow disk (#653).
        self.member.set_own_addr(me.clone());
        self.member.bind_own_addr(&me).await;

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
        let (news_tx, mut news_rx) = mpsc::unbounded_channel::<FromSession>();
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
        let mut disconnected = self.member.is_disconnected();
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
                Some(news) = news_rx.recv() => self.take_news(&mut peers, &mut book, news),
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
                    disconnected = self.member.is_disconnected();
                    let now = Instant::now();
                    next_fetch = match (fetches && disconnected, was) {
                        (false, _) => None,
                        (true, true) => next_fetch,
                        (true, false) => Some(now + self.fetch_interval()),
                    };
                    for peer in peers.values_mut() {
                        if disconnected {
                            if let Some(gate) = &mut peer.gate
                                && let Some(close) = gate.close.take()
                            {
                                gate.disconnected = true;
                                let _ = close.send(Close::Disconnect);
                            }
                        } else if peer.known && peer.live.is_none() && !peer.dialing {
                            // Back with a character: dial at once.
                            peer.next_dial = Some(now);
                        }
                    }
                }
                Ok(()) = changed(&mut roles) => {
                    // At once, with no ESI (ADR 0018). (This member's own
                    // characters are switched off by `keep_admitted`.)
                    for (addr, peer) in &mut peers {
                        self.carry_out(addr, peer, &mut book);
                    }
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
                                &mut next_session, &news_tx, &mut next_recheck,
                            ).await;
                            if stopped {
                                return;
                            }
                        }
                        Event::Fetched | Event::TurnedAway => {}
                        Event::Rechecked { own, started, result } => {
                            let next_in = match result {
                                Some(rechecked) => {
                                    self.rechecked(
                                        &rechecked, &started, &mut peers, &mut book, &mut in_grace,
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
                        Event::SessionEnded { peer, id, refusal } => {
                            // What the session took before it ended (such
                            // as a goodbye) counts, before the disconnect.
                            while let Ok(news) = news_rx.try_recv() {
                                self.take_news(&mut peers, &mut book, news);
                            }
                            self.member.close_session(peer.clone(), id).await;
                            let entry = peers.entry(peer.clone()).or_default();
                            if entry.live == Some(id) {
                                // A peer already dropped stays dropped, also
                                // if it hung up before its `GateDrop` went out.
                                let answer = self.carry_out(&peer, entry, &mut book);
                                let dropped = answer.as_ref().and_then(Answer::dropped);
                                let was_disconnected =
                                    entry.gate.take().is_some_and(|gate| gate.disconnected);
                                entry.live = None;
                                book.disconnected(&peer);
                                self.member.publish_presence(book.view());
                                let refusal = dropped
                                    .map(|d| RefusalReason::TheirCharactersRefused(d.reason))
                                    .or(refusal);
                                let state = match refusal {
                                    Some(reason) => PeerState::Refused(reason),
                                    None => PeerState::Unreachable { since: now() },
                                };
                                self.failed(&mut peers, &peer, state, false, dropped).await;
                                // Back with a character while the session was
                                // still ending: dial at once.
                                if was_disconnected
                                    && !disconnected
                                    && let Some(entry) = peers.get_mut(&peer).filter(|p| p.known)
                                {
                                    entry.next_dial = Some(Instant::now());
                                }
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
        let mut started = BTreeMap::new();
        for peer in peers.values() {
            if let (Some(id), Some(gate)) = (peer.live, &peer.gate) {
                started.insert(id, gate.theirs.check_started());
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
        peers: &mut BTreeMap<OnionAddr, Peer>,
        book: &mut PresenceBook,
        in_grace: &mut bool,
    ) {
        let checked = &rechecked.checked;
        for (addr, peer) in peers.iter_mut() {
            if let Some(gate) = &peer.gate {
                let started = peer.live.and_then(|id| started.get(&id));
                gate.theirs.rechecked(started, checked);
                self.carry_out(addr, peer, book);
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
    fn carry_out(
        &self,
        addr: &OnionAddr,
        peer: &mut Peer,
        book: &mut PresenceBook,
    ) -> Option<Answer> {
        let gate = peer.gate.as_mut()?;
        let answer = gate.theirs.now();
        if let Some(&Dropped { reason, .. }) = answer.dropped()
            && !gate.drop_carried_out
        {
            gate.drop_carried_out = true;
            if let Some(close) = gate.close.take() {
                let _ = close.send(Close::Drop(reason));
            }
            let state = PeerState::Refused(RefusalReason::TheirCharactersRefused(reason));
            self.member.set_peer_state(addr, state);
            self.member.report(Status::PeerDropped {
                peer: addr.clone(),
                reason,
            });
        }
        if book.keep_only(addr, |id| answer.passing.contains(&id)) {
            self.member.publish_presence(book.view());
        }
        self.member.update_gate_characters(addr, |characters| {
            characters.clone_from(&answer.shown);
        });
        Some(answer)
    }

    /// Takes in what a session told, if that session is still the peer's
    /// live one.
    fn take_news(
        &self,
        peers: &mut BTreeMap<OnionAddr, Peer>,
        book: &mut PresenceBook,
        news: FromSession,
    ) {
        let FromSession {
            peer: addr,
            id,
            news,
        } = news;
        let Some(peer) = peers.get_mut(&addr).filter(|p| p.live == Some(id)) else {
            return;
        };
        match news {
            News::Heard(mut snapshot) => {
                if let Some(gate) = &peer.gate {
                    // Only the peer's characters that pass (ADR 0014).
                    let passing = gate.theirs.now().passing;
                    snapshot
                        .characters
                        .retain(|c| passing.contains(&c.character_id));
                }
                book.heard(addr, snapshot);
                self.member.publish_presence(book.view());
            }
            News::Gate => {
                self.carry_out(&addr, peer, book);
            }
        }
    }

    /// A peer failed a handshake, or its session ended: records how it
    /// stands, and when it is dialed again if it is known. `dialed` is
    /// whether this member dialed it; `dropped` why this member's gate
    /// turned the peer down, if it did.
    async fn failed(
        &self,
        peers: &mut BTreeMap<OnionAddr, Peer>,
        addr: &OnionAddr,
        state: PeerState,
        dialed: bool,
        dropped: Option<&Dropped>,
    ) {
        let peer = peers.entry(addr.clone()).or_default();
        if peer.live.is_some() {
            return;
        }
        if peer.known {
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
        me: &OnionAddr,
        dialed: Option<OnionAddr>,
        result: Result<Accepted<BoxedStream>, HandshakeError>,
        gate: Option<Box<PeerGate>>,
        peers: &mut BTreeMap<OnionAddr, Peer>,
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
                self.failed(peers, &peer, state, was_dialed, dropped).await;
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
        // The ACL may have changed since the handshake checked it, and the
        // peer hasn't got that one. A change from now on is acted on after
        // this returns, when the session is live.
        let answer = gate.as_ref().map(|gate| gate.theirs().registered());
        if let Some(dropped) = answer.as_ref().and_then(Answer::dropped) {
            self.show_handshake_checks(&peer, answer.as_ref());
            let reason = dropped.reason;
            let state = PeerState::Refused(RefusalReason::TheirCharactersRefused(reason));
            self.failed(peers, &peer, state, was_dialed, Some(dropped))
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
                self.show_handshake_checks(&peer, answer.as_ref());
                let (gate_close, closed) = oneshot::channel();
                let entry = peers.entry(peer.clone()).or_default();
                entry.live = Some(id);
                entry.next_dial = None;
                entry.known = true;
                entry.gate = gate.as_ref().map(|gate| {
                    // Re-checked once the handshake's checks go stale.
                    let due = Instant::now() + gate.due_in();
                    *next_recheck = Some(next_recheck.map_or(due, |t| t.min(due)));
                    LiveGate {
                        theirs: gate.theirs().clone(),
                        close: Some(gate_close),
                        drop_carried_out: false,
                        disconnected: false,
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
                    news.clone(),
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
/// Also sends the member's own presence: first thing, then on each change
/// (at most once per [`PRESENCE_INTERVAL`]) and every
/// [`PRESENCE_HEARTBEAT`], and an empty snapshot when the map stops. Takes
/// the peer's snapshots in order and at the allowed rate, and drops the
/// rest.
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
/// `close` closes the session: with `GateDrop` (ADR 0014), or with a
/// goodbye when this member has disconnected. A `GateDrop` from the peer
/// closes it too.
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
    let read = async {
        let mut admission = Admission::default();
        // The peer's last snapshot, sent again to the network task when
        // which of its characters pass changes (it keeps only those).
        let mut last: Option<PresenceSnapshot> = None;
        let tell = |what: News| {
            let _ = news.send(FromSession {
                peer: peer.clone(),
                id,
                news: what,
            });
        };
        // Passes an event of the peer's gate characters on, by what stands
        // after it.
        let gate_event = |answer: &Answer, last: Option<&PresenceSnapshot>| {
            tell(News::Gate);
            if answer.changed
                && answer.gone.is_none()
                && let Some(last) = last
            {
                tell(News::Heard(last.clone()));
            }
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
                            return End::Ended(None);
                        }
                    }
                }
                running = finished(&mut handling) => {
                    if !running {
                        return End::Ended(None);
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
                () = sleep_until(give_up_at), if handling.is_none() => return End::Ended(None),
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
                        gate_event(&characters.token_checked(token), last.as_ref());
                    }
                    continue;
                }
                () = sleep_until(lapse) => {
                    let answer = characters.expect("only gated sessions lapse").lapse();
                    gate_event(&answer, last.as_ref());
                    // (A peer dropped before this is still read, so its
                    // session ends if it hangs up or switches off.)
                    if answer.gone.is_some() && answer.changed {
                        // Too late to tell it.
                        if give_up_at.is_some() {
                            return End::Ended(None);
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
                        return End::Ended(None);
                    }
                    continue;
                }
            };
            let phase = *phase.borrow();
            match msg {
                // Disconnected, it takes in nothing of the map (ADR 0014).
                Ok(
                    PeerMsg::Sync(_)
                    | PeerMsg::Presence(_)
                    | PeerMsg::Kills(_)
                    | PeerMsg::GateToken { .. },
                ) if phase.disconnected()
                    || (phase == Phase::HungUp && member.is_disconnected()) =>
                {
                    // On again, it gets those in the next session.
                    if !member.is_disconnected() {
                        return End::Ended(None);
                    }
                }
                Ok(PeerMsg::Sync(bytes)) => {
                    handling = Some(Box::pin(member.receive(peer.clone(), id, bytes)));
                }
                Ok(PeerMsg::GateDrop(reason)) if gated => {
                    return End::Ended(Some(RefusalReason::OurCharactersRefused(reason)));
                }
                Ok(PeerMsg::Presence(snapshot)) => {
                    if admission.admit(&snapshot) {
                        if gated {
                            last = Some(snapshot.clone());
                        }
                        tell(News::Heard(snapshot));
                    }
                }
                // Disconnected, it takes none (ADR 0020). The session is about
                // to end, once its goodbye is written.
                Ok(PeerMsg::Kills(_)) if member.is_disconnected() => left_out_kills = true,
                // On again before that. The peer won't send those again in
                // this session, but in the next one it does.
                Ok(PeerMsg::Kills(_)) if left_out_kills => return End::Ended(None),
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
                    gate_event(&answer, last.as_ref());
                    match answer.gone {
                        // It is disconnecting.
                        Some(Gone::SwitchedOff) => return End::Ended(None),
                        // It may have switched off for the ACL it is dropped
                        // for, and waits to hear so.
                        Some(Gone::Dropped(dropped)) => return End::Dropped(dropped.reason),
                        None => {}
                    }
                }
                // Includes an oversized presence frame, a gate frame in an
                // ungated map, and snapshots in a map without an owner key.
                Ok(
                    PeerMsg::GateDrop(_)
                    | PeerMsg::GateToken { .. }
                    | PeerMsg::GateForget { .. }
                    | PeerMsg::Roles { .. },
                )
                | Err(_) => return End::Ended(None),
            }
        }
    };
    let write = async {
        enum Next {
            Sync(Vec<u8>),
            Presence,
            Gate(Outgoing),
            Roles,
            Kills,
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
            return End::HungUp;
        }
        // The snapshots go once more after the handshake, in case they
        // changed in between, then on every change.
        let mut roles_due = roles.is_some();
        let mut sent_at = Instant::now();
        let mut own_changed = false;
        let mut close_open = gated;
        let mut phases = phase.subscribe();
        // Characters switched on or off since the handshake are sent first.
        let mut switched = gated;
        let mut kills = member.kills();
        let mut kills_to_send = KillsToSend::new(&peer_has);
        kills_to_send.take_in(&kills.borrow_and_update());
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
                Ok(()) = own.changed(), if !own_changed => {
                    own_changed = true;
                    continue;
                }
                Ok(()) = kills.changed() => {
                    kills_to_send.take_in(&kills.borrow_and_update());
                    continue;
                }
                () = tokio::time::sleep_until(due) => Next::Presence,
                bytes = out.recv() => bytes.map_or(Next::Done, Next::Sync),
                // Last, so that catching up on kills never delays the map.
                () = sleep_until(kills_to_send.due()) => Next::Kills,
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
                    return End::Ended(Some(RefusalReason::TheirCharactersRefused(reason)));
                }
                Next::Close(Close::Disconnect) => {
                    phase.send_replace(Phase::Disconnecting);
                    // The peer hangs up once it knows that every character
                    // is off. Shutting down the stream would tell it too, but
                    // over Tor nothing more would arrive then.
                    if let Some(ours) = &mut ours {
                        let _ = send_gate(&mut writer, ours.switched(&[]).await).await;
                    }
                    let _ = send_snapshot(&mut writer, seq + 1, Vec::new()).await;
                    return End::Disconnected;
                }
                Next::Goodbye => {
                    let _ = send_snapshot(&mut writer, seq + 1, Vec::new()).await;
                    break;
                }
                Next::Done => break,
            };
            if written.is_err() {
                return End::HungUp;
            }
        }
        let _ = writer.shutdown().await;
        End::Ended(None)
    };
    let refusal = 'ended: {
        let mut read = std::pin::pin!(read);
        let mut write = std::pin::pin!(write);
        let ended = tokio::select! {
            end = &mut read => end,
            end = &mut write => end,
        };
        phase.send_replace(match ended {
            End::Ended(refusal) => break 'ended refusal,
            End::Dropped(reason) => {
                phase.send_replace(Phase::Dropping(reason));
                let _ = tokio::time::timeout(GATE_DROP_TIMEOUT, write).await;
                break 'ended None;
            }
            End::Disconnected => Phase::Disconnected,
            // What the peer sent before it hung up is still read: a peer that
            // drops this member sends the new ACL and its `GateDrop`, then
            // hangs up, and a write meanwhile mustn't lose them (ADR 0018).
            End::HungUp => Phase::HungUp,
        });
        tokio::select! {
            end = read => match end {
                End::Ended(refusal) => refusal,
                _ => None,
            },
            () = until_closing(&mut stopping) => None,
        }
    };
    Event::SessionEnded { peer, id, refusal }
}

/// How a session's reading or writing ended.
enum End {
    /// It is over, because of a refusal if `Some`.
    Ended(Option<RefusalReason>),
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
