//! One map's network side: its onion service, dialing its known peers and
//! one sync session per peer (ADR 0007).
//!
//! A single task per map owns all of it: it listens, runs handshakes, keeps
//! track of each peer and starts a session task per accepted connection.
//! Sessions only move bytes. Every sync message goes to the map's actor,
//! which owns the document and each peer's sync state, the same way edits do.
//! Presence never goes near the actor: sessions send the member's own
//! snapshot, and the network task keeps the peers' snapshots.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use polarized_core::MapId;
use polarized_net::{
    Accepted, BoxedStream, FrameError, FrameReader, Gatekeeper, HandshakeError, MapSecret,
    Membership, OnionAddr, PeerMsg, PresenceSnapshot, Refusal, Transport, write_msg,
};
use tokio::io::AsyncWriteExt;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::gate::{MapGate, Outgoing, OwnCharacters, PeerGate, TheirCharacters};
use crate::member::{Member, SessionOutcome, SessionStart};
use crate::presence::{
    Admission, PRESENCE_HEARTBEAT, PRESENCE_INTERVAL, PresenceBook, send_snapshot,
};
use crate::{PeerState, RefusalReason, now};

/// How long a disconnected known peer waits before it is dialed again, and
/// how long a failed listen waits before it is tried again.
pub const REDIAL_INTERVAL: Duration = Duration::from_secs(60);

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
    },
}

#[derive(Debug, Default)]
struct Peer {
    /// Whether it is a known peer, dialed whenever disconnected.
    known: bool,
    /// The session running with it, if any.
    live: Option<u64>,
    dialing: bool,
    next_dial: Option<Instant>,
}

impl Network {
    /// Runs until `closing` (once every session has said goodbye), until
    /// aborted, or until the member's actor stops.
    pub async fn run(self) {
        let mut closing = self.closing.clone();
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
        let membership = Membership::for_map(self.map_id, &self.secret, policy, me.clone());
        let gatekeeper = Arc::new(Gatekeeper::new(membership.clone()));
        self.member.set_own_addr(me.clone());

        let mut peers: BTreeMap<OnionAddr, Peer> = BTreeMap::new();
        let start = Instant::now();
        for addr in self.member.known_peers() {
            if addr != me {
                peers.insert(
                    addr,
                    Peer {
                        known: true,
                        next_dial: Some(start),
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
        // In a gated map, a member with no gate character neither dials nor
        // accepts (its sessions close themselves): it has nothing to show.
        let mut gate_characters = self.member.gate_characters();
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
                Ok(()) = gate_characters.changed(), if self.gate.is_some() => {
                    if !gate_characters.borrow_and_update().is_empty() {
                        // Back from having none: dial right away.
                        let now = Instant::now();
                        for peer in peers.values_mut() {
                            if peer.known && peer.live.is_none() && !peer.dialing {
                                peer.next_dial = Some(now);
                            }
                        }
                    }
                }
                incoming = listener.accept(), if listening => match incoming {
                    Some(_) if self.has_nothing_to_show() => {}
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
                () = sleep_until(next_dial) => {
                    let now = Instant::now();
                    for (addr, peer) in &mut peers {
                        if peer.next_dial.is_some_and(|t| t <= now) {
                            peer.next_dial = None;
                            if peer.live.is_some() || peer.dialing || self.has_nothing_to_show() {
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
                                &mut next_session, &heard_tx,
                            ).await;
                            if stopped {
                                return;
                            }
                        }
                        Event::SessionEnded { peer, id } => {
                            // What the session took before it ended (such
                            // as a goodbye) counts, before the disconnect.
                            while let Ok(heard) = heard_rx.try_recv() {
                                take_heard(&peers, &mut book, heard);
                            }
                            self.member.close_session(peer.clone(), id).await;
                            let entry = peers.entry(peer.clone()).or_default();
                            if entry.live == Some(id) {
                                entry.live = None;
                                book.disconnected(&peer);
                                self.member.publish_presence(book.view());
                                self.member.set_peer_state(&peer, PeerState::Unreachable { since: now() });
                                if entry.known {
                                    entry.next_dial = Some(Instant::now() + REDIAL_INTERVAL);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Whether this is a gated map with no gate character switched on.
    fn has_nothing_to_show(&self) -> bool {
        self.gate.is_some() && self.member.switched_on().is_empty()
    }

    /// A gated map's gate side for one new handshake, showing the
    /// characters switched on right now.
    fn peer_gate(&self) -> Option<Box<PeerGate>> {
        let gate = self.gate.as_ref()?;
        Some(Box::new(gate.peer(self.member.switched_on())))
    }

    /// Deals with a finished handshake. Returns `true` if the actor has
    /// stopped.
    ///
    /// In a gated map, a handshake only succeeds once the peer has passed
    /// the gate, so a peer becomes a known peer only then (spec #185 §6.1).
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
        heard: &mpsc::UnboundedSender<Heard>,
    ) -> bool {
        let failed = |peers: &mut BTreeMap<OnionAddr, Peer>, addr: &OnionAddr, state| {
            let peer = peers.entry(addr.clone()).or_default();
            if peer.live.is_none() {
                self.member.set_peer_state(addr, state);
                if peer.known {
                    peer.next_dial = Some(Instant::now() + REDIAL_INTERVAL);
                }
            }
        };
        let accepted = match result {
            Ok(accepted) => accepted,
            Err(HandshakeError::Refused { peer, refusal }) => {
                failed(peers, &peer, PeerState::Refused(refusal.into()));
                return false;
            }
            Err(e) => {
                // An incoming connection that failed says nothing about any
                // peer: its claimed address isn't proven.
                if let Some(addr) = dialed {
                    let state = match e {
                        HandshakeError::BadProof => PeerState::Refused(RefusalReason::NotAMember),
                        HandshakeError::Unsupported { .. } => {
                            PeerState::Refused(RefusalReason::UnsupportedVersion)
                        }
                        _ => PeerState::Unreachable {
                            since: match self.member.peer_state(&addr) {
                                Some(PeerState::Unreachable { since }) => since,
                                _ => now(),
                            },
                        },
                    };
                    failed(peers, &addr, state);
                }
                return false;
            }
        };

        let peer = accepted.peer;
        if peer == *me {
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
                let entry = peers.entry(peer.clone()).or_default();
                entry.live = Some(id);
                entry.next_dial = None;
                entry.known = true;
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
                    gate.map(|g| g.into_session()),
                ));
            }
            SessionOutcome::Duplicate => {}
            SessionOutcome::Refused(refusal) => {
                failed(peers, &peer, PeerState::Refused(refusal.into()));
            }
            SessionOutcome::Failed => {
                failed(peers, &peer, PeerState::Unreachable { since: now() });
            }
            SessionOutcome::Stopped => return true,
        }
        false
    }
}

/// Records a snapshot a session took, if that session is still the peer's
/// live one. `true` if it was recorded.
fn take_heard(peers: &BTreeMap<OnionAddr, Peer>, book: &mut PresenceBook, heard: Heard) -> bool {
    let live = peers
        .get(&heard.peer)
        .is_some_and(|p| p.live == Some(heard.id));
    if live {
        book.heard(heard.peer, heard.snapshot);
    }
    live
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
            Some(Ok(Event::SessionEnded { peer, id })) => {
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
/// In a gated map, `gate` is the peer's and this member's gate characters
/// from the handshake (spec #185 §5). Only the peer's characters that
/// currently pass are taken from its snapshots. The peer's `GateToken`s
/// renew or add characters, its `GateForget`s remove them, and a character
/// whose token lapses is dropped; the session closes once none pass. This
/// member's tokens are renewed before they expire, its characters switched
/// on and off are sent as they change, and the session closes once it has
/// none left.
#[allow(clippy::too_many_arguments)]
async fn session(
    stream: BoxedStream,
    mut out: mpsc::UnboundedReceiver<Vec<u8>>,
    member: Member,
    peer: OnionAddr,
    id: u64,
    heard: mpsc::UnboundedSender<Heard>,
    mut closing: watch::Receiver<bool>,
    gate: Option<(TheirCharacters, OwnCharacters)>,
) -> Event {
    let (mut theirs, mut ours) = gate.unzip();
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = FrameReader::new(reader);
    let read = async {
        let mut admission = Admission::default();
        // The peer's last snapshot as it sent it, taken again whenever
        // which of its characters pass changes.
        let mut last = PresenceSnapshot::default();
        let take = |snapshot: &PresenceSnapshot, theirs: Option<&TheirCharacters>| {
            let mut snapshot = snapshot.clone();
            if let Some(theirs) = theirs {
                snapshot
                    .characters
                    .retain(|c| theirs.passes(c.character_id));
            }
            let _ = heard.send(Heard {
                peer: peer.clone(),
                id,
                snapshot,
            });
        };
        loop {
            let lapse = theirs.as_ref().and_then(TheirCharacters::next_lapse);
            let msg = tokio::select! {
                msg = reader.read() => msg,
                () = sleep_until(lapse) => {
                    let theirs = theirs.as_mut().expect("only gated sessions lapse");
                    if theirs.lapse() {
                        if theirs.none_pass() {
                            return;
                        }
                        take(&last, Some(theirs));
                    }
                    continue;
                }
            };
            let changed = match msg {
                Ok(PeerMsg::Sync(bytes)) => {
                    if !member.receive(peer.clone(), id, bytes).await {
                        return;
                    }
                    false
                }
                Ok(PeerMsg::Presence(snapshot)) => {
                    if admission.admit(&snapshot) {
                        last = snapshot;
                        true
                    } else {
                        false
                    }
                }
                Ok(PeerMsg::GateToken { token }) => match &mut theirs {
                    Some(theirs) => theirs.receive(&token).await,
                    // Not in an ungated map.
                    None => return,
                },
                Ok(PeerMsg::GateForget { character_id }) => match &mut theirs {
                    Some(theirs) => theirs.forget(character_id),
                    None => return,
                },
                // Includes an oversized presence frame.
                Err(_) => return,
            };
            if theirs.as_ref().is_some_and(TheirCharacters::none_pass) {
                return;
            }
            if changed {
                take(&last, theirs.as_ref());
            }
        }
    };
    let write = async {
        enum Next {
            Sync(Vec<u8>),
            Presence,
            Gate(Outgoing),
            Goodbye,
            Done,
        }
        let mut own = member.own_presence();
        let mut gate_characters = member.gate_characters();
        let mut seq = 1;
        // Presence goes before the first sync message.
        let first = own.borrow_and_update().clone();
        if send_snapshot(&mut writer, seq, first).await.is_err() {
            return;
        }
        // Characters switched on or off since the handshake.
        let mut switched = ours.is_some();
        let mut sent_at = Instant::now();
        let mut changed = false;
        loop {
            let due = sent_at
                + if changed {
                    PRESENCE_INTERVAL
                } else {
                    PRESENCE_HEARTBEAT
                };
            let renewal = ours.as_ref().and_then(OwnCharacters::next_renewal);
            let next = tokio::select! {
                biased;
                () = until_closing(&mut closing) => Next::Goodbye,
                () = std::future::ready(()), if switched => {
                    switched = false;
                    let characters = gate_characters.borrow_and_update().clone();
                    let ours = ours.as_mut().expect("only gated sessions switch");
                    let outgoing = ours.switched(&characters).await;
                    if characters.is_empty() {
                        // No gate character left: say so, then disconnect.
                        for character_id in outgoing.forget {
                            let _ = write_msg(&mut writer, &PeerMsg::GateForget { character_id }).await;
                        }
                        break;
                    }
                    Next::Gate(outgoing)
                }
                Ok(()) = gate_characters.changed(), if ours.is_some() => {
                    switched = true;
                    continue;
                }
                () = sleep_until(renewal) => {
                    let ours = ours.as_mut().expect("only gated sessions renew");
                    Next::Gate(ours.renew().await)
                }
                Ok(()) = own.changed(), if !changed => {
                    changed = true;
                    continue;
                }
                () = tokio::time::sleep_until(due) => Next::Presence,
                bytes = out.recv() => bytes.map_or(Next::Done, Next::Sync),
            };
            let written = match next {
                Next::Sync(bytes) => write_msg(&mut writer, &PeerMsg::Sync(bytes)).await,
                Next::Presence => {
                    seq += 1;
                    changed = false;
                    sent_at = Instant::now();
                    let characters = own.borrow_and_update().clone();
                    send_snapshot(&mut writer, seq, characters).await
                }
                Next::Gate(outgoing) => send_gate(&mut writer, outgoing).await,
                Next::Goodbye => {
                    let _ = send_snapshot(&mut writer, seq + 1, Vec::new()).await;
                    break;
                }
                Next::Done => break,
            };
            if written.is_err() {
                return;
            }
        }
        let _ = writer.shutdown().await;
    };
    tokio::select! {
        () = read => {}
        () = write => {}
    }
    Event::SessionEnded { peer, id }
}

/// Sends this member's gate characters' tokens and forgets.
async fn send_gate<W>(writer: &mut W, outgoing: Outgoing) -> Result<(), FrameError>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    for character_id in outgoing.forget {
        write_msg(writer, &PeerMsg::GateForget { character_id }).await?;
    }
    for token in outgoing.tokens {
        match write_msg(writer, &PeerMsg::GateToken { token }).await {
            // A token too big to send is left out, and lapses in time.
            Err(FrameError::TooLarge { .. }) | Ok(()) => {}
            Err(e) => return Err(e),
        }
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
        }
    }
}
