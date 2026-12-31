//! A [`Member`]: one installation's place in one map, run by one actor task.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

use polarized_core::{
    AccessPolicy, CascadeError, ConnectionChoice, ConnectionId, DocumentId, EditError, Entry,
    EolStage, Epoch, GateGraph, Heads, HoleType, HoleTypes, ImportPlan, Kill, LedTo, Listings,
    MapDocument, MapId, MapName, MapState, MappedJump, MassState, PasteScope, PeerSyncState,
    Removal, Removed, Repoint, ReportWritten, Retirement, RoleSnapshots, RosterEntry, ScanGroup,
    SigId, Signature, SignatureGroup, SignatureKey, Size, SkippedLine, System, SystemClasses,
    SystemId, TargetClass, Timestamp, Unpinned, cascade_removal, merge, missing_cascade,
    parse_scan, should_map_jump, signature_cascade, stands_alone,
};
use polarized_net::{
    CharacterPresence, GateReason, Invite, KillNews, MAX_GATE_CHARACTERS, MAX_INVITE_ADDRESSES,
    MapSecret, OnionAddr, PeerVersion, Refusal,
};
use polarized_store::{GateDrops, MapFiles, MapRecord, PresenceShown, StoreError};
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio::time::Instant;

use crate::affiliation::{AffiliationLookup, Checked};
use crate::dropped::DroppedPeer;
use crate::gate::{GateServices, MapGate};
use crate::heard_of::Saved;
use crate::kill_sharing::PeerHas;
use crate::kills::{Kills, OwnKills};
use crate::pace::{Pace, sleep_until};
use crate::presence::{PeerCharacter, PresenceBook, as_shown, tidy};
use crate::roles::RolesShared;
use crate::switching::{OffReason, SwitchError, off_status};
use crate::{JoinError, MemberError, now};

/// How many commands may wait for a member's actor before senders wait.
const COMMAND_QUEUE: usize = 64;

/// How many status events a slow subscriber may fall behind before it sees
/// [`broadcast::error::RecvError::Lagged`].
const STATUS_QUEUE: usize = 256;

/// How long a further invite to a map waits for the map's onion service, to
/// tell this member's own address from the others. It is known at once unless
/// the service can't be started.
const OWN_ADDRESS_TIMEOUT: Duration = Duration::from_secs(5);

/// What a member reports on its status stream ([`Member::status`]).
///
/// More kinds may be added, so match with a wildcard arm.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Status {
    /// The map changed and the change is on disk, whether it was made here
    /// or received from a peer. Carries no diff: read [`Member::state`] for
    /// the new state.
    Changed { heads: Heads },
    /// How this member stands with `peer` changed.
    Peer { peer: OnionAddr, state: PeerState },
    /// This member and `peer` held exactly the same map at `at`. Sent each
    /// time a session with the peer settles after a change.
    Synced { peer: OnionAddr, at: Timestamp },
    /// In a gated map, a re-check found that none of `peer`'s gate
    /// characters pass any more, so this member closed the session with
    /// `GateDrop(reason)` (ADR 0014). The peer is
    /// [`RefusalReason::TheirCharactersRefused`] from now on.
    PeerDropped { peer: OnionAddr, reason: GateReason },
    /// In a gated map, this member's own character stopped passing the gate
    /// and was switched off (ADR 0014, ADR 0018), whoever reads this. With
    /// `last`, no character is on any more, so this member is disconnected
    /// from the map's peers.
    CharacterSwitchedOff {
        character_id: u64,
        why: OffReason,
        last: bool,
    },
    /// As [`CharacterSwitchedOff`](Self::CharacterSwitchedOff), but it
    /// couldn't be saved, so the character is still on. Tried again at the
    /// next re-check or change of the ACL.
    CharacterNotSwitchedOff {
        character_id: u64,
        why: OffReason,
        error: String,
    },
    /// In a gated map, ESI couldn't be reached for a re-check, and
    /// `characters` (this member's or its peers') keep passing on a check
    /// under [`AFFILIATION_GRACE`](crate::AFFILIATION_GRACE) old (ADR 0014).
    /// Sent once each time ESI goes from reachable to unreachable.
    EsiUnreachableInGrace { characters: Vec<u64> },
    /// In a gated map, `peer` had been `NotAllowed` for
    /// [`FORGET_AFTER`](crate::FORGET_AFTER) without a break, so it is no
    /// longer a known peer (ADR 0014). If it dials in, it is checked
    /// afresh. Or, in any map, `peer` turned out to be this member itself.
    PeerForgotten { peer: OnionAddr },
    /// In a gated map, `peer`'s gate characters or this member's checks of
    /// them changed, or when a dropped `peer` is dialed again moved: read
    /// [`Member::peer_gate_characters`] and [`Member::dropped_peers`].
    PeerGateCharacters { peer: OnionAddr },
    /// In a gated map with an owner key, the signed snapshots this member
    /// keeps changed (ADR 0018), signed here or received from a peer: read
    /// [`Member::roles`] and [`Member::role_snapshots`].
    RolesChanged,
}

/// How a member stands with one peer of its map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PeerState {
    /// Being dialed for the first time since the map started.
    Connecting,
    /// A sync session is running.
    Connected,
    /// Online, as the map's other members say, but without a session: with
    /// enough members online, not everyone connects to everyone (ADR 0022).
    /// It may also be out of reach for this member alone. Either way the two
    /// sync through the others.
    OnlineIndirect,
    /// Couldn't be reached, or the connection dropped, since `since`, and
    /// nobody else says it is online. While this member has too few
    /// sessions, it is dialed again after
    /// [`REDIAL_INTERVAL`](crate::REDIAL_INTERVAL), then ever less often, up
    /// to [`MAX_REDIAL_INTERVAL`](crate::MAX_REDIAL_INTERVAL).
    Unreachable { since: Timestamp },
    /// Reachable, but the two won't sync.
    Refused(RefusalReason),
}

/// Why a peer and this member won't sync.
///
/// Not `non_exhaustive`: a new reason should make `app` say what it means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalReason {
    /// The peer couldn't prove it holds the map's secret: a wrong invite, or
    /// a relay in between.
    NotAMember,
    /// Neither side has the map's document yet (two joiners).
    NoDocument,
    /// The two are on different epochs of the map (ADR 0002). Nothing is
    /// exchanged with such a peer.
    EpochMismatch { ours: Epoch, theirs: Epoch },
    /// The peer speaks a protocol version this one doesn't: older, newer,
    /// or another kind of map's.
    UnsupportedVersion(PeerVersion),
    /// In a gated map, the peer refused every one of this member's gate
    /// characters (ADR 0014).
    OurCharactersRefused(GateReason),
    /// In a gated map, this member refused every one of the peer's gate
    /// characters.
    TheirCharactersRefused(GateReason),
    /// In a gated map, none of this member's characters switched on for it
    /// could get a gate token (its login revoked, or EVE SSO out of
    /// reach), so it ended the handshake before showing any. Not the peer's
    /// doing: it isn't told why.
    NoGateToken,
}

impl RefusalReason {
    /// True if this member is the one on the older epoch, as
    /// [`Refusal::we_are_stale`] decides.
    pub fn we_are_stale(&self) -> bool {
        match *self {
            Self::EpochMismatch { ours, theirs } => {
                Refusal::EpochMismatch { ours, theirs }.we_are_stale()
            }
            _ => false,
        }
    }
}

impl fmt::Display for RefusalReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAMember => f.write_str("it couldn't prove it is a member of the map"),
            Self::NoDocument => f.write_str("neither side has the map yet"),
            Self::EpochMismatch { .. } if self.we_are_stale() => {
                f.write_str("it is on a newer epoch of the map")
            }
            Self::EpochMismatch { .. } => f.write_str("it is on another epoch of the map"),
            Self::UnsupportedVersion(PeerVersion::Older) => {
                f.write_str("it runs an older version of Polarized")
            }
            Self::UnsupportedVersion(PeerVersion::Newer) => {
                f.write_str("it runs a newer version of Polarized: update to sync with it")
            }
            Self::UnsupportedVersion(PeerVersion::OtherKind) => {
                f.write_str("it runs an incompatible version")
            }
            Self::OurCharactersRefused(reason) => match reason {
                GateReason::NotAllowed => {
                    f.write_str("none of your characters switched on for this map is in an allowed corporation or alliance")
                }
                GateReason::BadToken => f.write_str(
                    "it couldn't verify your characters; it may need to update Polarized",
                ),
                GateReason::Unverifiable => {
                    f.write_str("it couldn't check your characters with EVE's servers")
                }
                GateReason::NotAdmitted => {
                    f.write_str("none of your characters switched on for this map is on its ACL")
                }
            },
            Self::TheirCharactersRefused(reason) => match reason {
                GateReason::NotAllowed => {
                    f.write_str("none of its characters is in an allowed corporation or alliance")
                }
                GateReason::BadToken => f.write_str("its characters couldn't be verified"),
                GateReason::Unverifiable => {
                    f.write_str("its characters couldn't be checked with EVE's servers")
                }
                GateReason::NotAdmitted => f.write_str("none of its characters is on the map's ACL"),
            },
            Self::NoGateToken => f.write_str(
                "none of your characters switched on for this map could get a gate token from EVE's login server",
            ),
        }
    }
}

/// One peer as this member sees it ([`Member::peers`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerStatus {
    pub state: PeerState,
    /// When the two last held the same map, since the map started.
    pub synced_at: Option<Timestamp>,
}

/// What every handle of a member shares with its network task and actor.
#[derive(Debug)]
struct NetShared {
    secret: MapSecret,
    /// A gated map's gate, shared with its network task: its access policy
    /// (copied into every invite), affiliation cache and gate services.
    gate: Option<MapGate>,
    /// This member's onion address, once its service is up.
    own_addr: watch::Sender<Option<OnionAddr>>,
    /// The epoch of the member's document: `None` until a joiner's first
    /// peer is accepted. Written by the actor only.
    epoch: watch::Sender<Option<Epoch>>,
    peers: Mutex<BTreeMap<OnionAddr, PeerStatus>>,
    /// The known peers, as in `map.json`: the most recently connected
    /// first, then those never connected to, in invite order.
    known: Mutex<Vec<OnionAddr>>,
    /// This member's own presence as last set, before presence shown hides
    /// anything, so a change of presence shown can apply to it again.
    own_presence_in_full: Mutex<Vec<CharacterPresence>>,
    /// Who is online in the map, and this member's own presence as every
    /// other one gets it: what presence shown hides is already gone from it.
    online: watch::Sender<PresenceBook>,
    /// The other members' presence, kept by the network task.
    peer_presence: watch::Sender<Vec<PeerCharacter>>,
    /// The map's recent kills (see [`crate::kills`]).
    kills: watch::Sender<Kills>,
    /// What the installation read itself. Locked before `switches` and
    /// `kills`.
    own_kills: Arc<Mutex<OwnKills>>,
    /// The map's roster (ADR 0017), for the network task. Written by the
    /// actor only, and marked changed only when it changed.
    roster: watch::Sender<Vec<RosterEntry>>,
    /// Ticks each time a switch is written, for the network task.
    switched: watch::Sender<()>,
    /// The addresses of each further invite to the map, for the network task.
    invited: mpsc::UnboundedSender<Vec<OnionAddr>>,
    /// In a gated map, the known peers dropped or refused `NotAllowed` on
    /// either side, as in `map.json`. Written by the network task.
    gate_drops: Mutex<GateDrops>,
    /// In a gated map, each peer's gate characters with this member's last
    /// check of each. Written by the network task and the sessions.
    gate_characters: Mutex<BTreeMap<OnionAddr, BTreeMap<u64, Checked>>>,
    /// In a gated map with an owner key, this member's signing key and the
    /// signed snapshots it keeps (ADR 0018).
    roles: Option<RolesShared>,
    /// The latest report about each of this member's own gate characters,
    /// held until something first follows the status stream; `None` once it
    /// does.
    unheard: Mutex<Option<BTreeMap<u64, Status>>>,
    /// See [`Member::play_dishonest`].
    #[cfg(feature = "fixtures")]
    dishonest: std::sync::atomic::AtomicBool,
}

/// The outcome of handing the actor a connection that passed the handshake.
#[derive(Debug)]
pub(crate) enum SessionOutcome {
    Opened,
    /// Another connection with the peer is kept instead (one session per
    /// peer).
    Duplicate,
    /// The peer is on another epoch than the one this member adopted.
    Refused(Refusal),
    /// Adopting the peer's epoch couldn't be written.
    Failed,
    Stopped,
}

/// One installation's place in one map (see `GLOSSARY.md`).
///
/// A cheap handle: clones talk to the same actor, which exclusively owns the
/// map's document and files. Every call is a message to that actor, handled
/// one at a time in the order sent. Sync sessions with peers reach the
/// actor through the same queue.
///
/// Edits mirror [`MapDocument`]'s typed operations. Each returns once the
/// change is on disk, and a change that alters the map sends exactly one
/// [`Status::Changed`] before the call returns. An edit that changes nothing
/// writes nothing and sends nothing.
///
/// After [`crate::Installation::shutdown`] or [`crate::Installation::leave`]
/// every call fails with [`MemberError::Stopped`].
#[derive(Debug, Clone)]
pub struct Member {
    map_id: MapId,
    commands: mpsc::Sender<Command>,
    status: broadcast::Sender<Status>,
    /// The switches as last written to `map.json`, readable without the
    /// actor.
    switches: Arc<Mutex<Switches>>,
    net: Arc<NetShared>,
    /// The system this handle's edits add first, and when: see
    /// [`Member::adding`].
    adds: Option<(SystemId, Timestamp)>,
}

/// Which characters are switched on for one map (from its `map.json`).
#[derive(Debug, Clone)]
struct Switches {
    set: std::collections::BTreeMap<u64, bool>,
    default: bool,
    presence_shown: BTreeMap<u64, PresenceShown>,
}

impl Switches {
    fn of(record: &MapRecord) -> Self {
        Self {
            set: record.switches.clone(),
            default: record.switch_default,
            presence_shown: record.presence_shown.clone(),
        }
    }

    /// `character_id`'s presence shown: everything unless set otherwise.
    fn presence_shown(&self, character_id: u64) -> PresenceShown {
        self.presence_shown
            .get(&character_id)
            .copied()
            .unwrap_or_default()
    }
}

/// How many characters `record` has switched on.
fn switched_on_in(record: &MapRecord) -> usize {
    record.switches.values().filter(|on| **on).count()
}

/// Work for the actor. Nothing else ever touches the document.
enum Command {
    /// Applies an edit and returns how to report its outcome once persisted.
    Edit(Box<dyn FnOnce(&mut MapDocument) -> Reply + Send>),
    Read(Box<dyn FnOnce(&mut MapDocument) + Send>),
    /// Works on the map's files (such as `map.json`) off the async workers.
    Files(Box<dyn FnOnce(&mut MapFiles) + Send>),
    /// A connection with `peer` passed the handshake on `epoch`.
    OpenSession {
        session: SessionStart,
        reply: oneshot::Sender<SessionOutcome>,
    },
    /// A sync message from a peer's session, which waits for `done`.
    Receive {
        peer: OnionAddr,
        id: u64,
        bytes: Vec<u8>,
        done: oneshot::Sender<()>,
    },
    /// A session ended.
    CloseSession {
        peer: OnionAddr,
        id: u64,
        done: oneshot::Sender<()>,
    },
    /// Compact, then stop.
    Shutdown,
    /// Stop without compacting and hand the files over, to be deleted.
    Leave(oneshot::Sender<MapFiles>),
}

/// A connection that passed the handshake, offered to the actor.
pub(crate) struct SessionStart {
    pub peer: OnionAddr,
    /// This member's own address.
    pub me: OnionAddr,
    /// Who dialed this connection: `me` or `peer`.
    pub dialer: OnionAddr,
    pub epoch: Epoch,
    pub id: u64,
    /// Where the actor puts sync messages for the peer.
    pub out: mpsc::UnboundedSender<Vec<u8>>,
}

/// Sends an edit's result to its caller, given whether persisting worked.
type Reply = Box<dyn FnOnce(Result<(), MemberError>) + Send>;

impl Member {
    /// The ID of the map this member is in.
    pub fn map_id(&self) -> MapId {
        self.map_id
    }

    /// Subscribes to this member's status stream. Only events sent after the
    /// call are received. A subscriber that falls far behind gets `Lagged`
    /// and should read [`Member::state`] and [`Member::peers`] again.
    ///
    /// The first subscriber also gets what became of this member's own gate
    /// characters before the call ([`Status::CharacterSwitchedOff`],
    /// [`Status::CharacterNotSwitchedOff`]), as one may be switched off as
    /// soon as the map starts.
    pub fn status(&self) -> broadcast::Receiver<Status> {
        let mut unheard = lock(&self.net.unheard);
        let status = self.status.subscribe();
        for held in unheard.take().into_iter().flat_map(BTreeMap::into_values) {
            let _ = self.status.send(held);
        }
        status
    }

    /// The status stream, for the runtime's own tasks: it leaves what
    /// [`status`](Self::status) holds for its first subscriber.
    pub(crate) fn own_status(&self) -> broadcast::Receiver<Status> {
        self.status.subscribe()
    }

    /// Every peer this member has dealt with since the map started, with how
    /// it stands with each. Kept up to date with the [`Status::Peer`] and
    /// [`Status::Synced`] events.
    pub fn peers(&self) -> BTreeMap<OnionAddr, PeerStatus> {
        lock(&self.net.peers).clone()
    }

    /// The map's access policy if it is gated (ADR 0014), else `None`.
    pub fn policy(&self) -> Option<&AccessPolicy> {
        self.net.gate.as_ref().map(|gate| &gate.policy)
    }

    /// Checks `character_ids` against a gated map's access policy at `now`,
    /// through the map's own affiliation cache: fresh entries without
    /// asking `lookup`, and an entry within the grace period while it can't
    /// be reached. `None` for an ungated map, which has no policy.
    pub async fn check_affiliations(
        &self,
        lookup: &dyn AffiliationLookup,
        character_ids: &[u64],
        now: SystemTime,
    ) -> Result<Option<BTreeMap<u64, Checked>>, MemberError> {
        let Some(gate) = &self.net.gate else {
            return Ok(None);
        };
        let checked = gate.check_with(lookup, character_ids, now).await;
        Ok(Some(checked.map_err(MemberError::Store)?))
    }

    /// The peers this member knows: the addresses in the invites it has
    /// used, plus every peer that completed a handshake. The most recently
    /// connected come first, across restarts too. Members it has only heard
    /// of from others aren't among them.
    pub fn known_peers(&self) -> Vec<OnionAddr> {
        lock(&self.net.known).clone()
    }

    /// Refuses `invite` with [`JoinError::Mismatch`] unless it is for this
    /// member's map: it has the same map ID, secret, access policy and owner
    /// key, which all go into the handshake. Its name doesn't count, as the
    /// map may have been renamed since.
    pub fn check_invite(&self, invite: &Invite) -> Result<(), JoinError> {
        let matches = invite.map_id() == self.map_id
            && *invite.secret() == self.net.secret
            && invite.policy() == self.policy()
            && invite.owner_key() == self.owner_key();
        matches.then_some(()).ok_or(JoinError::Mismatch)
    }

    /// Makes the addresses of a further `invite` to this map known peers,
    /// after those it has, and saves them in `map.json`. Then has the network
    /// task dial them, and the known peers among them, as soon as it may.
    /// Returns how many are new.
    ///
    /// This member's own address isn't one of them. If its onion service
    /// isn't up, this waits up to [`OWN_ADDRESS_TIMEOUT`] for it. After that
    /// it can't tell, so its own address may be added and counted, until
    /// [`forget_own_addr`](Self::forget_own_addr) removes it as the service
    /// comes up.
    pub(crate) async fn add_addresses(&self, invite: &Invite) -> Result<usize, JoinError> {
        self.check_invite(invite)?;
        let addresses = invite.addresses().to_vec();
        let known = self.known_peers();
        if !addresses.iter().all(|addr| known.contains(addr)) {
            let own = self.wait_for_onion_service();
            let _ = tokio::time::timeout(OWN_ADDRESS_TIMEOUT, own).await;
        }
        let net = self.net.clone();
        let added = self.with_files(move |files| {
            let mut new = addresses.clone();
            {
                let own = net.own_addr.borrow();
                let known = lock(&net.known);
                new.retain(|addr| Some(addr) != own.as_ref() && !known.contains(addr));
            }
            let mut seen = BTreeSet::new();
            new.retain(|addr| seen.insert(addr.clone()));
            files.update_record(|r| {
                for addr in new.iter().map(OnionAddr::as_str) {
                    if !r.known_peers.iter().any(|known| known == addr) {
                        r.known_peers.push(addr.to_owned());
                    }
                }
            })?;
            let mut known = lock(&net.known);
            for addr in &new {
                // Unless it has connected meanwhile.
                if !known.contains(addr) {
                    known.push(addr.clone());
                }
            }
            drop(known);
            let _ = net.invited.send(addresses);
            Ok(new.len())
        });
        match added.await {
            Ok(added) => added.map_err(JoinError::Store),
            Err(_) => Err(JoinError::ShutDown),
        }
    }

    /// In a gated map, the known peers this member dropped or refused
    /// because none of their characters is allowed (ADR 0014), until
    /// they pass again or are forgotten ([`Status::PeerForgotten`]). They
    /// are left out of invites. Changes come with a [`Status::Peer`] event.
    pub fn dropped_peers(&self) -> BTreeMap<OnionAddr, DroppedPeer> {
        lock(&self.net.gate_drops)
            .dropped
            .iter()
            .filter_map(|(addr, record)| Some((addr.parse().ok()?, DroppedPeer::from(record))))
            .collect()
    }

    /// In a gated map, each peer's gate characters (those whose gate tokens
    /// verified) with this member's last check of each against the access
    /// policy: passing, passing on an earlier check while ESI can't be
    /// reached (`in_grace`), or not. A peer's characters are kept after
    /// its session ends, and a dropped peer's until it is forgotten.
    /// Changes come with a [`Status::PeerGateCharacters`] event.
    pub fn peer_gate_characters(&self) -> BTreeMap<OnionAddr, BTreeMap<u64, Checked>> {
        lock(&self.net.gate_characters).clone()
    }

    /// Changes this member's view of `peer`'s gate characters with `f`,
    /// and reports [`Status::PeerGateCharacters`] if it changed.
    pub(crate) fn update_gate_characters(
        &self,
        peer: &OnionAddr,
        f: impl FnOnce(&mut BTreeMap<u64, Checked>),
    ) {
        let changed = {
            let mut all = lock(&self.net.gate_characters);
            let characters = all.entry(peer.clone()).or_default();
            let before = characters.clone();
            f(characters);
            let changed = *characters != before;
            if characters.is_empty() {
                all.remove(peer);
            }
            changed
        };
        if changed {
            self.report(Status::PeerGateCharacters { peer: peer.clone() });
        }
    }

    /// In a gated map, the peers that dropped or refused this member's
    /// characters as not allowed (ADR 0014), with when this member
    /// dials each again, until one lets it back in.
    #[cfg(feature = "fixtures")]
    pub fn dropped_by(&self) -> BTreeMap<OnionAddr, SystemTime> {
        lock(&self.net.gate_drops)
            .dropped_by
            .iter()
            .filter_map(|(addr, &at)| {
                Some((addr.parse().ok()?, crate::unix_millis::from_millis(at)))
            })
            .collect()
    }

    /// Waits until this member's onion service is up, and returns its
    /// address. Doesn't wait for the map's earlier writes, unlike every call
    /// that goes to the actor.
    pub async fn wait_for_onion_service(&self) -> Result<OnionAddr, MemberError> {
        let mut own = self.net.own_addr.subscribe();
        tokio::select! {
            own = own.wait_for(Option::is_some) => Ok(own
                .map_err(|_| MemberError::Stopped)?
                .clone()
                .expect("waited for an address")),
            () = self.commands.closed() => Err(MemberError::Stopped),
        }
    }

    /// An invite to this map: anyone who has it can join (ADR 0006). It
    /// lists this member's own address first, then its known peers, the
    /// most recently connected first (remembered across restarts), up to
    /// [`MAX_INVITE_ADDRESSES`] in all.
    ///
    /// Waits until this member's onion service is up, since its address is
    /// only known then, and then until the map's earlier writes are done. To
    /// limit only the first, call
    /// [`wait_for_onion_service`](Self::wait_for_onion_service) before.
    /// Fails with [`MemberError::Read`] while a joined map hasn't arrived
    /// yet.
    pub async fn invite(&self) -> Result<Invite, MemberError> {
        let own = self.wait_for_onion_service().await?;
        let name = self.state().await?.meta.name;
        let mut addresses = vec![own.clone()];
        let dropped = lock(&self.net.gate_drops).dropped.clone();
        addresses.extend(
            lock(&self.net.known)
                .iter()
                .filter(|a| **a != own)
                // Dropped peers would refuse the invitee anyway (ADR 0014).
                .filter(|a| !dropped.contains_key(a.as_str()))
                .take(MAX_INVITE_ADDRESSES - 1)
                .cloned(),
        );
        let invite = Invite::new(self.map_id, self.net.secret.clone(), name, addresses)
            .expect("at most MAX_INVITE_ADDRESSES addresses");
        let invite = match self.policy() {
            Some(policy) => invite.with_policy(policy.clone()),
            None => invite,
        };
        Ok(match self.owner_key() {
            Some(owner) => invite.with_owner_key(owner),
            None => invite,
        })
    }

    /// Sets this member's own presence: its characters switched on for this
    /// map, with where they are while online. Peers get it, and pass it on to
    /// the rest of the map, within
    /// [`PRESENCE_INTERVAL`](crate::PRESENCE_INTERVAL) (changes in between
    /// are combined), and again every
    /// [`PRESENCE_HEARTBEAT`](crate::PRESENCE_HEARTBEAT) while it doesn't
    /// change. An empty list tells peers there is nobody to show.
    ///
    /// Presence lives in memory only: it never reaches the map or the disk.
    /// Ship names are cut to [`MAX_SHIP_NAME`](crate::MAX_SHIP_NAME) bytes,
    /// and characters that don't fit in one entry of the online list are left
    /// off.
    /// What each character's [presence shown](Self::presence_shown) hides
    /// is never sent: peers get [`Reported::Hidden`] in its place. Setting
    /// the same presence again does nothing.
    ///
    /// [`Reported::Hidden`]: polarized_net::Reported::Hidden
    pub fn set_presence(&self, characters: Vec<CharacterPresence>) {
        let characters = tidy(characters);
        *self
            .net
            .own_presence_in_full
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = characters;
        self.share_own_presence();
    }

    /// Which parts of `character_id`'s presence this map's peers see (#401).
    /// Everything, unless [`set_presence_shown`](Self::set_presence_shown)
    /// said otherwise. Switching the character off and on keeps it.
    pub fn presence_shown(&self, character_id: u64) -> PresenceShown {
        self.lock_switches().presence_shown(character_id)
    }

    /// Sets which parts of `character_id`'s presence this map's peers see.
    /// It is in `map.json` when this returns, so it survives a restart, and
    /// peers get the change within
    /// [`PRESENCE_INTERVAL`](crate::PRESENCE_INTERVAL). It never reaches the
    /// map: it is a setting of this installation.
    pub async fn set_presence_shown(
        &self,
        character_id: u64,
        shown: PresenceShown,
    ) -> Result<(), MemberError> {
        let switches = self.switches.clone();
        self.with_files(move |files| {
            let result = files.update_record(|r| {
                if shown == PresenceShown::default() {
                    r.presence_shown.remove(&character_id);
                } else {
                    r.presence_shown.insert(character_id, shown);
                }
            });
            if result.is_ok() {
                *switches.lock().unwrap_or_else(|e| e.into_inner()) = Switches::of(files.record());
            }
            result.map_err(MemberError::Store)
        })
        .await??;
        self.share_own_presence();
        Ok(())
    }

    /// Sends peers this member's own presence, less what presence shown
    /// hides, if that changed.
    fn share_own_presence(&self) {
        let characters: Vec<CharacterPresence> = {
            let in_full = self
                .net
                .own_presence_in_full
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let switches = self.lock_switches();
            in_full
                .iter()
                .map(|c| as_shown(c.clone(), switches.presence_shown(c.character_id)))
                .collect()
        };
        (self.net.online).send_if_modified(|online| online.set_own(characters));
    }

    /// The other members' presence: each character one reported, once, by
    /// character ID ([`PeerCharacter::peer`] says from which member, if
    /// several report it), whether that member is connected to this one or
    /// others passed its report on. Updated when a report arrives, when a
    /// member goes stale (its last report is
    /// [`PRESENCE_STALE_AFTER`](crate::PRESENCE_STALE_AFTER) old, or its
    /// connection dropped) and when one is removed (at
    /// [`PRESENCE_EXPIRES_AFTER`](crate::PRESENCE_EXPIRES_AFTER)). Separate
    /// from the status stream; never written anywhere.
    pub fn presence(&self) -> watch::Receiver<Vec<PeerCharacter>> {
        self.net.peer_presence.subscribe()
    }

    /// The map's recent kills, wherever in New Eden they happened: those
    /// this installation read from zKillboard and those the map's other
    /// members sent. In memory only: they never reach the map or the disk.
    /// Marked changed only when they, or the number they were read up to,
    /// changed.
    pub fn kills(&self) -> watch::Receiver<Kills> {
        self.net.kills.subscribe()
    }

    /// Takes in what this installation read itself, as [`Kills::read`] does.
    pub(crate) fn kills_read(&self, kill: Option<Kill>, number: u64, after: Option<u64>) {
        self.net
            .kills
            .send_if_modified(|kills| kills.read(kill, number, after));
    }

    /// Drops `number`, heard in this map, as it has no file. Says whether it
    /// was the highest heard.
    pub(crate) fn drop_kill_number(&self, number: u64) -> bool {
        self.net
            .kills
            .send_if_modified(|kills| kills.drop_number(number))
    }

    /// Takes in all this installation has read itself, unless this member is
    /// disconnected. For a map just created or joined.
    pub(crate) fn take_own_kills(&self) {
        let own = lock(&self.net.own_kills);
        if !self.is_disconnected() {
            self.net
                .kills
                .send_if_modified(|kills| kills.read_all(&own));
        }
    }

    /// Puts `switches`, as just written, in place. With a character on
    /// again, the map gets the kills this installation has read itself, and
    /// all it reads from then on.
    fn put_switches(&self, switches: Switches) {
        let own = lock(&self.net.own_kills);
        let disconnected = self.is_disconnected();
        *self.lock_switches() = switches;
        if disconnected && !self.is_disconnected() {
            self.net
                .kills
                .send_if_modified(|kills| kills.reconnect(&own));
        }
    }

    /// Takes in what a peer of this map sent, which goes on to the others.
    /// The number goes with it only if the map has all the kills up to it.
    pub(crate) fn kills_heard(&self, news: &KillNews, peer_has: &PeerHas) {
        let now = self.clock();
        self.net.kills.send_if_modified(|kills| {
            let counts = peer_has.number_counts(news, kills, now);
            let changed = kills.hear(news, counts, now);
            peer_has.sent_us(news, kills);
            changed
        });
    }

    /// Drops what a peer of this map sent, as it came too fast.
    pub(crate) fn drop_kills_heard(&self, news: &KillNews, peer_has: &PeerHas) {
        let now = self.clock();
        self.net.kills.send_if_modified(|kills| {
            peer_has.dropped(news, kills, now);
            false
        });
    }

    /// This installation found that zKillboard's feed goes no further than
    /// `number`, as [`Kills::read_to_end`] says.
    pub(crate) fn feed_ends(&self, number: u64, losses: u64) {
        self.net.kills.send_if_modified(|kills| {
            kills.read_to_end(number, losses);
            false
        });
    }

    /// The time now, as this installation's clock has it.
    pub(crate) fn clock(&self) -> Timestamp {
        #[cfg(feature = "fixtures")]
        return Timestamp(now().0 + lock(&self.net.own_kills).clock_ahead);
        #[cfg(not(feature = "fixtures"))]
        now()
    }

    /// Leaves out the kills that aren't recent at `at`, as
    /// [`Kills::age_out`] does.
    pub(crate) fn age_out_kills(&self, at: Timestamp) {
        self.net.kills.send_if_modified(|kills| kills.age_out(at));
    }

    /// Whether `character_id`'s jumps are auto-mapped into this map (and, in
    /// M2, its presence shared with the map's peers). A character is on
    /// only where it was switched on (or, for maps created before switches
    /// were set explicitly, by default).
    pub fn is_switched_on(&self, character_id: u64) -> bool {
        let switches = self.lock_switches();
        switches
            .set
            .get(&character_id)
            .copied()
            .unwrap_or(switches.default)
    }

    /// The characters switched on for this map by their own switch, in ID
    /// order. In a gated map, these are the gate characters (ADR 0014).
    pub fn switched_on(&self) -> Vec<u64> {
        let switches = self.lock_switches();
        switches
            .set
            .iter()
            .filter(|(_, on)| **on)
            .map(|(id, _)| *id)
            .collect()
    }

    /// Whether this is a gated map with no character switched on for it, so
    /// that this member is disconnected from its peers (ADR 0014) and takes
    /// no kills (ADR 0020). Only the switches count: whether a character
    /// still passes isn't checked here.
    pub fn is_disconnected(&self) -> bool {
        self.net.gate.is_some() && self.switched_on().is_empty()
    }

    /// Switches `character_id` on or off for this map. The switch is in
    /// `map.json` when this returns, so it survives a restart.
    ///
    /// In a gated map, a character is switched on only if the map's ACL
    /// [admits](Self::admits) it, it passes the access policy (through the
    /// map's affiliation cache, asking ESI if its check is stale) and it has
    /// a login that gives gate tokens, checked in that order; at most
    /// [`MAX_GATE_CHARACTERS`] can be on at once. Otherwise nothing changes
    /// and the [`SwitchError`] says why. One already on isn't checked again
    /// (such as at login, putting it on the roster), and switching off is
    /// never refused.
    ///
    /// Live peers are told (ADR 0014): a character switched on is shown to
    /// them with its gate token, and one switched off is forgotten.
    /// Switching off the last one disconnects this member from its peers
    /// until one is switched on again; it keeps its copy.
    pub async fn set_switch(&self, character_id: u64, on: bool) -> Result<(), SwitchError> {
        let gate = self.net.gate.clone().filter(|_| on);
        let mut checked = false;
        if let Some(gate) = &gate
            && !self.is_switched_on(character_id)
        {
            gate.may_switch_on(character_id).await?;
            checked = true;
        }
        self.write_switches(move |files| {
            if let Some(gate) = gate
                && !files.record().is_switched_on(character_id)
            {
                // It was on, and has been switched off since: it stays so.
                if !checked {
                    return Ok(None);
                }
                // The ACL may have changed during the check.
                if !gate.admits(character_id) {
                    return Err(SwitchError::NotOnAcl);
                }
                if switched_on_in(files.record()) >= MAX_GATE_CHARACTERS {
                    return Err(SwitchError::TooManyCharacters {
                        max: MAX_GATE_CHARACTERS,
                    });
                }
            }
            files
                .update_record(|r| {
                    r.switches.insert(character_id, on);
                })
                .map_err(MemberError::Store)?;
            Ok(Some(()))
        })
        .await
        .map(|_| ())
    }

    /// Switches off this member's own gate character `character_id`, which
    /// doesn't pass any more for `why`, and reports it. Does nothing if it
    /// is off already, or the ACL admits it again.
    pub(crate) async fn switch_off_failing(&self, character_id: u64, why: OffReason) {
        #[cfg(feature = "fixtures")]
        if self.net.dishonest.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let admits = {
            let gate = self.net.gate.clone();
            move || gate.is_none_or(|gate| gate.admits(character_id))
        };
        let result = self
            .write_switches(move |files| {
                if !files.record().is_switched_on(character_id)
                    || (why == OffReason::NotAdmitted && admits())
                {
                    return Ok(None);
                }
                files
                    .update_record(|r| {
                        r.switches.insert(character_id, false);
                    })
                    .map_err(MemberError::Store)?;
                Ok(Some(switched_on_in(files.record()) == 0))
            })
            .await;
        if let Some(status) = off_status(character_id, why, result) {
            self.report(status);
        }
    }

    /// Test fixture: from now on this member keeps its characters switched
    /// on though they don't pass any more, as a tampered peer would, so
    /// that a test sees what its peers make of them. Built only with the
    /// `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub fn play_dishonest(&self) {
        self.net
            .dishonest
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// Test fixture: holds up everything that needs this map's files, as a
    /// slow disk would, until the sender returned is dropped. Built only with
    /// the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn stall_files(&self) -> std::sync::mpsc::Sender<()> {
        let (release, released) = std::sync::mpsc::channel();
        let (stalled, stalling) = oneshot::channel();
        let member = self.clone();
        tokio::spawn(async move {
            let stall = move |_: &mut MapFiles| {
                let _ = stalled.send(());
                let _ = released.recv();
            };
            let _ = member.with_files(stall).await;
        });
        let _ = stalling.await;
        release
    }

    /// Changes the switches in `map.json` with `write`, on the actor, and
    /// tells the network task; `None` if it changed nothing.
    async fn write_switches<T, E>(
        &self,
        write: impl FnOnce(&mut MapFiles) -> Result<Option<T>, E> + Send + 'static,
    ) -> Result<Option<T>, E>
    where
        T: Send + 'static,
        E: From<MemberError> + Send + 'static,
    {
        let member = self.clone();
        let written = self
            .with_files(move |files| {
                let written = write(files)?;
                member.put_switches(Switches::of(files.record()));
                Ok::<_, E>(written)
            })
            .await??;
        if written.is_some() {
            self.net.switched.send_replace(());
        }
        Ok(written)
    }

    /// In a gated map with an owner key, this member's signing key and
    /// snapshots.
    pub(crate) fn roles_shared(&self) -> Option<&RolesShared> {
        self.net.roles.as_ref()
    }

    /// Changes each time a switch is written.
    pub(crate) fn switches_changed(&self) -> watch::Receiver<()> {
        self.net.switched.subscribe()
    }

    fn lock_switches(&self) -> MutexGuard<'_, Switches> {
        self.switches.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A gated map's gate, for the network task.
    pub(crate) fn gate(&self) -> Option<MapGate> {
        self.net.gate.clone()
    }

    /// The map's current state: a plain snapshot, not a live view.
    pub async fn state(&self) -> Result<MapState, MemberError> {
        self.read(|doc| doc.state().map_err(MemberError::Read))
            .await?
    }

    /// The map's current heads, as in the latest [`Status::Changed`].
    pub async fn heads(&self) -> Result<Heads, MemberError> {
        self.read(|doc| doc.heads()).await
    }

    /// Imports EVE-Scout feed entries, from a copy fetched at `now`, into
    /// the map (spec #131), and notes the fetch for the other members (ADR
    /// 0015), in one edit: see [`MapDocument::import_eve_scout`] and
    /// [`MapDocument::note_eve_scout_fetch`]. Returns what it did with each
    /// entry.
    pub async fn import_eve_scout(
        &self,
        entries: Arc<[Entry]>,
        now: Timestamp,
    ) -> Result<ImportPlan, MemberError> {
        self.edit(move |doc| {
            let plan = doc.import_eve_scout(&entries, now)?;
            doc.note_eve_scout_fetch(now)?;
            Ok(plan)
        })
        .await
    }

    /// Retires the imports whose entry has left EVE-Scout's feed as at
    /// `now` (spec #131 §7), in one edit: by the map's clock, and by
    /// absence from `copy` (a new good copy's generation time, and this
    /// installation's [`Listings`] that have noted it). See
    /// [`MapDocument::retire_eve_scout`]. Returns what it retired; nothing
    /// to retire writes nothing.
    pub async fn retire_eve_scout(
        &self,
        hole_types: &'static (impl HoleTypes + Sync),
        now: Timestamp,
        copy: Option<(Timestamp, Arc<Listings>)>,
    ) -> Result<Vec<Retirement>, MemberError> {
        self.edit(move |doc| {
            let copy = copy.as_ref().map(|(at, listings)| (*at, &**listings));
            doc.retire_eve_scout(hole_types, now, copy)
        })
        .await
    }

    /// Turns the EVE-Scout import on or off for every member (spec #131
    /// §9), as at `at`; off also retires every live import in the same
    /// edit. See [`MapDocument::set_eve_scout_import`].
    pub async fn set_eve_scout_import(
        &self,
        on: bool,
        at: Timestamp,
    ) -> Result<Vec<Retirement>, MemberError> {
        self.edit(move |doc| doc.set_eve_scout_import(on, at)).await
    }

    /// Puts this member's characters on the roster, in one edit: see
    /// [`MapDocument::add_to_roster`].
    pub(crate) async fn add_to_roster(&self, entries: Vec<RosterEntry>) -> Result<(), MemberError> {
        self.edit(move |doc| entries.iter().try_for_each(|e| doc.add_to_roster(e)))
            .await
    }

    /// This member is leaving: takes its characters off the roster (ADR
    /// 0017), and waits until every connected peer has that, or until
    /// `deadline`. Best effort: with no peer connected, nobody hears of it.
    pub(crate) async fn leave_roster(&self, deadline: tokio::time::Instant) {
        // Without an address it has written nothing this run, and has no
        // peer to tell.
        let Some(me) = self.net.own_addr.borrow().clone() else {
            return;
        };
        let mut status = self.own_status();
        let removed = self
            .edit(move |doc| {
                let before = doc.heads();
                doc.remove_from_roster(me.as_str())?;
                let after = doc.heads();
                Ok((after != before).then_some(after))
            })
            .await;
        let Ok(Some(removed)) = removed else {
            return;
        };
        let mut waiting: BTreeSet<OnionAddr> = self
            .peers()
            .into_iter()
            .filter(|(_, p)| p.state == PeerState::Connected)
            .map(|(addr, _)| addr)
            .collect();
        let told = async {
            // A `Synced` from before the removal says nothing about it.
            let mut written = false;
            while !waiting.is_empty() {
                match status.recv().await {
                    Ok(Status::Changed { heads }) => written |= heads == removed,
                    Ok(Status::Synced { peer, .. }) if written => {
                        waiting.remove(&peer);
                    }
                    Ok(Status::Peer { peer, state }) if state != PeerState::Connected => {
                        waiting.remove(&peer);
                    }
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return,
                }
            }
        };
        let _ = tokio::time::timeout_at(deadline, told).await;
    }

    /// Whether this member can rename the map: anyone can in a map without
    /// an owner key; in one with it, the owner and the managers, as for the
    /// ACL (ADR 0018). Changes come with a [`Status::RolesChanged`] event.
    pub fn may_rename(&self) -> bool {
        self.roles_shared().is_none_or(RolesShared::may_sign)
    }

    /// Renames the map for every member. Refused with
    /// [`MemberError::RenameNotPermitted`] unless this member
    /// [may](Self::may_rename).
    ///
    /// Only the member's own app enforces that: the name is in the shared
    /// document, and one that comes from a peer is taken whoever wrote it.
    pub async fn rename(&self, name: MapName) -> Result<(), MemberError> {
        let member = self.clone();
        // Checked on the actor, so that a role lost while the edit waited
        // its turn counts.
        self.edit(move |doc| {
            if !member.may_rename() {
                return Ok(Err(MemberError::RenameNotPermitted));
            }
            doc.rename(name).map(Ok)
        })
        .await?
    }

    /// Test fixture: writes the name straight into the document, as a
    /// modified client, or one from before only the owner and the managers
    /// could, does. Built only with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn rename_document(&self, name: MapName) -> Result<(), MemberError> {
        self.edit(move |doc| doc.rename(name)).await
    }

    /// Adds a system, or updates its label, notes and pin.
    pub async fn put_system(&self, system: System) -> Result<(), MemberError> {
        self.edit(move |doc| doc.put_system(&system)).await
    }

    pub async fn set_pinned(&self, system: SystemId, pinned: bool) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_pinned(system, pinned)).await
    }

    /// Adds the connection between two systems on the map (see
    /// [`MapDocument::add_connection`]).
    pub async fn add_connection(
        &self,
        a: SystemId,
        b: SystemId,
        first_seen: Timestamp,
    ) -> Result<ConnectionId, MemberError> {
        self.edit(move |doc| doc.add_connection(a, b, first_seen))
            .await
    }

    /// Connects two systems, first adding either one that isn't on the map
    /// yet (with `at` as its `added_at`). `at` is also the connection's
    /// `first_seen` if it is new. One edit: a single [`Status::Changed`].
    ///
    /// Add or restore (ADR 0011): a removed system or connection is brought
    /// back, the connection as a new hole (see
    /// [`MapDocument::add_connection`]). A jump over a connection that
    /// exists and isn't removed writes nothing.
    pub async fn connect(
        &self,
        a: SystemId,
        b: SystemId,
        at: Timestamp,
    ) -> Result<ConnectionId, MemberError> {
        self.edit(move |doc| {
            ConnectionId::new(a, b).map_err(EditError::SelfConnection)?;
            doc.add_system(a, at)?;
            doc.add_system(b, at)?;
            doc.add_connection(a, b, at)
        })
        .await
    }

    /// Auto-mapping: a character on this map moved from `from` to `to` at
    /// `at`. If `core`'s [`should_map_jump`] says the jump went through a
    /// wormhole (either end in J-space, or the systems aren't gate
    /// neighbours in `data`), maps it in one edit with `at` as the time (see
    /// [`MapDocument::map_jump`]): adds both systems, and either resolves
    /// the jump's only candidate unknown system or adds the plain
    /// connection. Returns the connection and whether the two were already
    /// connected (see [`MappedJump`]). A gate jump adds nothing and
    /// returns `None`.
    ///
    /// Jumping back through a wormhole already on the map changes nothing.
    pub async fn record_jump(
        &self,
        from: SystemId,
        to: SystemId,
        at: Timestamp,
        data: &'static (impl GateGraph + HoleTypes + SystemClasses + Sync),
    ) -> Result<Option<MappedJump>, MemberError> {
        if !should_map_jump(from, to, data) {
            return Ok(None);
        }
        self.edit(move |doc| doc.map_jump(from, to, at, data))
            .await
            .map(Some)
    }

    /// A handle for editing `system` when it may not be on the map: each
    /// edit made through it first adds `system`, with `at` as its
    /// `added_at`, or restores it if it is removed (ADR 0011), in the same
    /// commit. One that changes nothing else adds nothing (see
    /// [`MapDocument::adding`]), except a [scan](Member::apply_scan).
    ///
    /// Only for edits in a system itself: its label, notes and signatures.
    pub fn adding(&self, system: SystemId, at: Timestamp) -> Self {
        Self {
            adds: Some((system, at)),
            ..self.clone()
        }
    }

    /// Pins `system`, first adding it to the map if it isn't there
    /// (or restoring it if removed).
    pub async fn pin_system(&self, system: SystemId, at: Timestamp) -> Result<(), MemberError> {
        self.edit(move |doc| {
            doc.add_system(system, at)?;
            doc.set_pinned(system, true)
        })
        .await
    }

    /// Unpins `system`, which must be on the map. It stays on the map.
    /// Returns what [`Member::undo_unpin`] needs.
    pub async fn unpin_system(&self, system: SystemId) -> Result<Unpinned, MemberError> {
        self.edit(move |doc| doc.unpin(system)).await
    }

    /// Pins back what an Unpin by this member took off, if nothing has
    /// pinned or removed the system since (see [`MapDocument::undo_unpin`]),
    /// in one commit. Refused with [`EditError::OtherEpoch`] once the map
    /// has started a new epoch.
    pub async fn undo_unpin(&self, unpinned: Unpinned) -> Result<(), MemberError> {
        self.edit(move |doc| doc.undo_unpin(&unpinned)).await
    }

    /// Removes `system`, which must be on the map, by itself: it is marked
    /// removed and keeps its signatures, as in a cascade removal (ADR 0011).
    /// `None`, writing nothing, unless it [`stands_alone`] on the map as it
    /// is when the edit runs, so a connection a peer added is never hidden.
    /// Returns what was written, for [`Member::undo_removal`].
    pub async fn remove_system(
        &self,
        system: SystemId,
        at: Timestamp,
    ) -> Result<Option<Removed>, MemberError> {
        self.edit(move |doc| {
            let state = read(doc)?;
            if !state.systems.contains_key(&system) {
                return Err(EditError::UnknownSystem(system));
            }
            if !stands_alone(&state, system) {
                return Ok(None);
            }
            let removal = Removal {
                systems: BTreeSet::from([system]),
                ..Removal::default()
            };
            doc.remove(&removal, at).map(Some)
        })
        .await
    }

    /// Sets the label of a system on the map, leaving its notes and pin.
    /// An unchanged label writes nothing.
    pub async fn set_label(
        &self,
        system: SystemId,
        label: Option<String>,
    ) -> Result<(), MemberError> {
        self.edit_system(system, move |current| current.label = label)
            .await
    }

    /// Sets the notes of a system on the map, leaving its label and pin.
    /// Unchanged notes write nothing.
    pub async fn set_notes(
        &self,
        system: SystemId,
        notes: Option<String>,
    ) -> Result<(), MemberError> {
        self.edit_system(system, move |current| current.notes = notes)
            .await
    }

    /// Changes one field of a system on the map as it is now, so the other
    /// fields are written back as they are, which writes nothing for them.
    async fn edit_system(
        &self,
        system: SystemId,
        change: impl FnOnce(&mut polarized_core::System) + Send + 'static,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| {
            let mut current = read(doc)?
                .systems
                .remove(&system)
                .ok_or(EditError::UnknownSystem(system))?;
            change(&mut current);
            doc.put_system(&current)
        })
        .await
    }

    /// Test fixture: see [`MapDocument::force_wormhole`]. Built only with the
    /// `fixtures` feature (#115).
    #[cfg(feature = "fixtures")]
    pub async fn force_wormhole(
        &self,
        id: ConnectionId,
        system: SystemId,
        wormhole: polarized_core::Wormhole,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.force_wormhole(id, system, &wormhole))
            .await
    }

    /// Sets the hole type on `system`'s side of connection `id`, leaving
    /// its sig alone: see [`MapDocument::set_hole_type`].
    pub async fn set_hole_type(
        &self,
        id: ConnectionId,
        system: SystemId,
        hole_type: Option<HoleType>,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_hole_type(id, system, hole_type.as_ref()))
            .await
    }

    /// Sets the size of connection `id`'s wormhole pair by hand (#256):
    /// see [`MapDocument::set_connection_size`].
    pub async fn set_connection_size(
        &self,
        id: ConnectionId,
        size: Option<Size>,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_connection_size(id, size))
            .await
    }

    pub async fn set_first_seen(&self, id: ConnectionId, at: Timestamp) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_first_seen(id, at)).await
    }

    /// Records an EOL report at `stage` on connection `id`: see
    /// [`MapDocument::report_eol`].
    pub async fn report_eol(
        &self,
        id: ConnectionId,
        stage: EolStage,
        at: Timestamp,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.report_eol(id, stage, at)).await
    }

    /// Clears connection `id`'s EOL report: see [`MapDocument::clear_eol`].
    pub async fn clear_eol(&self, id: ConnectionId) -> Result<(), MemberError> {
        self.edit(move |doc| doc.clear_eol(id)).await
    }

    /// Records a mass report on connection `id`, returning what it wrote
    /// for [`Member::undo_report`].
    pub async fn report_mass(
        &self,
        id: ConnectionId,
        mass: MassState,
        at: Timestamp,
    ) -> Result<Option<ReportWritten>, MemberError> {
        self.edit(move |doc| doc.report_mass(id, mass, at)).await
    }

    /// Clears connection `id`'s mass report: see [`MapDocument::clear_mass`].
    pub async fn clear_mass(&self, id: ConnectionId) -> Result<(), MemberError> {
        self.edit(move |doc| doc.clear_mass(id)).await
    }

    /// Sets the kind of signature `key`, its scan group and group together,
    /// in one edit (#350).
    pub async fn set_signature_kind(
        &self,
        key: SignatureKey,
        scan_group: ScanGroup,
        group: SignatureGroup,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_signature_kind(&key, scan_group, group))
            .await
    }

    /// Sets the name of signature `key` alone (spec #316 §3.4). `None`
    /// clears it.
    pub async fn set_signature_name(
        &self,
        key: SignatureKey,
        name: Option<String>,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_signature_name(&key, name.as_deref()))
            .await
    }

    /// Sets the hole type seen on wormhole signature `key` before anyone
    /// jumped through it (ADR 0009). `None` clears it.
    pub async fn set_signature_hole(
        &self,
        key: SignatureKey,
        hole_type: Option<HoleType>,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_signature_hole(&key, hole_type.as_ref()))
            .await
    }

    /// Sets the class a member says wormhole signature `key` leads into, by
    /// hand (#171). `None` clears it.
    pub async fn set_signature_class(
        &self,
        key: SignatureKey,
        class: Option<TargetClass>,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_signature_class(&key, class))
            .await
    }

    /// Sets the size a member says wormhole signature `key`'s hole is, by
    /// hand (#256). `None` clears it.
    pub async fn set_signature_size(
        &self,
        key: SignatureKey,
        size: Option<Size>,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.set_signature_size(&key, size))
            .await
    }

    /// Says wormhole signature `key` leads to `target` ("Leads to", spec
    /// #100 §5), in one commit: see [`MapDocument::lead_to`]. Re-points a
    /// sig claimed later; claims onto an open end or adds a new hole as
    /// `choice` says.
    pub async fn lead_to(
        &self,
        key: SignatureKey,
        target: SystemId,
        choice: ConnectionChoice,
        at: Timestamp,
    ) -> Result<LedTo, MemberError> {
        self.edit(move |doc| doc.lead_to(&key, target, choice, at))
            .await
    }

    /// Claims wormhole signature `key` for connection `id`, in one commit:
    /// see [`MapDocument::claim_signature`].
    pub async fn claim_signature(
        &self,
        id: ConnectionId,
        key: SignatureKey,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.claim_signature(id, &key)).await
    }

    /// Un-claims the sig claimed later at connection `id`'s end in
    /// `system`: see [`MapDocument::unclaim_signature`].
    pub async fn unclaim_signature(
        &self,
        id: ConnectionId,
        system: SystemId,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.unclaim_signature(id, system))
            .await
    }

    /// Records an EOL report at `stage` on wormhole signature `key`.
    pub async fn report_signature_eol(
        &self,
        key: SignatureKey,
        stage: EolStage,
        at: Timestamp,
    ) -> Result<(), MemberError> {
        self.edit(move |doc| doc.report_signature_eol(&key, stage, at))
            .await
    }

    /// Clears the EOL report on wormhole signature `key`: see
    /// [`MapDocument::clear_signature_eol`].
    pub async fn clear_signature_eol(&self, key: SignatureKey) -> Result<(), MemberError> {
        self.edit(move |doc| doc.clear_signature_eol(&key)).await
    }

    /// Records a mass report on wormhole signature `key`, returning what it
    /// wrote for [`Member::undo_report`].
    pub async fn report_signature_mass(
        &self,
        key: SignatureKey,
        mass: MassState,
        at: Timestamp,
    ) -> Result<Option<ReportWritten>, MemberError> {
        self.edit(move |doc| doc.report_signature_mass(&key, mass, at))
            .await
    }

    /// Clears the mass report on wormhole signature `key`: see
    /// [`MapDocument::clear_signature_mass`].
    pub async fn clear_signature_mass(&self, key: SignatureKey) -> Result<(), MemberError> {
        self.edit(move |doc| doc.clear_signature_mass(&key)).await
    }

    /// Marks connection `id` collapsed, returning what it wrote for
    /// [`Member::undo_report`]; `None` if it was collapsed already.
    pub async fn mark_collapsed(
        &self,
        id: ConnectionId,
        at: Timestamp,
    ) -> Result<Option<ReportWritten>, MemberError> {
        self.edit(move |doc| doc.mark_collapsed(id, at)).await
    }

    /// Undoes a Seen in game report in one commit: see
    /// [`MapDocument::undo_report`].
    pub async fn undo_report(&self, written: ReportWritten) -> Result<(), MemberError> {
        self.edit(move |doc| doc.undo_report(&written)).await
    }

    /// Removes connection `id` by hand (the Connection panel's Remove, #84
    /// §3): a cascade removal that takes everything beyond it no home
    /// reaches, and deletes the signatures it claims in the systems that
    /// survive. `keep` is the end to keep when neither end reaches a home
    /// (see [`cascade_removal`]); without it that case is refused with
    /// [`CascadeError::NoHomeReached`] and nothing is written.
    ///
    /// The set is worked out from the map as it is when the edit runs, and
    /// written in one commit. Returns what was written, for undo.
    pub async fn remove_connection(
        &self,
        id: ConnectionId,
        keep: Option<SystemId>,
        at: Timestamp,
    ) -> Result<Result<Removed, CascadeError>, MemberError> {
        self.write_removal(at, move |state| {
            let cascade = cascade_removal(state, id, keep)?;
            Ok((cascade.removing_connection(state), cascade.starts))
        })
        .await
    }

    /// Removes claimed signature `key` (the × on its row, #84 §3): a
    /// cascade removal from the connection that claims it, on either end
    /// (see [`signature_cascade`]). Only that signature is deleted; in a
    /// loop the one at the other end is kept. Refused with
    /// [`CascadeError::NotClaimed`], writing nothing, if no connection on
    /// the map claims it.
    ///
    /// The set is worked out from the map as it is when the edit runs, and
    /// written in one commit. Returns what was written, for undo.
    pub async fn remove_claimed_signature(
        &self,
        key: SignatureKey,
        at: Timestamp,
    ) -> Result<Result<Removed, CascadeError>, MemberError> {
        self.write_removal(at, move |state| {
            let cascade = signature_cascade(state, &key)?;
            Ok((cascade.removing_signature(key), cascade.starts))
        })
        .await
    }

    /// Removes the missing signatures `sig_ids` of `system`, as a paste's
    /// offer does (#84 §3, §6): one cascade removal of what the claimed ones
    /// take together (see [`missing_cascade`]), deleting every one of them.
    /// `scope` says which of them: all, or only those that take no systems. IDs the system doesn't have are skipped.
    ///
    /// The set is worked out from the map as it is when the edit runs, and
    /// written in one commit. Returns what was written, for undo.
    pub async fn remove_missing_signatures(
        &self,
        system: SystemId,
        sig_ids: Vec<SigId>,
        scope: PasteScope,
        at: Timestamp,
    ) -> Result<Result<Removed, CascadeError>, MemberError> {
        self.write_removal(at, move |state| {
            let sig_ids = scope.signatures(state, system, &sig_ids.into_iter().collect());
            let missing = missing_cascade(state, system, &sig_ids)?;
            Ok((missing.removal(), missing.cascade.starts))
        })
        .await
    }

    /// Corrects founding signature `key` ("Leads to" on its row, spec #100
    /// §8): a cascade removal from the connection founded on it that keeps
    /// the signature, and, as `repoint` says, the new place it leads or
    /// "Unknown", in one commit (see [`MapDocument::repoint_founding`]).
    /// Returns what was written, for undo.
    pub async fn repoint_founding(
        &self,
        key: SignatureKey,
        repoint: Repoint,
        at: Timestamp,
    ) -> Result<Result<Removed, CascadeError>, MemberError> {
        self.edit(move |doc| doc.repoint_founding(&key, repoint, at))
            .await
    }

    /// Switches the founding signature of connection `id`'s end in `system`
    /// to `to`, or to none (#397), in one commit: see
    /// [`MapDocument::switch_founding`]. Returns the connection that took
    /// its place, and what was written, for undo.
    pub async fn switch_founding(
        &self,
        id: ConnectionId,
        system: SystemId,
        to: Option<SigId>,
        at: Timestamp,
    ) -> Result<(ConnectionId, Option<Removed>), MemberError> {
        self.edit(move |doc| doc.switch_founding(id, system, to, at))
            .await
    }

    /// Fixes conflicting claim `key` (spec #100 §9.5), keeping the claim of
    /// `keep`, or none of them, in one commit (see
    /// [`MapDocument::resolve_conflict`]). Returns what was written, for
    /// undo.
    pub async fn resolve_conflict(
        &self,
        key: SignatureKey,
        keep: Option<ConnectionId>,
        at: Timestamp,
    ) -> Result<Result<Removed, CascadeError>, MemberError> {
        self.edit(move |doc| doc.resolve_conflict(&key, keep, at))
            .await
    }

    /// Writes the [`Removal`] that `plan` works out from the current map,
    /// with the connections it starts from, in one commit. Every cascade
    /// removal trigger goes through here; a `plan` that refuses writes
    /// nothing. An imported connection it starts from is dismissed (see
    /// [`MapDocument::remove_dismissing`]).
    async fn write_removal(
        &self,
        at: Timestamp,
        plan: impl FnOnce(&MapState) -> Result<(Removal, BTreeSet<ConnectionId>), CascadeError>
        + Send
        + 'static,
    ) -> Result<Result<Removed, CascadeError>, MemberError> {
        self.edit(move |doc| {
            let (removal, starts) = match plan(&read(doc)?) {
                Ok(planned) => planned,
                Err(refused) => return Ok(Err(refused)),
            };
            doc.remove_dismissing(&starts, &removal, at).map(Ok)
        })
        .await
    }

    /// Undoes a cascade removal this member wrote, from the record a
    /// trigger returned (see [`MapDocument::undo_removal`] for what is
    /// skipped), in one commit. Refused with [`EditError::OtherEpoch`]
    /// once the map has started a new epoch.
    pub async fn undo_removal(&self, removed: Removed) -> Result<(), MemberError> {
        self.edit(move |doc| doc.undo_removal(&removed)).await
    }

    pub async fn upsert_signature(&self, signature: Signature) -> Result<(), MemberError> {
        self.edit(move |doc| doc.upsert_signature(&signature)).await
    }

    /// Removes a signature; `false` if it wasn't there.
    pub async fn remove_signature(&self, key: SignatureKey) -> Result<bool, MemberError> {
        self.edit(move |doc| doc.remove_signature(&key)).await
    }

    /// Deletes those of `sig_ids` that `system` has, in one change at
    /// `at`, and returns what it wrote: a copy of each signature deleted,
    /// which [`Member::undo_removal`] writes back (#338).
    pub async fn remove_signatures(
        &self,
        system: SystemId,
        sig_ids: Vec<SigId>,
        at: Timestamp,
    ) -> Result<Removed, MemberError> {
        let removal = Removal {
            signatures: sig_ids
                .into_iter()
                .map(|sig_id| SignatureKey {
                    system_id: system,
                    sig_id,
                })
                .collect(),
            ..Removal::default()
        };
        self.edit(move |doc| doc.remove(&removal, at)).await
    }

    /// Adds a new signature to `system` by hand, at 0 % signal. Says whether
    /// it did: if `system` already has `sig_id`, nothing is written and it
    /// returns `false` (#339).
    pub async fn add_signature(
        &self,
        system: SystemId,
        sig_id: SigId,
        scan_group: ScanGroup,
        group: SignatureGroup,
        name: Option<String>,
        at: Timestamp,
    ) -> Result<bool, MemberError> {
        self.edit(move |doc| {
            let key = SignatureKey {
                system_id: system,
                sig_id,
            };
            if read(doc)?.signatures.contains_key(&key) {
                return Ok(false);
            }
            doc.upsert_signature(&Signature {
                system_id: system,
                sig_id: key.sig_id,
                scan_group,
                group,
                name,
                signal_strength: 0.0,
                created_at: at,
                updated_at: at,
                hole_type: None,
                class: None,
                size: None,
                eol: None,
                mass: None,
            })?;
            Ok(true)
        })
        .await
    }

    /// Merges a probe-scanner paste into the signatures of `system`, which
    /// must be on the map.
    ///
    /// Added and updated signatures are written straight away, in one change
    /// (a known group or name is never blanked). So are higher signal
    /// strengths, which aren't reported. Known signatures that aren't
    /// in the paste are only returned in [`ScanApplied::missing`]: removing
    /// them is the caller's decision. A paste with no usable line changes
    /// nothing and comes back as [`UnusableScan`]. Any other counts as an
    /// edit for [`Member::adding`], even if it finds nothing new.
    pub async fn apply_scan(
        &self,
        system: SystemId,
        text: String,
        at: Timestamp,
    ) -> Result<Result<ScanApplied, UnusableScan>, MemberError> {
        // It adds the system itself: `edit` would take that back after a
        // scan that writes nothing.
        let adds = self.adds.filter(|(added, _)| *added == system);
        let member = Self {
            adds: None,
            ..self.clone()
        };
        let apply = move |doc: &mut MapDocument| {
            if adds.is_none() && !read(doc)?.systems.contains_key(&system) {
                return Err(EditError::UnknownSystem(system));
            }
            let scan = parse_scan(&text);
            if scan.sigs.is_empty() {
                return Ok(Err(UnusableScan {
                    skipped: scan.skipped,
                }));
            }
            if let Some((_, added_at)) = adds {
                doc.add_system(system, added_at)?;
            }
            let state = read(doc)?;
            let existing: Vec<Signature> = state
                .signatures
                .into_values()
                .filter(|s| s.system_id == system)
                .collect();
            let diff = merge(&existing, &scan.sigs);
            let known = diff.updated.iter().chain(&diff.stronger);
            for sig in diff.added.iter().chain(known) {
                doc.upsert_signature(&Signature {
                    system_id: system,
                    sig_id: sig.sig_id,
                    scan_group: sig.scan_group,
                    group: sig.group,
                    name: sig.name.clone(),
                    signal_strength: sig.signal_strength,
                    // Write-once: an updated signature keeps its own.
                    created_at: at,
                    updated_at: at,
                    hole_type: None,
                    class: None,
                    size: None,
                    eol: None,
                    mass: None,
                })?;
            }
            let ids =
                |sigs: Vec<polarized_core::ParsedSig>| sigs.into_iter().map(|s| s.sig_id).collect();
            Ok(Ok(ScanApplied {
                added: ids(diff.added),
                updated: ids(diff.updated),
                missing: diff.missing,
            }))
        };
        member.edit(apply).await
    }

    pub(crate) async fn edit<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut MapDocument) -> Result<T, EditError> + Send + 'static,
    ) -> Result<T, MemberError> {
        let (tx, rx) = oneshot::channel();
        let adds = self.adds;
        let job = move |doc: &mut MapDocument| -> Reply {
            let outcome = match adds {
                Some((system, at)) => doc.adding(system, at, f),
                None => f(doc),
            };
            Box::new(move |persisted: Result<(), MemberError>| {
                let result = persisted.and(outcome.map_err(MemberError::Edit));
                let _ = tx.send(result);
            })
        };
        self.send(Command::Edit(Box::new(job))).await?;
        rx.await.map_err(|_| MemberError::Stopped)?
    }

    async fn read<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut MapDocument) -> T + Send + 'static,
    ) -> Result<T, MemberError> {
        let (tx, rx) = oneshot::channel();
        let job = move |doc: &mut MapDocument| {
            let _ = tx.send(f(doc));
        };
        self.send(Command::Read(Box::new(job))).await?;
        rx.await.map_err(|_| MemberError::Stopped)
    }

    pub(crate) async fn with_files<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut MapFiles) -> T + Send + 'static,
    ) -> Result<T, MemberError> {
        let (tx, rx) = oneshot::channel();
        let job = move |files: &mut MapFiles| {
            let _ = tx.send(f(files));
        };
        self.send(Command::Files(Box::new(job))).await?;
        rx.await.map_err(|_| MemberError::Stopped)
    }

    async fn send(&self, command: Command) -> Result<(), MemberError> {
        self.commands
            .send(command)
            .await
            .map_err(|_| MemberError::Stopped)
    }

    /// Asks the actor to compact and stop. Commands sent earlier are handled
    /// first.
    pub(crate) async fn stop(&self) {
        let _ = self.commands.send(Command::Shutdown).await;
    }

    /// Asks the actor to stop without compacting and hand over its files.
    pub(crate) async fn leave(&self) -> Option<MapFiles> {
        let (tx, rx) = oneshot::channel();
        self.send(Command::Leave(tx)).await.ok()?;
        rx.await.ok()
    }

    // ----- For the network task -----

    /// The epoch of the member's document (ADR 0002). `None` for a joined
    /// map until its first peer accepts it.
    pub fn epoch(&self) -> Option<Epoch> {
        *self.net.epoch.borrow()
    }

    /// This member's onion address, once its service is up.
    pub(crate) fn own_addr(&self) -> watch::Receiver<Option<OnionAddr>> {
        self.net.own_addr.subscribe()
    }

    /// The map's roster.
    pub(crate) fn roster_changed(&self) -> watch::Receiver<Vec<RosterEntry>> {
        self.net.roster.subscribe()
    }

    /// Who is online in the map, as this member knows.
    pub(crate) fn presence_book(&self) -> &watch::Sender<PresenceBook> {
        &self.net.online
    }

    /// Saves the addresses heard of. Best effort: a failed write is put
    /// right by the next.
    pub(crate) async fn save_heard_of(&self, saved: Saved) {
        let _ = self
            .with_files(move |files| files.update_record(|r| saved.store(r)))
            .await;
    }

    pub(crate) fn publish_presence(&self, view: Vec<PeerCharacter>) {
        self.net.peer_presence.send_if_modified(|current| {
            if *current == view {
                return false;
            }
            *current = view;
            true
        });
    }

    pub(crate) fn set_own_addr(&self, addr: OnionAddr) {
        self.net.own_addr.send_replace(Some(addr));
    }

    /// Takes `me`, this member's own address, off its known peers. An invite
    /// may have listed it before the onion service was up
    /// ([`add_addresses`](Self::add_addresses)). Best effort: a failed write
    /// is made up for by the next start.
    pub(crate) async fn forget_own_addr(&self, me: OnionAddr) {
        let net = self.net.clone();
        let own = me.clone();
        // On the actor, so after any invite that came before the address was
        // known.
        let was_known = self.with_files(move |files| {
            let was_known = {
                let mut known = lock(&net.known);
                let before = known.len();
                known.retain(|addr| *addr != own);
                known.len() < before
            };
            let _ = files.update_record(|r| r.known_peers.retain(|addr| addr != own.as_str()));
            was_known
        });
        if was_known.await.unwrap_or_default() {
            self.report(Status::PeerForgotten { peer: me });
        }
    }

    pub(crate) fn peer_state(&self, peer: &OnionAddr) -> Option<PeerState> {
        lock(&self.net.peers).get(peer).map(|p| p.state)
    }

    /// Records how this member stands with `peer`, and reports it if that
    /// changed.
    pub(crate) fn set_peer_state(&self, peer: &OnionAddr, state: PeerState) {
        {
            let mut peers = lock(&self.net.peers);
            match peers.get_mut(peer) {
                Some(known) if known.state == state => return,
                Some(known) => known.state = state,
                None => {
                    peers.insert(
                        peer.clone(),
                        PeerStatus {
                            state,
                            synced_at: None,
                        },
                    );
                }
            }
        }
        let _ = self.status.send(Status::Peer {
            peer: peer.clone(),
            state,
        });
    }

    /// Sends `status` to the member's status stream.
    pub(crate) fn report(&self, status: Status) {
        if let Status::CharacterSwitchedOff { character_id, .. }
        | Status::CharacterNotSwitchedOff { character_id, .. } = &status
            && let Some(unheard) = &mut *lock(&self.net.unheard)
        {
            unheard.insert(*character_id, status);
            return;
        }
        let _ = self.status.send(status);
    }

    /// Test fixture: sends `status` on the member's status stream, as if
    /// the member had found it, such as a re-check's findings. Built only
    /// with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub fn inject_status(&self, status: Status) {
        self.report(status);
    }

    /// A session with `peer` started: it is now a known peer, and the most
    /// recently connected one (both saved in `map.json`).
    pub(crate) async fn connected_to(&self, peer: &OnionAddr) {
        let moved = {
            let mut known = lock(&self.net.known);
            let moved = known.first() != Some(peer);
            if moved {
                known.retain(|a| a != peer);
                known.insert(0, peer.clone());
            }
            moved
        };
        if moved {
            let addr = peer.as_str().to_owned();
            // Best effort: a peer missing from `map.json`, or out of order
            // there, is put right the next time it connects.
            let _ = self
                .with_files(move |files| {
                    files.update_record(|r| {
                        r.known_peers.retain(|a| *a != addr);
                        r.known_peers.insert(0, addr);
                    })
                })
                .await;
        }
    }

    /// The dropped-peer bookkeeping (see [`dropped`]), for the network task.
    pub(crate) fn gate_drops(&self) -> GateDrops {
        lock(&self.net.gate_drops).clone()
    }

    /// Changes the dropped-peer bookkeeping for `peer` with `f`, and saves
    /// it in `map.json` if it changed. If `f` returns `true`, `peer` stops
    /// being a known peer and [`Status::PeerForgotten`] is sent. Returns
    /// what `f` did.
    pub(crate) async fn update_gate_drops(
        &self,
        peer: &OnionAddr,
        f: impl FnOnce(&mut GateDrops) -> bool,
    ) -> bool {
        let (forget, changed) = {
            let mut drops = lock(&self.net.gate_drops);
            let before = drops.clone();
            let forget = f(&mut drops);
            (forget, *drops != before)
        };
        if forget {
            lock(&self.net.known).retain(|a| a != peer);
            lock(&self.net.peers).remove(peer);
            lock(&self.net.gate_characters).remove(peer);
        }
        if changed || forget {
            let net = self.net.clone();
            let addr = peer.as_str().to_owned();
            // Best effort, like `connected_to`. Each write takes the latest
            // state, so a failed one is put right by the next.
            let _ = self
                .with_files(move |files| {
                    let drops = lock(&net.gate_drops).clone();
                    // An invite may have made it a known peer again meanwhile.
                    let known = lock(&net.known).iter().any(|a| a.as_str() == addr);
                    files.update_record(|r| {
                        r.gate_drops = drops;
                        if forget && !known {
                            r.known_peers.retain(|a| *a != addr);
                        }
                    })
                })
                .await;
        }
        if forget {
            self.report(Status::PeerForgotten { peer: peer.clone() });
        } else if changed {
            // Such as when it is dialed again, which no state change shows.
            self.report(Status::PeerGateCharacters { peer: peer.clone() });
        }
        forget
    }

    pub(crate) async fn open_session(&self, session: SessionStart) -> SessionOutcome {
        let (reply, rx) = oneshot::channel();
        if self
            .send(Command::OpenSession { session, reply })
            .await
            .is_err()
        {
            return SessionOutcome::Stopped;
        }
        rx.await.unwrap_or(SessionOutcome::Stopped)
    }

    /// Hands a sync message from a session to the actor, and waits until it
    /// is handled: a session that waits for this never has more than one in
    /// the actor's queue. `false` once the actor has stopped.
    pub(crate) async fn receive(&self, peer: OnionAddr, id: u64, bytes: Vec<u8>) -> bool {
        let (done, rx) = oneshot::channel();
        let command = Command::Receive {
            peer,
            id,
            bytes,
            done,
        };
        self.send(command).await.is_ok() && rx.await.is_ok()
    }

    /// Tells the actor a session ended, and waits until its sync state is
    /// saved.
    pub(crate) async fn close_session(&self, peer: OnionAddr, id: u64) {
        let (done, rx) = oneshot::channel();
        if self
            .send(Command::CloseSession { peer, id, done })
            .await
            .is_ok()
        {
            let _ = rx.await;
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// What [`Member::apply_scan`] did with a paste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanApplied {
    /// Signatures the system didn't have, now added.
    pub added: Vec<SigId>,
    /// Known signatures whose group or name the paste changed. One that only
    /// got a higher signal strength isn't listed.
    pub updated: Vec<SigId>,
    /// Known signatures that weren't in the paste. They are still there:
    /// only offer to remove them.
    pub missing: Vec<SigId>,
}

/// A paste in which no line could be used. Nothing changed.
#[derive(Debug, Clone, PartialEq)]
pub struct UnusableScan {
    /// Every non-blank line, with why it couldn't be read.
    pub skipped: Vec<SkippedLine>,
}

impl fmt::Display for UnusableScan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.skipped.first() {
            Some(line) => write!(
                f,
                "no line of the scan could be read (line {}: {})",
                line.line, line.reason
            ),
            None => f.write_str("the scan has no lines"),
        }
    }
}

impl std::error::Error for UnusableScan {}

/// The document's state inside an edit. Only an uninitialised (joiner's)
/// document can't be read, and that can't be edited either.
fn read(doc: &MapDocument) -> Result<MapState, EditError> {
    doc.state().map_err(|_| EditError::NotInitialised)
}

/// A joined map's document before its first peer: empty, in a stand-in
/// epoch that is never saved (the member's real epoch is `None`).
pub(crate) fn not_yet_arrived(record: &MapRecord) -> MapDocument {
    let id = DocumentId {
        map_id: record.map_id,
        epoch: Epoch {
            seq: 0,
            id: [0; 16],
        },
    };
    MapDocument::empty(id, record.actor_id.clone())
}

/// Starts the actor for one map and returns its handle, the addresses of
/// further invites as they come, and its task.
///
/// `doc` must hold everything in `files` (or be [`not_yet_arrived`] if the
/// map has no epoch yet). A gated map checks characters with `services`.
pub(crate) fn spawn(
    doc: MapDocument,
    files: MapFiles,
    services: &Arc<dyn GateServices>,
    own_kills: Arc<Mutex<OwnKills>>,
) -> (
    Member,
    mpsc::UnboundedReceiver<Vec<OnionAddr>>,
    tokio::task::JoinHandle<Result<(), StoreError>>,
) {
    let (commands, rx) = mpsc::channel(COMMAND_QUEUE);
    let (status, _) = broadcast::channel(STATUS_QUEUE);
    let (invited, invited_rx) = mpsc::unbounded_channel();
    let record = files.record();
    let roles = RolesShared::of(record);
    let gate = record.policy.clone().map(|policy| {
        let snapshots = roles.as_ref().map(RolesShared::subscribe);
        MapGate::new(services.clone(), policy, files.dir().to_owned(), snapshots)
    });
    let net = Arc::new(NetShared {
        secret: MapSecret(record.secret.0),
        gate,
        own_addr: watch::Sender::new(None),
        epoch: watch::Sender::new(record.epoch),
        peers: Mutex::default(),
        known: Mutex::new(
            record
                .known_peers
                .iter()
                .filter_map(|a| a.parse().ok())
                .collect(),
        ),
        own_presence_in_full: Mutex::default(),
        online: watch::Sender::new(PresenceBook::new(
            u64::try_from(crate::now().0).unwrap_or_default(),
        )),
        peer_presence: watch::Sender::new(Vec::new()),
        kills: watch::Sender::new(Kills::default()),
        own_kills,
        roster: watch::Sender::new(doc.roster()),
        switched: watch::Sender::new(()),
        invited,
        gate_drops: Mutex::new(record.gate_drops.clone()),
        gate_characters: Mutex::default(),
        roles,
        unheard: Mutex::new(Some(BTreeMap::new())),
        #[cfg(feature = "fixtures")]
        dishonest: Default::default(),
    });
    let member = Member {
        map_id: record.map_id,
        commands,
        status: status.clone(),
        switches: Arc::new(Mutex::new(Switches::of(record))),
        net: net.clone(),
        adds: None,
    };
    let mut actor = Actor {
        doc,
        files: Some(files),
        status,
        unsaved: false,
        roles: net.roles.as_ref().map(RolesShared::subscribe),
        net,
        sessions: HashMap::new(),
    };
    actor.take_signed_homes();
    (member, invited_rx, tokio::spawn(actor.run(rx)))
}

struct Actor {
    doc: MapDocument,
    /// `None` only while a blocking file operation has it.
    files: Option<MapFiles>,
    status: broadcast::Sender<Status>,
    /// A change failed to reach disk, so only a full snapshot will do.
    unsaved: bool,
    net: Arc<NetShared>,
    /// In a map with an owner key, the signed snapshots, for the homes.
    roles: Option<watch::Receiver<RoleSnapshots>>,
    sessions: HashMap<OnionAddr, Session>,
}

/// A running sync session with one peer, as the actor sees it.
struct Session {
    id: u64,
    dialer: OnionAddr,
    out: mpsc::UnboundedSender<Vec<u8>>,
    state: PeerSyncState,
    /// The sync state as last written to disk.
    saved: Vec<u8>,
    /// The heads [`Status::Synced`] was last sent for.
    synced: Option<Heads>,
    /// When the peer may be sent its next sync message.
    pace: Pace,
    /// Since the last sync message, something came up that may need another
    /// one, but `pace` didn't allow it yet.
    held_back: bool,
}

impl Actor {
    async fn run(mut self, mut commands: mpsc::Receiver<Command>) -> Result<(), StoreError> {
        if self.files().needs_compaction() {
            // Best effort: the change files are still there if this fails.
            let _ = self.compact().await;
        }
        loop {
            let command = tokio::select! {
                command = commands.recv() => command,
                () = sleep_until(self.next_held_back()) => {
                    self.send_sync_messages();
                    continue;
                }
            };
            let Some(command) = command else { break };
            self.follow_signed_homes();
            match command {
                Command::Edit(job) => {
                    let before = self.doc.heads();
                    let reply = job(&mut self.doc);
                    let heads = self.doc.heads();
                    if heads == before {
                        reply(Ok(()));
                        continue;
                    }
                    self.publish_roster();
                    match self.persist().await {
                        Ok(()) => {
                            let _ = self.status.send(Status::Changed { heads });
                            reply(Ok(()));
                        }
                        Err(e) => reply(Err(MemberError::Store(e))),
                    }
                    self.send_sync_messages();
                }
                Command::Read(job) => job(&mut self.doc),
                Command::Files(job) => self.with_files(job).await,
                Command::OpenSession { session, reply } => {
                    let opened = self.open_session(session).await;
                    let _ = reply.send(opened);
                    self.send_sync_messages();
                }
                Command::Receive {
                    peer,
                    id,
                    bytes,
                    done,
                } => {
                    self.receive(peer, id, bytes).await;
                    let _ = done.send(());
                }
                Command::CloseSession { peer, id, done } => {
                    if self.sessions.get(&peer).is_some_and(|s| s.id == id) {
                        self.save_sync_state(&peer).await;
                        self.sessions.remove(&peer);
                    }
                    let _ = done.send(());
                }
                Command::Shutdown => break,
                Command::Leave(reply) => {
                    let _ = reply.send(self.files.take().expect("files are back after each use"));
                    return Ok(());
                }
            }
        }
        // Clean shutdown (or every handle dropped): save where each session
        // got to, and fold the changes into one snapshot.
        let peers: Vec<OnionAddr> = self.sessions.keys().cloned().collect();
        for peer in peers {
            self.save_sync_state(&peer).await;
        }
        if self.unsaved || self.files().change_files() > 0 {
            self.compact().await?;
        }
        Ok(())
    }

    fn epoch(&self) -> Option<Epoch> {
        *self.net.epoch.borrow()
    }

    /// Before each command, so every read and edit uses the homes in force
    /// then (ADR 0018).
    fn follow_signed_homes(&mut self) {
        let changed = self.roles.as_ref().map(|roles| roles.has_changed());
        if let Some(Ok(true)) = changed {
            self.take_signed_homes();
        }
    }

    /// Gives the document the signed homes in force.
    fn take_signed_homes(&mut self) {
        if let Some(roles) = &mut self.roles {
            let held = roles.borrow_and_update();
            let homes = held.roles().homes().map(|list| list.homes().to_vec());
            self.doc.set_signed_homes(homes);
        }
    }

    /// Tells the network task of the roster, if it changed.
    fn publish_roster(&self) {
        let roster = self.doc.roster();
        self.net.roster.send_if_modified(|current| {
            let changed = *current != roster;
            if changed {
                *current = roster;
            }
            changed
        });
    }

    async fn open_session(&mut self, start: SessionStart) -> SessionOutcome {
        match self.epoch() {
            Some(ours) if ours != start.epoch => {
                return SessionOutcome::Refused(Refusal::EpochMismatch {
                    ours,
                    theirs: start.epoch,
                });
            }
            Some(_) => {}
            None => {
                if self.adopt_epoch(start.epoch).await.is_err() {
                    return SessionOutcome::Failed;
                }
            }
        }

        // One session per peer. Of two connections dialed by different
        // sides, both sides keep the one dialed by the smaller address
        // (ADR 0006); a new connection dialed by the same side replaces the
        // old one, which is probably dead.
        let state = match self.sessions.remove(&start.peer) {
            Some(existing) => {
                let keeper = std::cmp::min(&start.me, &start.peer);
                if existing.dialer != start.dialer && existing.dialer == *keeper {
                    self.sessions.insert(start.peer, existing);
                    return SessionOutcome::Duplicate;
                }
                // Dropping `existing` closes its connection. Only the
                // persistent part of its state carries over.
                PeerSyncState::decode(&existing.state.encode()).unwrap_or_default()
            }
            None => {
                let peer = start.peer.as_str().to_owned();
                match self
                    .with_files(move |f| f.read_sync_state(&peer))
                    .await
                    .ok()
                    .flatten()
                    .and_then(|bytes| PeerSyncState::decode(&bytes).ok())
                {
                    Some(state) => state,
                    None => PeerSyncState::new(),
                }
            }
        };
        let saved = state.encode();
        self.sessions.insert(
            start.peer,
            Session {
                id: start.id,
                dialer: start.dialer,
                out: start.out,
                state,
                saved,
                synced: None,
                pace: Pace::of_sync_sent(),
                held_back: false,
            },
        );
        SessionOutcome::Opened
    }

    /// A joined map's first peer was accepted: take on its epoch, with an
    /// empty document until the sync brings the map.
    async fn adopt_epoch(&mut self, epoch: Epoch) -> Result<(), StoreError> {
        let record = self.files().record();
        let id = DocumentId {
            map_id: record.map_id,
            epoch,
        };
        let mut doc = MapDocument::empty(id, record.actor_id.clone());
        let snapshot = doc.save();
        self.with_files(move |f| f.adopt_epoch(epoch, &snapshot))
            .await?;
        let _ = doc.save_incremental();
        self.doc = doc;
        self.take_signed_homes();
        self.net.epoch.send_replace(Some(epoch));
        Ok(())
    }

    async fn receive(&mut self, peer: OnionAddr, id: u64, bytes: Vec<u8>) {
        let Some(session) = self.sessions.get_mut(&peer).filter(|s| s.id == id) else {
            return;
        };
        let before = self.doc.heads();
        if self
            .doc
            .receive_sync_message(&mut session.state, &bytes)
            .is_err()
        {
            // Garbage from the peer: drop the session, which closes it.
            self.sessions.remove(&peer);
            return;
        }
        let heads = self.doc.heads();
        if heads != before {
            self.publish_roster();
            // One batch: everything this message brought, persisted at once.
            if self.persist().await.is_ok() {
                let _ = self.status.send(Status::Changed { heads });
            }
        }
        self.send_sync_messages();
        self.save_sync_state(&peer).await;
    }

    /// When the first peer that something is held back from may be sent it.
    fn next_held_back(&self) -> Option<Instant> {
        let held_back = self.sessions.values().filter(|s| s.held_back);
        held_back
            .map(|s| s.pace.wait_until().unwrap_or_else(Instant::now))
            .min()
    }

    /// Sends each peer what it lacks, and reports peers that now hold
    /// exactly this map.
    ///
    /// A peer whose [`Pace`] is used up gets it later, in one message with
    /// whatever else has come up by then. Otherwise, when changes come
    /// faster than a round trip, each one would start another back-and-forth
    /// that goes on until the map is quiet (#472).
    fn send_sync_messages(&mut self) {
        let mut synced = Vec::new();
        let heads = self.doc.heads();
        for (peer, session) in &mut self.sessions {
            session.held_back = session.pace.wait_until().is_some();
            if !session.held_back
                && let Some(message) = self.doc.generate_sync_message(&mut session.state)
            {
                let _ = session.out.send(message);
                session.pace.count_one();
            }
            if self.doc.is_in_sync(&session.state) && session.synced.as_ref() != Some(&heads) {
                session.synced = Some(heads.clone());
                synced.push(peer.clone());
            }
        }
        let at = now();
        for peer in synced {
            {
                let mut peers = lock(&self.net.peers);
                if let Some(status) = peers.get_mut(&peer) {
                    status.synced_at = Some(at);
                }
            }
            let _ = self.status.send(Status::Synced { peer, at });
        }
    }

    /// Writes `peer`'s sync state if it changed since it was last written.
    /// Best effort: without it the next session only starts further back.
    async fn save_sync_state(&mut self, peer: &OnionAddr) {
        let Some(session) = self.sessions.get(peer) else {
            return;
        };
        let bytes = session.state.encode();
        if bytes == session.saved || self.epoch().is_none() {
            return;
        }
        let name = peer.as_str().to_owned();
        let written = bytes.clone();
        if self
            .with_files(move |f| f.write_sync_state(&name, &written))
            .await
            .is_ok()
            && let Some(session) = self.sessions.get_mut(peer)
        {
            session.saved = bytes;
        }
    }

    /// Puts the latest change on disk, compacting when due.
    async fn persist(&mut self) -> Result<(), StoreError> {
        let change = self.doc.save_incremental();
        if self.unsaved {
            return self.compact().await;
        }
        if let Err(e) = self.with_files(move |f| f.append_change(&change)).await {
            // The change is no longer in `save_incremental`; only a snapshot
            // can still save it.
            self.unsaved = true;
            return self.compact().await.map_err(|_| e);
        }
        if self.files().needs_compaction() {
            // The change itself is safe; a failed compaction is retried after
            // the next change.
            let _ = self.compact().await;
        }
        Ok(())
    }

    async fn compact(&mut self) -> Result<(), StoreError> {
        let snapshot = self.doc.save();
        self.with_files(move |f| f.compact(&snapshot)).await?;
        self.unsaved = false;
        Ok(())
    }

    fn files(&self) -> &MapFiles {
        self.files.as_ref().expect("files are back after each use")
    }

    /// Runs blocking file I/O off the async workers.
    async fn with_files<T: Send + 'static>(
        &mut self,
        f: impl FnOnce(&mut MapFiles) -> T + Send + 'static,
    ) -> T {
        let mut files = self.files.take().expect("files are back after each use");
        let (files, out) = tokio::task::spawn_blocking(move || {
            let out = f(&mut files);
            (files, out)
        })
        .await
        .expect("a file operation panicked");
        self.files = Some(files);
        out
    }
}
