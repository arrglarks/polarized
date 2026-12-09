//! One map's network side: its onion service, dialing its known peers and
//! one sync session per peer (ADR 0007).
//!
//! A single task per map owns all of it: it listens, runs handshakes, keeps
//! track of each peer and starts a session task per accepted connection.
//! Sessions only move bytes. Every sync message goes to the map's actor,
//! which owns the document and each peer's sync state, the same way edits do.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use polarized_core::MapId;
use polarized_net::{
    Accepted, BoxedStream, FrameError, FrameReader, Gatekeeper, HandshakeError, MapSecret,
    Membership, OnionAddr, PeerMsg, Refusal, Transport, write_msg,
};
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio::time::Instant;

use crate::member::{Member, SessionOutcome, SessionStart};
use crate::{PeerState, RefusalReason, now};

/// How long a disconnected known peer waits before it is dialed again, and
/// how long a failed listen waits before it is tried again.
pub const REDIAL_INTERVAL: Duration = Duration::from_secs(60);

/// What the network task needs to run one map.
pub(crate) struct Network {
    pub map_id: MapId,
    pub nickname: String,
    pub secret: MapSecret,
    pub transport: Arc<dyn Transport>,
    pub member: Member,
}

/// A finished background job of the network task.
enum Event {
    /// A handshake ended. `dialed` is the peer we dialed, `None` for an
    /// incoming connection.
    Handshake {
        dialed: Option<OnionAddr>,
        result: Result<Accepted<BoxedStream>, HandshakeError>,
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
    /// Runs until aborted (leave, shutdown) or the member's actor stops.
    pub async fn run(self) {
        let mut listener = loop {
            match self.transport.listen(self.map_id, &self.nickname).await {
                Ok(listener) => break listener,
                Err(_) => tokio::time::sleep(REDIAL_INTERVAL).await,
            }
        };
        let me = listener.onion_addr().clone();
        let membership = Membership::new(self.map_id, &self.secret, me.clone());
        let gate = Arc::new(Gatekeeper::new(membership.clone()));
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
        loop {
            let next_dial = peers.values().filter_map(|p| p.next_dial).min();
            tokio::select! {
                incoming = listener.accept(), if listening => match incoming {
                    Some(stream) => {
                        let gate = gate.clone();
                        let epoch = self.member.epoch();
                        tasks.spawn(async move {
                            Event::Handshake { dialed: None, result: gate.accept(stream, epoch).await }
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
                            if peer.live.is_some() || peer.dialing {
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
                            ));
                        }
                    }
                }
                Some(joined) = tasks.join_next(), if !tasks.is_empty() => {
                    let Ok(event) = joined else { continue };
                    match event {
                        Event::Handshake { dialed, result } => {
                            if let Some(addr) = &dialed {
                                peers.entry(addr.clone()).or_default().dialing = false;
                            }
                            let stopped = self.handshaken(
                                &me, dialed, result, &mut peers, &mut tasks, &mut next_session,
                            ).await;
                            if stopped {
                                return;
                            }
                        }
                        Event::SessionEnded { peer, id } => {
                            self.member.close_session(peer.clone(), id).await;
                            let entry = peers.entry(peer.clone()).or_default();
                            if entry.live == Some(id) {
                                entry.live = None;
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

    /// Deals with a finished handshake. Returns `true` if the actor has
    /// stopped.
    async fn handshaken(
        &self,
        me: &OnionAddr,
        dialed: Option<OnionAddr>,
        result: Result<Accepted<BoxedStream>, HandshakeError>,
        peers: &mut BTreeMap<OnionAddr, Peer>,
        tasks: &mut JoinSet<Event>,
        next_session: &mut u64,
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
) -> Event {
    let result = match transport.dial(map_id, &peer).await {
        Ok(stream) => polarized_net::dial(stream, &membership, &peer, epoch).await,
        Err(e) => Err(HandshakeError::Frame(FrameError::Io(e))),
    };
    Event::Handshake {
        dialed: Some(peer),
        result,
    }
}

/// Moves sync messages between one peer's stream and the map's actor until
/// either side closes. The actor closes its side by dropping the sender of
/// `out` (a duplicate connection, or garbage from the peer).
async fn session(
    stream: BoxedStream,
    mut out: mpsc::UnboundedReceiver<Vec<u8>>,
    member: Member,
    peer: OnionAddr,
    id: u64,
) -> Event {
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = FrameReader::new(reader);
    let read = async {
        loop {
            match reader.read().await {
                Ok(PeerMsg::Sync(bytes)) => {
                    if !member.receive(peer.clone(), id, bytes).await {
                        return;
                    }
                }
                // Peers' presence comes with the presence ticket.
                Ok(PeerMsg::Presence(_)) => {}
                Err(_) => return,
            }
        }
    };
    let write = async {
        while let Some(bytes) = out.recv().await {
            if write_msg(&mut writer, &PeerMsg::Sync(bytes)).await.is_err() {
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

impl From<Refusal> for RefusalReason {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::NoDocument => RefusalReason::NoDocument,
            Refusal::EpochMismatch { ours, theirs } => {
                RefusalReason::EpochMismatch { ours, theirs }
            }
        }
    }
}
