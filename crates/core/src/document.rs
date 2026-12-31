//! The map document: one map, in one epoch, held in an Automerge document.
//!
//! # Layout inside the document
//!
//! Only the map's creator builds the root objects (ADR 0002), so they never
//! conflict. Below the root every value is a scalar. There are no per-system
//! or per-connection objects, because two members creating the same object
//! concurrently would conflict, and one side's edits would vanish. Instead each
//! collection is one map whose keys are `<entity>/<field>`:
//!
//! ```text
//! name         Str        the map name
//! eve_scout_import             Bool  the EVE-Scout import switch (spec #131
//!                                    §9.1); absent means on
//! eve_scout_import_changed_at  Int   when it last changed
//! eve_scout_fetched_at         Int   the newest time a member fetched a
//!                                    good copy of EVE-Scout's feed and
//!                                    imported it into the map (ADR 0015)
//! roster/<member>/<character>/name       Str  the roster (ADR 0017): keys
//! roster/<member>/<character>/joined_at  Int  of the root itself, written
//!                                    once each by the member they name
//! destinations/<system>/added_at  Int  the map-wide destinations (spec
//!                                    #614): keys of the root itself too
//! homes        List<Int>  replaced whole by every edit; in a map with a
//!                         signed home list only a copy for old clients
//!                         (ADR 0018)
//! systems      Map        "<system>/added_at" Int, "/label" Str, "/notes" Str, "/pinned" Bool,
//!                         "/removed_at" Int, "/restored" Counter
//! connections  Map        "<id>/first_seen" Int, <id> as in ConnectionId:
//!                         "low:high" or "low:high@<system>/<sig>",
//!                         "/low_sig" "/low_hole" "/high_sig" "/high_hole" Str,
//!                         "/eol" "/mass" "/collapsed" Bytes (an encoded report),
//!                         "/size" Str (a hand-set size, #256),
//!                         "/removed_at" Int, "/restored" Counter,
//!                         "/source" Str (an import's source:
//!                         `eve-scout/<id>`, spec #131 §4.2),
//!                         "/source_dismissed_at" Int (§7.1),
//!                         "/source_off_at" Int (§9.2)
//! signatures   Map        "<system>:<sig>/<field>", one scalar per field:
//!                         "/created_at" "/updated_at" Int, "/scan_group" "/group"
//!                         "/name" Str, "/signal" F64, and what was seen of its
//!                         wormhole before a jump (ADR 0009): "/hole" Str,
//!                         "/class" Str (a hand-set class, #171), "/size"
//!                         Str (a hand-set size, #256), "/eol" "/mass" Bytes
//!                         (an encoded report)
//! ```
//!
//! The roster and the map-wide destinations came after the first maps were
//! created, so they have no object of their own: in a map without one,
//! several members would create it at once, and all but one side's entries
//! would vanish.
//!
//! Every field merges on its own, last writer wins. So a collapse and a
//! concurrent EOL report both survive, and two members adding the same
//! connection end up with one. The exception is an EOL report, which
//! carries its stage: of concurrent ones, the one with the latest report
//! time is read, whichever Automerge picked (ADR 0012). One in the old
//! stage-less format reads as no report. A record missing a required field
//! (for example a signature removed by one member while another updated it)
//! is skipped on read.
//!
//! A system or connection with a `removed_at` is **removed** (ADR 0011): it
//! stays in the document but is no longer on the map. Adding it again deletes
//! the key, so a concurrent re-mark its author hadn't seen wins. `restored`
//! counts the times it was added again: marking it creates the counter, and
//! each restore increments it. Clearing the mark writes the same value whoever
//! does it, but increments of one counter add up, so undo can tell that another
//! member brought a system back too (#164), or that a connection was removed
//! and added again since (#569). Undo clearing a mark isn't a restore.
//!
//! Nothing outside the map's facts and reported state is written: estimates,
//! presence and view state stay out (ADR 0002), and an edit that changes
//! nothing writes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use automerge::sync::SyncDoc;
use automerge::transaction::Transactable;
use automerge::{AutoCommit, ChangeHash, ObjId, ObjType, ROOT, ReadDoc, ScalarValue, Value};
use serde::{Deserialize, Serialize};

use crate::actor::ActorId;
use crate::cascade::{
    AddedConnection, AddedFrom, AddedSystem, CascadeError, Mark, Marked, Removal, Removed,
    ReplacedEol, conflict_cascade, conflict_losers, dead_removal, founded_on, is_on_map,
    repoint_cascade, retirement_cascade,
};
use crate::connection::{
    Connection, ConnectionId, EolStage, HoleType, MassState, Report, SelfConnection, SourceMarkers,
    Wormhole,
};
use crate::eve_scout::{
    Changes, Entry, EntryAction, ImportPlan, ImportSwitch, Listings, Retire, Retirement, entry_of,
    eve_scout_actor, import_on, plan_import, plan_retirement, plan_switch_off,
    signatures_left_by_retirement, source_of,
};
use crate::hole::{
    dead_between, founded_in, joining, open_connections, removed_twins, same_connection,
    with_merged_twin, with_merged_twins,
};
use crate::map::{DocumentId, Epoch, MapId, MapMeta, MapName};
use crate::roster::RosterEntry;
use crate::signature::{ScanGroup, SigId, Signature, SignatureGroup, SignatureKey};
use crate::system::{Homes, System, SystemId};
use crate::time::Timestamp;
use crate::unknown::{holds_claim, jump_candidates, stores_claim, taken_off_at};
use crate::wormhole::{HoleSpawns, HoleTypes, Size, Space, SystemClasses, TargetClass, classify};

const NAME: &str = "name";
const EVE_SCOUT_IMPORT: &str = "eve_scout_import";
const EVE_SCOUT_IMPORT_CHANGED_AT: &str = "eve_scout_import_changed_at";
const EVE_SCOUT_FETCHED_AT: &str = "eve_scout_fetched_at";
const HOMES: &str = "homes";
const SYSTEMS: &str = "systems";
const CONNECTIONS: &str = "connections";
const SIGNATURES: &str = "signatures";
/// What every roster key of the root starts with.
const ROSTER_PREFIX: &str = "roster/";
/// Every field of a roster entry: all go when it is taken off.
const ROSTER_FIELDS: [&str; 2] = [ROSTER_NAME, ROSTER_JOINED_AT];
const ROSTER_NAME: &str = "name";
const ROSTER_JOINED_AT: &str = "joined_at";
/// What the key of every map-wide destination starts with, at the root.
const DESTINATIONS_PREFIX: &str = "destinations/";
/// The one field of a map-wide destination.
const DESTINATION_ADDED_AT: &str = "added_at";
/// The field marking a system or connection removed (ADR 0011).
const REMOVED_AT: &str = "removed_at";

/// Marks the bytes from [`MapDocument::save`], ahead of the document ID.
const SAVE_MAGIC: &[u8; 4] = b"PZMD";
const SAVE_VERSION: u8 = 1;
const SAVE_HEADER_LEN: usize = SAVE_MAGIC.len() + 1 + 16 + 4 + 16;

/// The map's state, read out of the document as domain types.
#[derive(Debug, Clone, PartialEq)]
pub struct MapState {
    pub meta: MapMeta,
    /// The homes in force ([`MapDocument::set_signed_homes`]). `None` until
    /// a member sets the homes.
    pub homes: Option<Homes>,
    pub systems: BTreeMap<SystemId, System>,
    pub connections: BTreeMap<ConnectionId, Connection>,
    pub signatures: BTreeMap<SignatureKey, Signature>,
    /// Whether members import EVE-Scout's feed into the map (spec #131 §9).
    pub eve_scout_import: ImportSwitch,
    /// The newest time a member fetched a good copy of EVE-Scout's feed and
    /// imported it into the map, by that member's clock (ADR 0015). Other
    /// members skip their own fetch while it is recent.
    pub eve_scout_fetched_at: Option<Timestamp>,
    /// Every character switched on in the map (ADR 0017), by member, then
    /// character ID.
    pub roster: Vec<RosterEntry>,
    /// The map-wide destinations, each with when it was added (spec #614,
    /// D3). A home can have an entry here too, such as after a concurrent
    /// edit, and so can a system that static data doesn't know.
    pub map_destinations: BTreeMap<SystemId, Timestamp>,
}

impl MapState {
    /// Whether `system` is one of the homes in force.
    pub fn is_home(&self, system: SystemId) -> bool {
        self.homes
            .as_ref()
            .is_some_and(|homes| homes.contains(system))
    }
}

/// The Automerge op that wrote a `removed_at` mark (see
/// [`MapDocument::remove`]). Opaque: only the document can compare it with
/// what a key holds now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkOp(ObjId);

/// One field a Seen in game report wrote (#336): enough for
/// [`MapDocument::undo_report`] to put back what the field held before.
/// Opaque: only the document can compare it with what the field holds now.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportWritten {
    epoch: Epoch,
    obj: ObjId,
    key: String,
    /// The op that wrote the report.
    op: ObjId,
    /// What the field held before, if anything.
    was: Option<ScalarValue>,
}

/// The fields of a removed connection that adding it again cleared or
/// overwrote, as they were before (see [`AddedConnection`]). Opaque: only
/// the document can write them back.
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectionFields(BTreeMap<&'static str, ScalarValue>);

/// A report that can be cleared: a field of a connection, and of a
/// signature, whose copy goes with it.
#[derive(Clone, Copy)]
enum ReportField {
    Eol,
    Mass,
}

impl fmt::Display for ReportField {
    /// The field's name in the document.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Eol => "eol",
            Self::Mass => "mass",
        })
    }
}

/// The fields adding a removed connection again clears, so it is a new hole
/// (ADR 0011), besides its mark. It also overwrites `first_seen`.
///
/// That includes an import's `/source` and its markers (spec #131 §6.6): a
/// member adding a removed import again makes it their own. The import's
/// own re-add writes them afresh.
const CLEARED_ON_READD: [&str; 16] = [
    "low_sig",
    "low_hole",
    "high_sig",
    "high_hole",
    "eol",
    "mass",
    "size",
    "collapsed",
    "source",
    "source_updated_at",
    "source_in_system",
    "source_in_sig",
    "source_wh_type",
    "source_wh_exits_outward",
    "source_eol_at",
    "source_off_at",
];

/// Every field adding a removed connection again clears or overwrites,
/// besides its mark: what undo of a re-point puts back.
fn overwritten_on_readd() -> impl Iterator<Item = &'static str> {
    std::iter::once("first_seen").chain(CLEARED_ON_READD)
}

/// A point in the document's history: the hashes of its latest changes.
///
/// Read the map as it was at that point with [`MapDocument::state_at`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Heads(pub Vec<[u8; 32]>);

impl Heads {
    fn hashes(&self) -> Vec<ChangeHash> {
        self.0.iter().copied().map(ChangeHash).collect()
    }
}

/// What [`MapDocument::map_jump`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappedJump {
    /// The connection the jump went through.
    pub connection: ConnectionId,
    /// The two systems were already connected by a hole that wasn't dead at
    /// the time of the jump, so nothing was written (D27 of #745).
    pub was_connected: bool,
}

/// Error returned by an edit that can't be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    /// The document is a joiner's empty one and hasn't received its first
    /// sync yet.
    NotInitialised,
    UnknownSystem(SystemId),
    UnknownConnection(ConnectionId),
    UnknownSignature(SignatureKey),
    SelfConnection(SelfConnection),
    /// The system isn't either end of the connection.
    NotAnEnd {
        connection: ConnectionId,
        system: SystemId,
    },
    /// The connection's end in the system holds the signature the
    /// connection was founded on (ADR 0010): its sig can't be changed
    /// there, only re-pointed with "Leads to" or switched
    /// ([`MapDocument::switch_founding`]).
    FoundingSide {
        connection: ConnectionId,
        system: SystemId,
    },
    /// Switching the founding signature of an end that doesn't hold one
    /// (#397): its sig is claimed and un-claimed instead.
    NotFounding {
        connection: ConnectionId,
        system: SystemId,
    },
    /// Another connection already claims the signature, perhaps a removed
    /// import ([`holds_claim`]).
    AlreadyClaimed {
        signature: SignatureKey,
        by: ConnectionId,
    },
    /// The connection's end in the system isn't open for "Leads to" to
    /// claim: it isn't on the map, doesn't join the two systems named, or
    /// already has a sig claimed there (spec #100 §5.2).
    NotOpen {
        connection: ConnectionId,
        system: SystemId,
    },
    /// Fixing a conflicting claim by keeping a connection that isn't one
    /// of the signature's claimants (spec #100 §9.5).
    NotAClaimant {
        signature: SignatureKey,
        connection: ConnectionId,
    },
    /// "Leads to" on a conflicting claim (spec #100 §9): only the
    /// conflict's fix settles which claimant keeps the signature.
    Conflicting(SignatureKey),
    /// Naming an Abyssal system as where a wormhole leads: wormholes never
    /// lead to Abyssal deadspace.
    Abyssal(SystemId),
    /// An undo record written in another epoch of the map: the document
    /// has been re-based since (ADR 0002).
    OtherEpoch,
}

/// Which connection "Leads to" writes a signature onto (spec #100 §5.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionChoice {
    /// The one connection on the map to the named system whose end is open, if
    /// there is exactly one; a new connection if there is none; and if there are
    /// several, nothing yet: the member picks with [`LedTo::Choose`].
    Decide,
    /// That connection, which must be one of those open ends.
    Existing(ConnectionId),
    /// A new connection: the one founded on the signature (ADR 0010).
    New,
}

/// What a founding signature is corrected to (spec #100 §8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repoint {
    /// It leads to `target`: claimed onto `onto`, a connection to `target`
    /// whose end in the signature's system is open, or with `onto` `None`
    /// a new hole founded on it.
    To {
        target: SystemId,
        onto: Option<ConnectionId>,
    },
    /// "Unknown": it leads nowhere known, so its unknown system comes back.
    Unknown,
}

/// What "Leads to" did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedTo {
    /// Claimed the signature onto this connection already on the map.
    Claimed(ConnectionId),
    /// Added the connection founded on the signature.
    Founded(ConnectionId),
    /// Nothing written: these connections' ends are all open, so the member
    /// picks one of them or a new hole. A hole the view merges is listed
    /// once, by its signature-keyed ID.
    Choose(Vec<ConnectionId>),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInitialised => {
                f.write_str("the map hasn't arrived yet: edits wait for the first sync")
            }
            Self::UnknownSystem(id) => write!(f, "system {id} isn't on the map"),
            Self::UnknownConnection(id) => write!(f, "connection {id} isn't on the map"),
            Self::UnknownSignature(key) => write!(
                f,
                "signature {} isn't in system {} on the map",
                key.sig_id, key.system_id
            ),
            Self::SelfConnection(e) => e.fmt(f),
            Self::NotAnEnd { connection, system } => {
                write!(f, "system {system} isn't an end of connection {connection}")
            }
            Self::FoundingSide { connection, system } => write!(
                f,
                "connection {connection} was founded on its signature in system {system}: \
                 use \"Leads to\" on that signature"
            ),
            Self::NotFounding { connection, system } => write!(
                f,
                "connection {connection} wasn't founded on a signature in system {system}"
            ),
            Self::AlreadyClaimed { signature, by } => write!(
                f,
                "signature {} in system {} is already claimed by connection {by}",
                signature.sig_id, signature.system_id
            ),
            Self::NotOpen { connection, system } => write!(
                f,
                "connection {connection} has no open end in system {system} to claim"
            ),
            Self::NotAClaimant {
                signature,
                connection,
            } => write!(
                f,
                "connection {connection} doesn't claim signature {} in system {}",
                signature.sig_id, signature.system_id
            ),
            Self::Conflicting(key) => write!(
                f,
                "signature {} in system {} is claimed by more than one connection: \
                 keep one claim or none to fix it",
                key.sig_id, key.system_id
            ),
            Self::Abyssal(system) => {
                write!(f, "a wormhole never leads to Abyssal system {system}")
            }
            Self::OtherEpoch => f.write_str("the map has started a new epoch since"),
        }
    }
}

impl std::error::Error for EditError {}

/// Error returned when reading a map that can't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// The document is a joiner's empty one, or was empty at the given heads.
    NotInitialised,
    /// The heads name a change this document doesn't have.
    UnknownHeads,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotInitialised => f.write_str("the map hasn't arrived yet"),
            Self::UnknownHeads => f.write_str("the document doesn't have those heads"),
        }
    }
}

impl std::error::Error for ReadError {}

/// Error returned by [`MapDocument::load`] and [`MapDocument::load_incremental`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// The bytes don't start like a saved map document.
    NotAMapDocument,
    /// The bytes hold a different map, or the same map in another epoch.
    WrongDocument {
        expected: DocumentId,
        found: DocumentId,
    },
    /// Automerge couldn't read the document.
    Corrupt(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAMapDocument => f.write_str("not a saved map document"),
            Self::WrongDocument { expected, found } => write!(
                f,
                "expected map {} epoch {}, found map {} epoch {}",
                expected.map_id, expected.epoch.seq, found.map_id, found.epoch.seq
            ),
            Self::Corrupt(e) => write!(f, "corrupt map document: {e}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Error returned for a sync message that can't be used. The bytes came from
/// a peer and are untrusted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncError(String);

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bad sync message: {}", self.0)
    }
}

impl std::error::Error for SyncError {}

/// What this document knows about one peer's copy, for the sync protocol.
///
/// Keep one per peer (and per epoch). [`PeerSyncState::encode`] gives the part
/// worth persisting between sessions.
#[derive(Debug, Clone, Default)]
pub struct PeerSyncState {
    state: automerge::sync::State,
    /// This document's heads in the last message generated for the peer.
    told: Option<Vec<automerge::ChangeHash>>,
}

impl PeerSyncState {
    /// The state for a peer we know nothing about yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// The persistent part of the state, as bytes.
    pub fn encode(&self) -> Vec<u8> {
        self.state.encode()
    }

    /// Reads back bytes from [`PeerSyncState::encode`].
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        automerge::sync::State::decode(bytes)
            .map(|state| Self { state, told: None })
            .map_err(|e| SyncError(e.to_string()))
    }
}

/// One map document: a map in one epoch, stored in Automerge.
///
/// Its [`DocumentId`] is held beside the Automerge document, never inside it
/// (ADR 0002). There's no operation that deletes a system or connection.
#[derive(Debug, Clone)]
pub struct MapDocument {
    id: DocumentId,
    doc: AutoCommit,
    /// See [`MapDocument::set_signed_homes`].
    signed_homes: Option<Vec<SystemId>>,
}

/// What an Unpin wrote, for its undo (ADR 0016 rule 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unpinned {
    /// The epoch it was written in; undo is refused in another.
    pub epoch: Epoch,
    /// The system that was unpinned.
    pub system: SystemId,
}

/// A map-wide destination that was taken off, for its undo (ADR 0016 rule
/// 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovedMapDestination {
    /// The epoch it was removed in; undo is refused in another.
    pub epoch: Epoch,
    pub system: SystemId,
    /// When it had been added.
    pub added_at: Timestamp,
}

impl MapDocument {
    /// Creates a new map named `name`, in a fresh random epoch with `seq` 0.
    ///
    /// Only the map's creator calls this. Everyone else starts from
    /// [`MapDocument::empty`] and receives the map by sync, because root
    /// objects created independently would conflict (ADR 0002).
    ///
    /// `actor` is the member's own random actor ID (ADR 0004).
    pub fn create(map_id: MapId, name: MapName, actor: ActorId) -> Self {
        let mut epoch_id = [0; 16];
        getrandom::fill(&mut epoch_id).expect("the OS random number source failed");
        let id = DocumentId {
            map_id,
            epoch: Epoch {
                seq: 0,
                id: epoch_id,
            },
        };
        let mut this = Self::empty(id, actor);
        this.put(&ROOT, NAME, name.as_str());
        for key in [SYSTEMS, CONNECTIONS, SIGNATURES] {
            this.doc
                .put_object(ROOT, key, ObjType::Map)
                .expect("writing to the root can't fail");
        }
        this
    }

    /// A joiner's document for `id`, holding nothing until the first sync
    /// arrives. Until then every edit fails with [`EditError::NotInitialised`].
    pub fn empty(id: DocumentId, actor: ActorId) -> Self {
        let doc = AutoCommit::new().with_actor(automerge::ActorId::from(actor.0));
        Self {
            id,
            doc,
            signed_homes: None,
        }
    }

    /// Loads bytes from [`MapDocument::save`], refusing them unless they hold
    /// the document `id`.
    pub fn load(id: DocumentId, actor: ActorId, bytes: &[u8]) -> Result<Self, LoadError> {
        let (found, body) = read_header(bytes)?;
        if found != id {
            return Err(LoadError::WrongDocument {
                expected: id,
                found,
            });
        }
        let doc = AutoCommit::load(body)
            .map_err(|e| LoadError::Corrupt(e.to_string()))?
            .with_actor(automerge::ActorId::from(actor.0));
        Ok(Self {
            id,
            doc,
            signed_homes: None,
        })
    }

    /// Applies bytes from [`MapDocument::save_incremental`].
    pub fn load_incremental(&mut self, bytes: &[u8]) -> Result<(), LoadError> {
        self.doc
            .load_incremental(bytes)
            .map(drop)
            .map_err(|e| LoadError::Corrupt(e.to_string()))
    }

    /// The whole document, compacted, with its [`DocumentId`] in front.
    pub fn save(&mut self) -> Vec<u8> {
        let mut out = Vec::with_capacity(SAVE_HEADER_LEN);
        out.extend_from_slice(SAVE_MAGIC);
        out.push(SAVE_VERSION);
        out.extend_from_slice(&self.id.map_id.0);
        out.extend_from_slice(&self.id.epoch.seq.to_be_bytes());
        out.extend_from_slice(&self.id.epoch.id);
        out.extend_from_slice(&self.doc.save());
        out
    }

    /// The changes made since the last `save` or `save_incremental`, to be
    /// applied after the last save with [`MapDocument::load_incremental`].
    pub fn save_incremental(&mut self) -> Vec<u8> {
        self.doc.save_incremental()
    }

    /// The map ID and epoch this document belongs to.
    pub fn id(&self) -> DocumentId {
        self.id
    }

    /// The actor ID this document writes its changes under.
    pub fn actor_id(&self) -> ActorId {
        ActorId(self.doc.get_actor().to_bytes().to_vec())
    }

    /// Whether the map has arrived, so edits are accepted.
    pub fn is_initialised(&self) -> bool {
        let reader = self.reader();
        reader.scalar(&ROOT, NAME).is_some()
            && [SYSTEMS, CONNECTIONS, SIGNATURES]
                .iter()
                .all(|key| reader.root_map(key).is_some())
    }

    /// The document's current point in history.
    pub fn heads(&mut self) -> Heads {
        Heads(self.doc.get_heads().into_iter().map(|h| h.0).collect())
    }

    // ----- Sync -----

    /// The next message to send to the peer, or `None` if there's nothing to
    /// send until the peer replies. A message may hold the whole document.
    pub fn generate_sync_message(&mut self, peer: &mut PeerSyncState) -> Option<Vec<u8>> {
        // Automerge takes a peer that reports these heads to know that this
        // document has them too. It doesn't if they came from elsewhere, or
        // from the peer itself, since the last message.
        let heads = self.doc.get_heads();
        if peer.told.as_ref() != Some(&heads) {
            peer.state.have_responded = false;
        }
        let message = self.doc.sync().generate_sync_message(&mut peer.state)?;
        peer.told = Some(heads);
        Some(message.encode())
    }

    /// Whether the peer is known to hold exactly this document's changes:
    /// the heads it last reported are this document's heads.
    pub fn is_in_sync(&mut self, peer: &PeerSyncState) -> bool {
        let Some(theirs) = &peer.state.their_heads else {
            return false;
        };
        let mut theirs: Vec<[u8; 32]> = theirs.iter().map(|h| h.0).collect();
        let mut ours = self.heads().0;
        theirs.sort_unstable();
        ours.sort_unstable();
        theirs == ours && peer.state.their_need.as_ref().is_none_or(Vec::is_empty)
    }

    /// Applies a message received from the peer. The bytes are untrusted:
    /// anything malformed is an error, never a panic.
    pub fn receive_sync_message(
        &mut self,
        peer: &mut PeerSyncState,
        message: &[u8],
    ) -> Result<(), SyncError> {
        let message =
            automerge::sync::Message::decode(message).map_err(|e| SyncError(e.to_string()))?;
        self.doc
            .sync()
            .receive_sync_message(&mut peer.state, message)
            .map_err(|e| SyncError(e.to_string()))
    }

    // ----- Edits -----

    /// Renames the map.
    pub fn rename(&mut self, name: MapName) -> Result<(), EditError> {
        self.require_initialised()?;
        self.put_if_changed(&ROOT, NAME, name.as_str());
        Ok(())
    }

    /// Replaces the homes in the document, as [`edit_homes`](Self::edit_homes)
    /// does.
    pub fn set_homes(&mut self, homes: &Homes) -> Result<(), EditError> {
        self.edit_homes(homes.as_slice())
    }

    /// Makes `homes` the document's own, as an edit in a map without an owner
    /// key: also deletes the map-wide entries of the homes this adds or
    /// removes. They are the map's homes only while no signed list counts
    /// ([`MapDocument::set_signed_homes`]).
    pub fn edit_homes(&mut self, homes: &[SystemId]) -> Result<(), EditError> {
        let before = self.document_homes().ok_or(EditError::NotInitialised)?;
        self.write_homes(homes)?;
        self.clear_changed_homes(&before, homes)
    }

    /// Deletes the map-wide entry of each system that is in only one of
    /// `before` and `after`, the homes before and after an edit to them (spec
    /// #614, D6). It belongs in the same commit as that edit. Without such an
    /// entry nothing is written.
    pub fn clear_changed_homes(
        &mut self,
        before: &[SystemId],
        after: &[SystemId],
    ) -> Result<(), EditError> {
        let removed = before.iter().filter(|home| !after.contains(home));
        let added = after.iter().filter(|home| !before.contains(home));
        for &system in removed.chain(added) {
            self.remove_map_destination(system)?;
        }
        Ok(())
    }

    /// Takes `homes` as the homes in force, from the signed list that counts
    /// (ADR 0018), or `None` if none does. From then on [`state`](Self::state),
    /// and every edit that reads the map's homes, uses them in place of the
    /// document's, which any member can change.
    ///
    /// They aren't part of the document: they are neither saved nor synced
    /// with it, and [`state_at`](Self::state_at) gives the document's.
    pub fn set_signed_homes(&mut self, homes: Option<Vec<SystemId>>) {
        self.signed_homes = homes;
    }

    /// The homes in the document itself, whatever the signed ones: none if
    /// it has no usable list. `None` until the map has arrived.
    pub fn document_homes(&self) -> Option<Vec<SystemId>> {
        self.is_initialised().then(|| {
            self.reader()
                .homes()
                .map_or_else(Vec::new, Vec::<SystemId>::from)
        })
    }

    /// Writes `homes` as the document's own and nothing else: a copy of the
    /// signed list for clients from before signed homes, where
    /// [`edit_homes`](Self::edit_homes) is an edit. An empty list leaves the
    /// document with no homes.
    pub fn write_homes(&mut self, homes: &[SystemId]) -> Result<(), EditError> {
        let current = self.document_homes().ok_or(EditError::NotInitialised)?;
        if current == homes {
            return Ok(());
        }
        let list = self
            .doc
            .put_object(ROOT, HOMES, ObjType::List)
            .expect("writing to the root can't fail");
        for (i, home) in homes.iter().enumerate() {
            self.doc
                .insert(&list, i, i64::from(home.0))
                .expect("appending to a new list can't fail");
        }
        Ok(())
    }

    /// Puts a character on the roster (ADR 0017). One its member already has
    /// there is left as it is, and nothing is written. A member adds only
    /// its own characters.
    pub fn add_to_roster(&mut self, entry: &RosterEntry) -> Result<(), EditError> {
        self.require_initialised()?;
        let key = |field| roster_key(&entry.member, entry.character_id, field);
        self.put_once(&ROOT, &key(ROSTER_NAME), entry.name.as_str());
        self.put_once(&ROOT, &key(ROSTER_JOINED_AT), entry.joined_at.0);
        Ok(())
    }

    /// The roster (ADR 0017), without reading the rest of the map.
    pub fn roster(&self) -> Vec<RosterEntry> {
        self.reader().roster()
    }

    /// Takes every character of `member` off the roster. A member does this
    /// for its own as it leaves the map (ADR 0017).
    pub fn remove_from_roster(&mut self, member: &str) -> Result<(), EditError> {
        self.require_initialised()?;
        for entry in self.reader().roster() {
            if entry.member == member {
                for field in ROSTER_FIELDS {
                    self.put_opt(&ROOT, &roster_key(member, entry.character_id, field), None);
                }
            }
        }
        Ok(())
    }

    /// Makes `system` a map-wide destination (spec #614, D3). One that is
    /// listed is left as it is, and nothing is written.
    ///
    /// Who may do that, whether the system is a home and how many there can
    /// be is for the caller to check.
    pub fn add_map_destination(
        &mut self,
        system: SystemId,
        at: Timestamp,
    ) -> Result<(), EditError> {
        self.require_initialised()?;
        if !self.reader().map_destinations().contains_key(&system) {
            self.put(&ROOT, &destination_key(system), at.0);
        }
        Ok(())
    }

    /// Takes `system` off the map-wide destinations, returning what
    /// [`MapDocument::undo_remove_map_destination`] needs. `None`, writing
    /// nothing, if it isn't listed.
    pub fn remove_map_destination(
        &mut self,
        system: SystemId,
    ) -> Result<Option<RemovedMapDestination>, EditError> {
        self.require_initialised()?;
        let listed = self.reader().map_destinations().remove(&system);
        let Some(added_at) = listed else {
            return Ok(None);
        };
        self.put_opt(&ROOT, &destination_key(system), None);
        Ok(Some(RemovedMapDestination {
            epoch: self.id.epoch,
            system,
            added_at,
        }))
    }

    /// Puts back the map-wide destination that `removed` took off. If it is
    /// listed again or its system is a home now, nothing is written (spec
    /// #614, L10). Refused with [`EditError::OtherEpoch`] in another epoch.
    pub fn undo_remove_map_destination(
        &mut self,
        removed: &RemovedMapDestination,
    ) -> Result<(), EditError> {
        if removed.epoch != self.id.epoch {
            return Err(EditError::OtherEpoch);
        }
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        if state.is_home(removed.system) {
            return Ok(());
        }
        self.add_map_destination(removed.system, removed.added_at)
    }

    /// Adds `system` to the map, or updates its label, notes and pin.
    /// `added_at` is written only when the system is first added.
    pub fn put_system(&mut self, system: &System) -> Result<(), EditError> {
        let systems = self.collection(SYSTEMS)?;
        let key = |field: &str| format!("{}/{field}", system.id);
        self.put_once(&systems, &key("added_at"), system.added_at.0);
        self.put_opt(&systems, &key("label"), system.label.as_deref());
        self.put_opt(&systems, &key("notes"), system.notes.as_deref());
        self.put_flag(&systems, &key("pinned"), system.pinned);
        Ok(())
    }

    /// Adds `system` to the map with `at` as its `added_at`, or restores it
    /// if it is removed (ADR 0011): the mark is cleared and the system comes
    /// back with its label, notes, pin and signatures. Its removed
    /// connections stay removed. A system already on the map and not
    /// removed is left alone, and nothing is written.
    pub fn add_system(&mut self, system: SystemId, at: Timestamp) -> Result<(), EditError> {
        let systems = self.collection(SYSTEMS)?;
        self.put_once(&systems, &format!("{system}/added_at"), at.0);
        self.restore(&systems, system);
        Ok(())
    }

    /// Runs `edit` on the map with `system` [added](MapDocument::add_system)
    /// first, in the same commit. If `edit` writes nothing, `system` isn't
    /// added either. `edit` must not commit part of what it writes, as
    /// [`MapDocument::heads`] would.
    pub fn adding<T>(
        &mut self,
        system: SystemId,
        at: Timestamp,
        edit: impl FnOnce(&mut Self) -> Result<T, EditError>,
    ) -> Result<T, EditError> {
        // Commits, so that nothing written earlier is taken back below.
        self.heads();
        self.add_system(system, at)?;
        let added = self.doc.pending_ops();
        let edited = edit(self);
        if self.doc.pending_ops() == added {
            self.doc.rollback();
        }
        edited
    }

    /// Pins or unpins a system that's on the map.
    pub fn set_pinned(&mut self, system: SystemId, pinned: bool) -> Result<(), EditError> {
        let systems = self.require_system(system)?;
        self.put_flag(&systems, &format!("{system}/pinned"), pinned);
        Ok(())
    }

    /// Unpins `system`, which must be on the map, returning what
    /// [`MapDocument::undo_unpin`] needs to pin it back.
    pub fn unpin(&mut self, system: SystemId) -> Result<Unpinned, EditError> {
        self.set_pinned(system, false)?;
        Ok(Unpinned {
            epoch: self.id.epoch,
            system,
        })
    }

    /// Pins back the system `unpinned` took the pin off, if it is still on
    /// the map, not removed and unpinned: a pin or removal written since is
    /// left as it is, and then nothing is written (ADR 0016 rule 13).
    /// Refused with [`EditError::OtherEpoch`] in another epoch.
    pub fn undo_unpin(&mut self, unpinned: &Unpinned) -> Result<(), EditError> {
        if unpinned.epoch != self.id.epoch {
            return Err(EditError::OtherEpoch);
        }
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        match state.systems.get(&unpinned.system) {
            Some(s) if !s.pinned && s.removed_at.is_none() => {
                self.set_pinned(unpinned.system, true)
            }
            _ => Ok(()),
        }
    }

    /// Adds the connection between `a` and `b`, which must both be on the map.
    ///
    /// The connection's ID doesn't depend on direction, so adding it again,
    /// from either end or by another member concurrently, gives one connection.
    /// If it already exists nothing changes: `first_seen` is written once (see
    /// [`MapDocument::set_first_seen`] to override it).
    ///
    /// If it is removed (ADR 0011) it is restored as a new hole: the mark is
    /// cleared, `first_seen` is set, and its wormholes and its EOL, mass and
    /// collapsed reports are cleared. Its ends' marks are left alone.
    pub fn add_connection(
        &mut self,
        a: SystemId,
        b: SystemId,
        first_seen: Timestamp,
    ) -> Result<ConnectionId, EditError> {
        let id = ConnectionId::new(a, b).map_err(EditError::SelfConnection)?;
        self.add_connection_by_id(id, first_seen)
    }

    /// Adds the connection `id` to the map, bare or signature-keyed (ADR
    /// 0010), as [`MapDocument::add_connection`] does. Both its systems must
    /// already be on the map. A signature-keyed connection is its own
    /// connection: it never merges with its pair's bare one or with one
    /// founded on a different signature.
    pub fn add_connection_by_id(
        &mut self,
        id: ConnectionId,
        first_seen: Timestamp,
    ) -> Result<ConnectionId, EditError> {
        self.require_system(id.low())?;
        self.require_system(id.high())?;
        let connections = self.collection(CONNECTIONS)?;
        let key = |field: &str| format!("{id}/{field}");
        if self.restore(&connections, id) {
            self.start_afresh(&connections, id, first_seen);
        } else {
            self.put_once(&connections, &key("first_seen"), first_seen.0);
        }
        Ok(id)
    }

    /// Makes connection `id` a new hole, first seen at `first_seen`: every
    /// other field but its mark is cleared.
    fn start_afresh(&mut self, connections: &ObjId, id: ConnectionId, first_seen: Timestamp) {
        self.put_if_changed(connections, &format!("{id}/first_seen"), first_seen.0);
        for field in CLEARED_ON_READD {
            self.put_opt(connections, &format!("{id}/{field}"), None);
        }
    }

    /// Test fixture: writes the sig and hole type on `system`'s side of a
    /// connection as given, as a merge of members' edits could leave them.
    /// It skips the claim rules (a matching signature, conflicts, merged
    /// twins: ADR 0010), so nothing outside tests may call it: claim with
    /// [`MapDocument::claim_signature`] and set the type with
    /// [`MapDocument::set_hole_type`]. Built only with the `fixtures`
    /// feature (#115).
    #[cfg(feature = "fixtures")]
    pub fn force_wormhole(
        &mut self,
        id: ConnectionId,
        system: SystemId,
        wormhole: &Wormhole,
    ) -> Result<(), EditError> {
        let connections = self.require_connection(id)?;
        let side = side_of(id, system)?;
        let sig = wormhole.sig_id.as_ref().map(SigId::as_str);
        let hole = wormhole.hole_type.as_ref().map(HoleType::as_str);
        self.put_opt(&connections, &format!("{id}/{side}_sig"), sig);
        self.put_opt(&connections, &format!("{id}/{side}_hole"), hole);
        Ok(())
    }

    /// Sets the hole type seen on the wormhole on `system`'s side of
    /// connection `id`; `None` clears it. The sig there is left alone: it
    /// changes only by claiming ([`MapDocument::claim_signature`]). Written
    /// to both entries of a hole the view merges (ADR 0010), so they keep
    /// showing one type.
    pub fn set_hole_type(
        &mut self,
        id: ConnectionId,
        system: SystemId,
        hole_type: Option<&HoleType>,
    ) -> Result<(), EditError> {
        let connections = self.require_connection(id)?;
        side_of(id, system)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let hole = hole_type.map(HoleType::as_str);
        for id in with_merged_twin(&state, id) {
            let side = side_of(id, system)?;
            self.put_opt(&connections, &format!("{id}/{side}_hole"), hole);
        }
        Ok(())
    }

    /// Sets the size a member says connection `id`'s wormhole pair is, by
    /// hand (#256); `None` clears it. Last writer wins; it counts only
    /// while the hole types give no size. Written to both entries of a hole
    /// the view merges (ADR 0010), as [`MapDocument::set_hole_type`] is.
    pub fn set_connection_size(
        &mut self,
        id: ConnectionId,
        size: Option<Size>,
    ) -> Result<(), EditError> {
        let connections = self.require_connection(id)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let size = size.map(Size::short_name);
        for id in with_merged_twin(&state, id) {
            self.put_opt(&connections, &format!("{id}/size"), size);
        }
        Ok(())
    }

    /// Overrides when a connection was first seen.
    pub fn set_first_seen(&mut self, id: ConnectionId, at: Timestamp) -> Result<(), EditError> {
        let connections = self.require_connection(id)?;
        self.put_if_changed(&connections, &format!("{id}/first_seen"), at.0);
        Ok(())
    }

    /// Records that this member saw the connection at end-of-life `stage` at
    /// `at`. It replaces any EOL report, whatever its stage (ADR 0012).
    pub fn report_eol(
        &mut self,
        id: ConnectionId,
        stage: EolStage,
        at: Timestamp,
    ) -> Result<(), EditError> {
        let connections = self.require_connection(id)?;
        let report = encode_report(Some(eol_byte(stage)), at, &self.actor_id());
        self.put_if_changed(&connections, &format!("{id}/eol"), report);
        Ok(())
    }

    /// Clears the connection's EOL report, whoever made it (ADR 0004), so
    /// its life estimate comes from its hole type alone again. Cleared on
    /// both entries of a hole the view merges (ADR 0010), as the merged
    /// connection takes the newer of their reports, and on a removed entry
    /// that would merge with it again once its removal is undone. A report made
    /// concurrently survives the clear. Not undoable: report EOL again.
    ///
    /// A signature claimed at either end keeps the report it carried into
    /// the connection when claimed; that copy is cleared too, so un-claiming
    /// or claiming it again doesn't bring the report back. A signature a
    /// removed entry has stored as claimed keeps a report made since that
    /// went off the map, and so does one pasted again since, a new sighting: it
    /// is the report of an unknown system. A claim made concurrently with the
    /// clear may keep its signature's copy.
    pub fn clear_eol(&mut self, id: ConnectionId) -> Result<(), EditError> {
        self.clear_report(id, ReportField::Eol)
    }

    /// Records that this member saw the connection's mass at `mass` at `at`.
    /// It replaces any mass report. Returns what it wrote, for
    /// [`MapDocument::undo_report`].
    pub fn report_mass(
        &mut self,
        id: ConnectionId,
        mass: MassState,
        at: Timestamp,
    ) -> Result<Option<ReportWritten>, EditError> {
        let connections = self.require_connection(id)?;
        let report = encode_report(Some(mass_byte(mass)), at, &self.actor_id());
        Ok(self.put_report(&connections, &format!("{id}/mass"), report))
    }

    /// Clears the connection's mass report, whoever made it, everywhere
    /// [`MapDocument::clear_eol`] clears an EOL report: on both entries of a
    /// merged hole, on a removed twin, and on the copy a claimed signature
    /// keeps. A report made concurrently survives the clear.
    pub fn clear_mass(&mut self, id: ConnectionId) -> Result<(), EditError> {
        self.clear_report(id, ReportField::Mass)
    }

    /// Marks the connection collapsed, as seen by this member at `at`.
    ///
    /// Written once: marking an already collapsed connection changes nothing
    /// and returns `None`. The connection stays on the map; only a re-base
    /// prunes it (ADR 0002). Its size and reports are hidden, not cleared,
    /// so [`MapDocument::undo_report`] with what it returns brings them back.
    pub fn mark_collapsed(
        &mut self,
        id: ConnectionId,
        at: Timestamp,
    ) -> Result<Option<ReportWritten>, EditError> {
        let connections = self.require_connection(id)?;
        let key = format!("{id}/collapsed");
        if self.reader().scalar(&connections, &key).is_some() {
            return Ok(None);
        }
        let report = encode_report(None, at, &self.actor_id());
        Ok(self.put_report(&connections, &key, report))
    }

    /// Test fixture: marks a system on the map removed at `at` (ADR 0011), as
    /// versions before ADR 0024 did. It stays in the document, off the map,
    /// until it is added again. Nothing outside tests may call it: a removal
    /// takes only connections. Built only with the `fixtures` feature (#115).
    #[cfg(feature = "fixtures")]
    pub fn mark_system_removed(&mut self, id: SystemId, at: Timestamp) -> Result<(), EditError> {
        let systems = self.require_system(id)?;
        self.put_if_changed(&systems, &removed_at_key(id), at.0);
        self.create_restore_counter(&systems, id);
        Ok(())
    }

    /// Marks a connection on the map removed at `at` (ADR 0011). It keeps
    /// its fields, so it claims its signatures again once it is on the map
    /// again ([`holds_claim`]).
    pub fn mark_connection_removed(
        &mut self,
        id: ConnectionId,
        at: Timestamp,
    ) -> Result<(), EditError> {
        let connections = self.require_connection(id)?;
        self.put_if_changed(&connections, &removed_at_key(id), at.0);
        self.create_restore_counter(&connections, id);
        Ok(())
    }

    /// Writes a removal (ADR 0011): marks each system and connection in
    /// `removal` removed at `at`, and deletes each of its signatures the map
    /// has. Checks every system and connection first, so a removal naming one
    /// that isn't on the map writes nothing.
    ///
    /// Returns what it wrote, for undo: the op of each mark and a copy of
    /// each deleted signature.
    pub fn remove(&mut self, removal: &Removal, at: Timestamp) -> Result<Removed, EditError> {
        let mut systems = None;
        for &id in &removal.systems {
            systems = Some(self.require_system(id)?);
        }
        let mut connections = None;
        for &id in &removal.connections {
            connections = Some(self.require_connection(id)?);
        }
        let mut current = self.state().map_err(|_| EditError::NotInitialised)?;

        let mut marks = Vec::new();
        let mut mark = |this: &mut Self, obj: &ObjId, key: String, target: Marked| {
            this.put(obj, &key, at.0);
            let (_, op) = this
                .reader()
                .get(obj, &key)
                .expect("a value just written can be read");
            marks.push(Mark {
                target,
                op: MarkOp(op),
            });
        };
        if let Some(obj) = &systems {
            for &id in &removal.systems {
                mark(self, obj, removed_at_key(id), Marked::System(id));
                self.create_restore_counter(obj, id);
            }
        }
        if let Some(obj) = &connections {
            for &id in &removal.connections {
                mark(self, obj, removed_at_key(id), Marked::Connection(id));
                self.create_restore_counter(obj, id);
            }
        }
        let mut signatures = Vec::new();
        for key in &removal.signatures {
            if let Some(signature) = current.signatures.remove(key) {
                self.remove_signature(key)?;
                signatures.push(signature);
            }
        }
        Ok(Removed {
            epoch: self.id.epoch,
            marks,
            signatures,
            at,
            old_hole: Vec::new(),
            new_hole: None,
            after: None,
            cleared_claims: Vec::new(),
            written_claims: Vec::new(),
            replaced_eol: Vec::new(),
            added: Vec::new(),
            added_systems: Vec::new(),
        })
    }

    /// Corrects founding signature `key` (spec #100 §8), in this one edit: a
    /// cascade removal from the connection founded on it (and its merged
    /// twin) that keeps the signature, worked out by [`repoint_cascade`].
    /// That hole gives the signature up, so it can stand for an unknown
    /// system again later (#597).
    ///
    /// - [`Repoint::To`] then names `target` as where it leads: claimed onto
    ///   `onto`, which must be one of the open ends "Leads to" offers
    ///   ([`EditError::NotOpen`] otherwise), or with `onto` `None` written
    ///   as a new hole founded on it ([`MapDocument::name_unknown_system`]).
    ///   Re-pointing it to the system it already leads to writes nothing.
    /// - [`Repoint::Unknown`] names nothing, so its unknown system comes
    ///   back. Every connection off the map with the signature stored as
    ///   claimed gives it up too, so none claims it if it comes back.
    ///
    /// Returns what was written, for [`MapDocument::undo_removal`]. The
    /// cascade's refusal ([`CascadeError::NotClaimed`] if no connection on the
    /// map is founded on `key`) writes nothing.
    pub fn repoint_founding(
        &mut self,
        key: &SignatureKey,
        repoint: Repoint,
        at: Timestamp,
    ) -> Result<Result<Removed, CascadeError>, EditError> {
        self.require_signature(key)?;
        let target = match repoint {
            Repoint::Unknown => None,
            Repoint::To { target, .. } => Some(target),
        };
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        check_lead_to(&state, key, target)?;
        let cascade = match repoint_cascade(&state, key, target) {
            Ok(cascade) => cascade,
            Err(refused) => return Ok(Err(refused)),
        };
        let unchanged = Removed {
            epoch: self.id.epoch,
            marks: Vec::new(),
            signatures: Vec::new(),
            at,
            old_hole: Vec::new(),
            new_hole: None,
            after: None,
            cleared_claims: Vec::new(),
            written_claims: Vec::new(),
            replaced_eol: Vec::new(),
            added: Vec::new(),
            added_systems: Vec::new(),
        };
        if let Some(target) = target
            && cascade
                .starts
                .iter()
                .any(|s| s.low() == target || s.high() == target)
        {
            return Ok(Ok(unchanged));
        }
        if let Repoint::To {
            target,
            onto: Some(id),
        } = repoint
        {
            let listed = |o: &ConnectionId| same_connection(&state, o, &id);
            if !open_connections(&state, key.system_id, target)
                .iter()
                .any(listed)
            {
                return Err(EditError::NotOpen {
                    connection: id,
                    system: key.system_id,
                });
            }
        }
        let removal = Removal {
            systems: cascade.systems,
            connections: cascade.connections,
            signatures: Default::default(),
        };
        let mut removed = self.remove_dismissing(&cascade.starts, &removal, at)?;
        removed.old_hole = cascade.starts.iter().copied().collect();
        self.give_up_claims(&mut removed, &state, cascade.starts, key)?;
        match repoint {
            Repoint::Unknown => {
                // Left there by a removal, or by a re-point of an earlier
                // version.
                let off_map: Vec<ConnectionId> = state
                    .connections
                    .values()
                    .filter(|c| !is_on_map(&state, c) && stores_claim(&state, c, key))
                    .map(|c| c.id)
                    .collect();
                self.give_up_claims(&mut removed, &state, off_map, key)?;
            }
            Repoint::To { onto: Some(id), .. } => {
                let signatures = self.require_signature(key)?;
                for hole in self.claimable_side(id, key.system_id)? {
                    self.write_claim(hole, key, &signatures)?;
                    removed.written_claims.push((hole, *key));
                    let was = state.connections.get(&hole).and_then(|c| c.eol.clone());
                    self.note_replaced_eol(&mut removed, hole, was)?;
                }
            }
            Repoint::To { target, onto: None } => {
                let system_was = match state.systems.get(&target) {
                    None => Some(AddedFrom::Absent),
                    Some(s) => s.removed_at.map(AddedFrom::Removed),
                };
                let new = ConnectionId::founded(key.system_id, target, *key)
                    .expect("check_lead_to refuses the signature's own system");
                // The EOL report of a hole on the map that the claim may
                // replace, for undo to put back.
                let mut eol_before_claim = None;
                let connection_was = match state.connections.get(&new) {
                    None => Some((AddedFrom::Absent, None)),
                    Some(c) => match c.removed_at {
                        Some(mark) => {
                            Some((AddedFrom::Removed(mark), Some(self.connection_fields(new)?)))
                        }
                        // Unmarked, so off the map only by a removed end: like
                        // one on it, it stays, and gives up only the claim.
                        None => {
                            if c.wormhole_in(key.system_id).and_then(|w| w.sig_id)
                                != Some(key.sig_id)
                            {
                                removed.written_claims.push((new, *key));
                                eol_before_claim = c.eol.clone();
                            }
                            None
                        }
                    },
                };
                let id = self.name_unknown_system(key, target, at)?;
                self.note_replaced_eol(&mut removed, new, eol_before_claim)?;
                let after = self.heads();
                removed.new_hole = Some(id);
                if let Some((was, fields)) = connection_was {
                    removed.added.push(AddedConnection {
                        connection: id,
                        was,
                        fields,
                        after: after.clone(),
                    });
                }
                if let Some(was) = system_was {
                    removed.added_systems.push(AddedSystem {
                        system: target,
                        was,
                        after,
                    });
                }
            }
        }
        removed.after = Some(self.heads());
        Ok(Ok(removed))
    }

    /// Switches the founding signature of connection `id`'s end in `system`
    /// to `to`, another signature there, or with `None` to none (#397), in
    /// this one edit. The signature is part of the ID (ADR 0010), so the
    /// connection is replaced: the old one (and its merged twin) is marked
    /// removed and gives up its claims, so the old signature's unknown
    /// system comes back, and a new one takes its place between the same
    /// two systems. Nothing beyond it is touched.
    ///
    /// - With `to`, the new one is founded on it, and everything on it is
    ///   what was seen on that signature
    ///   ([`MapDocument::name_unknown_system`]).
    /// - With `None`, it is the pair's bare connection, first seen `at`. A
    ///   bare one that is one hole with the old is started afresh; any
    ///   other is another hole, and stays as it is.
    ///
    /// Either way the far end's signature moves to the new connection with
    /// the hole type seen on it, and nothing else of the old one does.
    ///
    /// Returns the connection that took its place and what was written, for
    /// [`MapDocument::undo_removal`]: `None` if `to` is the signature it
    /// has, as nothing is written then. Refused if that end holds no
    /// founding signature ([`EditError::NotFounding`]), and for a `to` a
    /// connection claims ([`EditError::AlreadyClaimed`]).
    pub fn switch_founding(
        &mut self,
        id: ConnectionId,
        system: SystemId,
        to: Option<SigId>,
        at: Timestamp,
    ) -> Result<(ConnectionId, Option<Removed>), EditError> {
        self.require_connection(id)?;
        side_of(id, system)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        if !is_on_map(&state, &state.connections[&id]) {
            return Err(EditError::UnknownConnection(id));
        }
        let Some(founded) = founded_in(&state, id, system) else {
            return Err(EditError::NotFounding {
                connection: id,
                system,
            });
        };
        let old_key = founded
            .founding_signature()
            .expect("founded_in finds a signature-keyed entry");
        let to = to.map(|sig_id| SignatureKey {
            system_id: system,
            sig_id,
        });
        if to.as_ref() == Some(old_key) {
            return Ok((founded, None));
        }
        let far = if founded.low() == system {
            founded.high()
        } else {
            founded.low()
        };
        let bare = ConnectionId::new(system, far).map_err(EditError::SelfConnection)?;
        let new = match &to {
            Some(key) => {
                self.require_signature(key)?;
                let new = ConnectionId::founded(system, far, *key)
                    .expect("two different systems, and the signature is in one of them");
                let on_map = |c: &&Connection| c.id == new && c.removed_at.is_none();
                if let Some(c) = state
                    .connections
                    .values()
                    .find(|c| holds_claim(&state, c, key) || on_map(c))
                {
                    return Err(EditError::AlreadyClaimed {
                        signature: *key,
                        by: c.id,
                    });
                }
                new
            }
            None => bare,
        };
        let holes = with_merged_twin(&state, founded);
        let far_sig = holes.iter().find_map(|h| {
            let sig_id = state.connections[h].wormhole_in(far)?.sig_id?;
            Some(SignatureKey {
                system_id: far,
                sig_id,
            })
        });

        // The old hole goes, with its claims. A bare twin that is to be
        // the new connection stays on the map.
        let gone: BTreeSet<ConnectionId> = holes.iter().copied().filter(|h| *h != new).collect();
        let removal = Removal {
            connections: gone.clone(),
            ..Removal::default()
        };
        let mut removed = self.remove_dismissing(&gone, &removal, at)?;
        removed.old_hole = gone.iter().copied().collect();
        let connections = self.collection(CONNECTIONS)?;
        for &h in &gone {
            for end in [h.low(), h.high()] {
                let held = state.connections[&h]
                    .wormhole_in(end)
                    .and_then(|w| w.sig_id);
                if let Some(sig_id) = held {
                    let key = SignatureKey {
                        system_id: end,
                        sig_id,
                    };
                    self.give_up_claims(&mut removed, &state, [h], &key)?;
                }
            }
        }

        let (was, fields) = match state.connections.get(&new) {
            None => (AddedFrom::Absent, None),
            Some(c) => {
                let was = match c.removed_at {
                    Some(mark) => AddedFrom::Removed(mark),
                    None if holes.contains(&new) => AddedFrom::OnMap,
                    // The pair's bare connection is another hole.
                    None => {
                        removed.after = Some(self.heads());
                        return Ok((new, Some(removed)));
                    }
                };
                (was, Some(self.connection_fields(new)?))
            }
        };
        match &to {
            Some(key) => {
                self.name_unknown_system(key, far, at)?;
            }
            None if was == AddedFrom::OnMap => self.start_afresh(&connections, new, at),
            None => {
                self.add_connection_by_id(new, at)?;
            }
        }
        if let Some(key) = far_sig {
            let side = side_of(new, far)?;
            let hole = state
                .signatures
                .get(&key)
                .and_then(|s| s.hole_type.as_ref())
                .map(HoleType::as_str);
            self.put_opt(
                &connections,
                &format!("{new}/{side}_sig"),
                Some(key.sig_id.as_str()),
            );
            self.put_opt(&connections, &format!("{new}/{side}_hole"), hole);
        }
        let after = self.heads();
        removed.new_hole = Some(new);
        removed.after = Some(after.clone());
        removed.added.push(AddedConnection {
            connection: new,
            was,
            fields,
            after,
        });
        Ok((new, Some(removed)))
    }

    /// Fixes conflicting claim `key` (spec #100 §9.5), in this one edit,
    /// keeping the claim of `keep` (either entry of a hole the view
    /// merges), or with `None` none of them ("Neither (unknown)"). Every
    /// other claimant gives the sig up as if re-pointed by hand: its
    /// end, on both entries of a merged hole, has the sig cleared (§6.4),
    /// and one founded on `key` also gets the cascade removal that keeps the
    /// signature ([`conflict_cascade`]). With `None`, the unknown system
    /// comes back (§8.2).
    ///
    /// Returns what was written, for [`MapDocument::undo_removal`]: with no
    /// founding loser it has no marks, as there is nothing to undo but plain
    /// edits. Refused with [`EditError::NotAClaimant`] if `keep` doesn't
    /// claim `key`; a refused cascade writes nothing.
    pub fn resolve_conflict(
        &mut self,
        key: &SignatureKey,
        keep: Option<ConnectionId>,
        at: Timestamp,
    ) -> Result<Result<Removed, CascadeError>, EditError> {
        self.require_signature(key)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let Some(losers) = conflict_losers(&state, key, keep) else {
            return Err(EditError::NotAClaimant {
                signature: *key,
                connection: keep.expect("only a kept one can be missing"),
            });
        };
        let mut removed = match conflict_cascade(&state, key, keep) {
            Ok(cascade) => {
                let removal = Removal {
                    systems: cascade.systems,
                    connections: cascade.connections,
                    signatures: Default::default(),
                };
                let mut removed = self.remove_dismissing(&cascade.starts, &removal, at)?;
                removed.old_hole = cascade.starts.into_iter().collect();
                removed
            }
            Err(CascadeError::NotClaimed { .. }) => Removed {
                epoch: self.id.epoch,
                marks: Vec::new(),
                signatures: Vec::new(),
                at,
                old_hole: Vec::new(),
                new_hole: None,
                after: None,
                cleared_claims: Vec::new(),
                written_claims: Vec::new(),
                replaced_eol: Vec::new(),
                added: Vec::new(),
                added_systems: Vec::new(),
            },
            Err(refused) => return Ok(Err(refused)),
        };
        let losers = with_merged_twins(&state, losers);
        self.give_up_claims(&mut removed, &state, losers, key)?;
        removed.after = Some(self.heads());
        Ok(Ok(removed))
    }

    /// Undoes a Seen in game report (#336): the mass report or collapsed
    /// mark `written` goes, and the older report it replaced comes back,
    /// only if the field still holds exactly what the report wrote (rule
    /// 13). A report written over it since, here or by a peer, stays and
    /// nothing is written. A record from another epoch is refused with
    /// [`EditError::OtherEpoch`].
    pub fn undo_report(&mut self, written: &ReportWritten) -> Result<(), EditError> {
        if written.epoch != self.id.epoch {
            return Err(EditError::OtherEpoch);
        }
        let held = self
            .doc
            .get_all(&written.obj, written.key.as_str())
            .expect("reading an existing map can't fail");
        let [(_, op)] = held.as_slice() else {
            return Ok(());
        };
        if *op != written.op {
            return Ok(());
        }
        match &written.was {
            Some(was) => self.put(&written.obj, &written.key, was.clone()),
            None => self
                .doc
                .delete(&written.obj, written.key.as_str())
                .expect("deleting from an existing map can't fail"),
        }
        Ok(())
    }

    /// Undoes what [`MapDocument::remove`] wrote (#84 §7), as far as nothing
    /// written since stands in the way:
    ///
    /// - a mark is cleared only if its key holds exactly the op that wrote
    ///   it, and nothing else. Op IDs are compared, not times, so a re-add,
    ///   a jump or another member's removal since stands, and so does a key
    ///   holding a conflict;
    /// - a deleted signature is written back only if it is still absent;
    /// - the rest of a re-point is undone only if this cleared the mark on
    ///   its old hole: if another op holds that too, all it wrote stays. The
    ///   old hole's mark is left alone if the new hole's has been written
    ///   since, as its signature has been re-pointed again, maybe back
    ///   onto the same hole, or the hole removed (#569), and if another
    ///   connection has claimed that signature since (#572). Choosing
    ///   "Unknown", switching a founding signature and fixing a conflicting
    ///   claim that a founding claimant loses follow the same rule;
    /// - a claim the edit cleared goes back only where the end is still
    ///   empty and no other connection has claimed the signature since, and
    ///   not onto a connection that stays removed by the edit, went off
    ///   the map since, or was off it then and has come back since;
    /// - a connection a re-point added is marked removed and gives up every
    ///   claim it holds; one it brought back from removed is instead put
    ///   back as it was, field by field, where nothing changed it since;
    /// - a system a re-point put on the map (#114) is marked removed again,
    ///   with the mark it had if it was removed before, only if it is still
    ///   on the map, isn't a home, and is unused since the re-point: no new
    ///   connection on the map, the same end in it of the new hole, no
    ///   signature in it added, changed or deleted, and the same label, notes
    ///   and pin. What it had from before it was removed isn't a use, and
    ///   neither is what this undo restores. A connection added or changed
    ///   since is a use even if it is on the map only once this undo brings its
    ///   far end back.
    ///
    /// What is skipped is skipped silently. A record from another epoch is
    /// refused with [`EditError::OtherEpoch`] and nothing is written.
    pub fn undo_removal(&mut self, removed: &Removed) -> Result<(), EditError> {
        if removed.epoch != self.id.epoch {
            return Err(EditError::OtherEpoch);
        }
        let systems = self.collection(SYSTEMS)?;
        let connections = self.collection(CONNECTIONS)?;
        // What a system the removal added is judged on: the map before this
        // undo writes anything, so nothing it restores counts as a use.
        let before = self.state().map_err(|_| EditError::NotInitialised)?;
        // Whether a re-point's old hole comes back: everything else it
        // wrote is undone only if it does (ADR 0011).
        let mut old_hole_restored = removed.old_hole.is_empty();
        // Whether the signature has moved on since, and the old hole stays
        // removed.
        let after = match &removed.after {
            Some(after) => Some(
                self.state_at(after)
                    .map_err(|_| EditError::NotInitialised)?,
            ),
            None => None,
        };
        let new_hole_marked = match (&removed.new_hole, &removed.after) {
            (Some(new), Some(after)) => self.marked_since(&connections, *new, after),
            _ => false,
        };
        let moved_on = new_hole_marked
            || removed
                .old_hole
                .iter()
                .filter_map(|id| id.founding_signature())
                .any(|key| claimed_since(after.as_ref(), &before, key));
        for mark in &removed.marks {
            if let Marked::Connection(id) = mark.target
                && moved_on
                && removed.old_hole.contains(&id)
            {
                continue;
            }
            let (obj, key) = match mark.target {
                Marked::System(id) => (&systems, removed_at_key(id)),
                Marked::Connection(id) => (&connections, removed_at_key(id)),
            };
            let held = self
                .doc
                .get_all(obj, key.as_str())
                .expect("reading an existing map can't fail");
            if let [(_, op)] = held.as_slice()
                && *op == mark.op.0
            {
                self.doc
                    .delete(obj, key.as_str())
                    .expect("deleting from an existing map can't fail");
                if let Marked::Connection(id) = mark.target
                    && removed.old_hole.contains(&id)
                {
                    old_hole_restored = true;
                }
            }
        }
        let present = self.state().map_err(|_| EditError::NotInitialised)?;
        let mut written_back = Vec::new();
        for signature in &removed.signatures {
            if !present.signatures.contains_key(&signature.key()) {
                self.upsert_signature(signature)?;
                self.put_signature_facts(signature)?;
                written_back.push(signature.key());
            }
        }
        if old_hole_restored {
            self.undo_claims_and_additions(removed, after.as_ref(), &before, &present)?;
        }
        // A signature written back carries the reports it had when removed.
        // If the connection claiming it has had one cleared since
        // (`clear_eol`, `clear_mass`), that copy goes too, or un-claiming the
        // signature later would bring the cleared report back.
        let now = self.state().map_err(|_| EditError::NotInitialised)?;
        let signatures = self.collection(SIGNATURES)?;
        for key in written_back {
            let claimants = || {
                now.connections
                    .values()
                    .filter(|c| holds_claim(&now, c, &key))
            };
            for (field, cleared) in [
                (ReportField::Eol, claimants().any(|c| c.eol.is_none())),
                (ReportField::Mass, claimants().any(|c| c.mass.is_none())),
            ] {
                if cleared {
                    let copy = format!("{}/{field}", signature_entity(&key));
                    self.put_opt(&signatures, &copy, None);
                }
            }
        }
        Ok(())
    }

    /// The part of [`MapDocument::undo_removal`] past marks and deleted
    /// signatures: claims cleared or written, and connections and systems
    /// added. `after` is the map just after the edit (`Removed::after`),
    /// `before` the map before undo wrote anything, and `present` the map
    /// once it has cleared its marks.
    fn undo_claims_and_additions(
        &mut self,
        removed: &Removed,
        after: Option<&MapState>,
        before: &MapState,
        present: &MapState,
    ) -> Result<(), EditError> {
        let systems = self.collection(SYSTEMS)?;
        let connections = self.collection(CONNECTIONS)?;
        let holds = |id: &ConnectionId, key: &SignatureKey| {
            present
                .connections
                .get(id)
                .and_then(|c| c.wormhole_in(key.system_id))
                .map(|w| w.sig_id)
        };
        // One the edit removed gets its claim back only if undo brought it
        // back. Any other does only while it is on or off the map as it was:
        // gone since, it would claim the signature once it is back, and
        // back since, it is a new hole.
        let gets_back = |id: &ConnectionId| {
            let c = &present.connections[id];
            let marked = |m: &Mark| m.target == Marked::Connection(*id);
            if removed.marks.iter().any(marked) {
                return c.removed_at.is_none();
            }
            after.is_none_or(|then| is_on_map(then, &then.connections[id]) == is_on_map(present, c))
        };
        for (id, key) in &removed.cleared_claims {
            if holds(id, key) == Some(None) && gets_back(id) && !claimed_since(after, before, key) {
                let side = side_of(*id, key.system_id)?;
                self.put(
                    &connections,
                    &format!("{id}/{side}_sig"),
                    key.sig_id.as_str(),
                );
            }
        }
        for (id, key) in &removed.written_claims {
            if holds(id, key) == Some(Some(key.sig_id)) {
                let side = side_of(*id, key.system_id)?;
                self.put_opt(&connections, &format!("{id}/{side}_sig"), None);
            }
        }
        for replaced in &removed.replaced_eol {
            let id = replaced.connection;
            let held = present.connections.get(&id).and_then(|c| c.eol.as_ref());
            if held == Some(&replaced.carried) {
                let was = &replaced.was;
                let report = encode_report(Some(eol_byte(was.value)), was.at, &was.by);
                self.put(&connections, &format!("{id}/eol"), report);
            }
        }
        // A connection the removal added is removed again, whatever was done
        // to it since, and gives up every claim it holds, its founding
        // signature as "Unknown" would (spec #100 §8.2), so it doesn't claim
        // one again if it ever comes back. What else was written on it
        // since stays. One it brought back from removed goes back as
        // it was (ADR 0011).
        for added in &removed.added {
            let id = added.connection;
            if present.connections.contains_key(&id) {
                if let Some(mark) = added.was.mark(removed.at) {
                    self.put(&connections, &removed_at_key(id), mark.0);
                    self.create_restore_counter(&connections, id);
                }
                match &added.fields {
                    None => {
                        for side in ["low", "high"] {
                            self.put_opt(&connections, &format!("{id}/{side}_sig"), None);
                        }
                    }
                    Some(fields) => self.put_back(id, fields, &added.after)?,
                }
            }
        }
        // A system it put on the map comes off again, unless it has been
        // used since, removed by someone else, or made a home (a home always
        // shows, ADR 0011).
        let added_connections: Vec<ConnectionId> =
            removed.added.iter().map(|a| a.connection).collect();
        for added in &removed.added_systems {
            let then = self.state_at(&added.after);
            let home = before
                .homes
                .as_ref()
                .is_some_and(|h| h.contains(added.system));
            let unused = !home
                && before
                    .systems
                    .get(&added.system)
                    .is_some_and(|s| s.removed_at.is_none())
                // Another member adding it again concurrently uses it, as
                // every action that adds a system does, though the mark it
                // cleared is the one the edit cleared too (#164).
                && self.restore_count(&systems, added.system, Some(&added.after))
                    == self.restore_count(&systems, added.system, None)
                && then.is_ok_and(|then| {
                    !used_since(&then, before, present, added.system, &added_connections)
                });
            if unused && let Some(mark) = added.was.mark(removed.at) {
                self.put(&systems, &removed_at_key(added.system), mark.0);
                self.create_restore_counter(&systems, added.system);
            }
        }
        Ok(())
    }

    /// Adds a signature to a system on the map, or replaces it.
    /// `created_at` is written only when the signature is first added.
    pub fn upsert_signature(&mut self, signature: &Signature) -> Result<(), EditError> {
        self.require_system(signature.system_id)?;
        let signatures = self.collection(SIGNATURES)?;
        let entity = signature_entity(&signature.key());
        let key = |field: &str| format!("{entity}/{field}");
        self.put_once(&signatures, &key("created_at"), signature.created_at.0);
        self.put_if_changed(
            &signatures,
            &key("scan_group"),
            scan_group_str(signature.scan_group),
        );
        self.put_if_changed(&signatures, &key("group"), group_str(signature.group));
        self.put_opt(&signatures, &key("name"), signature.name.as_deref());
        self.put_if_changed(
            &signatures,
            &key("signal"),
            f64::from(signature.signal_strength),
        );
        self.put_if_changed(&signatures, &key("updated_at"), signature.updated_at.0);
        Ok(())
    }

    /// Sets the kind of signature `key`, its scan group and group together,
    /// and nothing else of it, so a member's edit of its name merges beside
    /// it (spec #316 §3.4). Only a field that changes is written; the two
    /// merge separately, so two members' picks at once can mix (#350).
    pub fn set_signature_kind(
        &mut self,
        key: &SignatureKey,
        scan_group: ScanGroup,
        group: SignatureGroup,
    ) -> Result<(), EditError> {
        let signatures = self.require_signature(key)?;
        let entity = signature_entity(key);
        self.put_if_changed(
            &signatures,
            &format!("{entity}/scan_group"),
            scan_group_str(scan_group),
        );
        self.put_if_changed(&signatures, &format!("{entity}/group"), group_str(group));
        Ok(())
    }

    /// Sets the name of signature `key`, and nothing else of it. `None`
    /// clears it.
    pub fn set_signature_name(
        &mut self,
        key: &SignatureKey,
        name: Option<&str>,
    ) -> Result<(), EditError> {
        let signatures = self.require_signature(key)?;
        let field = format!("{}/name", signature_entity(key));
        self.put_opt(&signatures, &field, name);
        Ok(())
    }

    /// Sets the hole type of the wormhole signature `key` stands for, as
    /// seen before anyone jumped through it (ADR 0009). `None` clears it.
    pub fn set_signature_hole(
        &mut self,
        key: &SignatureKey,
        hole_type: Option<&HoleType>,
    ) -> Result<(), EditError> {
        let signatures = self.require_signature(key)?;
        let field = format!("{}/hole", signature_entity(key));
        self.put_opt(&signatures, &field, hole_type.map(HoleType::as_str));
        Ok(())
    }

    /// Sets the class a member says the wormhole of signature `key` leads
    /// into, by hand (#171). `None` clears it. Last writer wins, like the
    /// hole type; it counts only while the hole type gives no class.
    pub fn set_signature_class(
        &mut self,
        key: &SignatureKey,
        class: Option<TargetClass>,
    ) -> Result<(), EditError> {
        let signatures = self.require_signature(key)?;
        let field = format!("{}/class", signature_entity(key));
        let name = class.map(TargetClass::short_name);
        self.put_opt(&signatures, &field, name.as_deref());
        Ok(())
    }

    /// Sets the size a member says the wormhole of signature `key` is, by
    /// hand (#256). `None` clears it. Last writer wins, like the class; it
    /// counts only while the hole type gives no size.
    pub fn set_signature_size(
        &mut self,
        key: &SignatureKey,
        size: Option<Size>,
    ) -> Result<(), EditError> {
        let signatures = self.require_signature(key)?;
        let field = format!("{}/size", signature_entity(key));
        self.put_opt(&signatures, &field, size.map(Size::short_name));
        Ok(())
    }

    /// Records that this member saw the wormhole of signature `key` at
    /// end-of-life `stage` at `at`, as [`MapDocument::report_eol`] does for
    /// a connection.
    pub fn report_signature_eol(
        &mut self,
        key: &SignatureKey,
        stage: EolStage,
        at: Timestamp,
    ) -> Result<(), EditError> {
        let signatures = self.require_signature(key)?;
        let report = encode_report(Some(eol_byte(stage)), at, &self.actor_id());
        self.put_if_changed(
            &signatures,
            &format!("{}/eol", signature_entity(key)),
            report,
        );
        Ok(())
    }

    /// Clears the EOL report on signature `key`, as
    /// [`MapDocument::clear_eol`] does for a connection: its unknown
    /// system's estimate and expiry come from its hole type alone again.
    /// A claimed signature's report is shown on its connection, so it is
    /// refused with [`EditError::AlreadyClaimed`]: clear it there.
    pub fn clear_signature_eol(&mut self, key: &SignatureKey) -> Result<(), EditError> {
        self.clear_signature_report(key, ReportField::Eol)
    }

    /// Records that this member saw the mass of signature `key`'s wormhole
    /// at `mass` at `at`, as [`MapDocument::report_mass`] does for a
    /// connection.
    pub fn report_signature_mass(
        &mut self,
        key: &SignatureKey,
        mass: MassState,
        at: Timestamp,
    ) -> Result<Option<ReportWritten>, EditError> {
        let signatures = self.require_signature(key)?;
        let report = encode_report(Some(mass_byte(mass)), at, &self.actor_id());
        let field = format!("{}/mass", signature_entity(key));
        Ok(self.put_report(&signatures, &field, report))
    }

    /// Clears the mass report on signature `key`, as
    /// [`MapDocument::clear_signature_eol`] does its EOL report. A claimed
    /// signature's is refused with [`EditError::AlreadyClaimed`]: clear it
    /// on its connection with [`MapDocument::clear_mass`].
    pub fn clear_signature_mass(&mut self, key: &SignatureKey) -> Result<(), EditError> {
        self.clear_signature_report(key, ReportField::Mass)
    }

    /// Names `target` as the system wormhole signature `key` leads to ("Leads
    /// to", spec #100 §5.1): adds `target` if it is missing, and the
    /// connection founded on `key` (ADR 0010) with `key`'s sig claimed on its
    /// side. The signature's hole type, size and mass report carry over into
    /// fields still empty, its EOL report unless the connection has a later
    /// one (ADR 0012), and its `created_at` is the connection's first
    /// seen. `at` is when `target` is added.
    ///
    /// A removed `target` or connection is added again (ADR 0011); the
    /// connection comes back as a new hole, still first seen when the
    /// signature was. Naming a signature after its own system is refused.
    pub fn name_unknown_system(
        &mut self,
        key: &SignatureKey,
        target: SystemId,
        at: Timestamp,
    ) -> Result<ConnectionId, EditError> {
        let signatures = self.require_signature(key)?;
        require_named(key, target)?;
        let id = ConnectionId::founded(key.system_id, target, *key)
            .expect("two different systems, and the founding signature is in one of them");
        let sig = |field: &str| format!("{}/{field}", signature_entity(key));
        let created_at = match self.reader().scalar(&signatures, &sig("created_at")) {
            Some(ScalarValue::Int(t)) => Timestamp(t),
            _ => return Err(EditError::UnknownSignature(*key)),
        };
        self.add_system(target, at)?;
        self.add_connection_by_id(id, created_at)?;
        let connections = self.require_connection(id)?;
        let side = if key.system_id == id.low() {
            "low"
        } else {
            "high"
        };
        let conn = |field: &str| format!("{id}/{field}");
        self.put_if_changed(
            &connections,
            &conn(&format!("{side}_sig")),
            key.sig_id.as_str(),
        );
        for (from, to) in [
            ("hole", format!("{side}_hole")),
            ("mass", "mass".to_owned()),
            ("size", "size".to_owned()),
        ] {
            if let Some(value) = self.reader().scalar(&signatures, &sig(from)) {
                self.put_once(&connections, &conn(&to), value);
            }
        }
        self.carry_eol(&signatures, &sig("eol"), &connections, &conn("eol"));
        Ok(id)
    }

    /// Imports EVE-Scout feed entries into the map at `now` (spec #131
    /// §2.3–§6): writes [`plan_import`]'s plan for them in this one edit,
    /// and returns it. Each entry it takes becomes an imported connection
    /// (see [`crate::eve_scout`]), and a scout's newer edit is followed onto
    /// it; one shown with nothing new, or skipped, writes nothing, so
    /// importing the same copy again adds no history.
    ///
    /// `online` are the systems with an online character whose location isn't
    /// hidden from the map. They decide only which entries are added, never
    /// what one writes (D39 of #745).
    pub fn import_eve_scout(
        &mut self,
        entries: &[Entry],
        online: &BTreeSet<SystemId>,
        now: Timestamp,
    ) -> Result<ImportPlan, EditError> {
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let plan = plan_import(&state, entries, online, now);
        for action in &plan.actions {
            self.write_entry_action(&state, action)?;
        }
        for key in &plan.stale_signatures {
            self.remove_signature(key)?;
        }
        Ok(plan)
    }

    /// Writes what an import does with one entry. `state` is the map before
    /// the import.
    fn write_entry_action(
        &mut self,
        state: &MapState,
        action: &EntryAction,
    ) -> Result<(), EditError> {
        match action {
            EntryAction::Create(entry) => self.write_import(state, entry),
            // Following writes `/source` anew too, so it adopts.
            EntryAction::Follow(entry, changes) | EntryAction::Adopt(entry, changes) => {
                // As the map is now: an earlier action may have moved a
                // claim.
                let state = self.state().map_err(|_| EditError::NotInitialised)?;
                self.write_follow(&state, entry, *changes)
            }
            EntryAction::Repoint { entry, .. } => self.write_repoint(entry),
            EntryAction::ScoutEol { entry, report } => self.write_scout_eol(entry, *report),
            EntryAction::Restore(entry) => self.write_restore(state, entry),
            EntryAction::ShowAgain(entry, update) => {
                self.write_show_again(entry)?;
                match update {
                    Some(update) => self.write_entry_action(state, update),
                    None => Ok(()),
                }
            }
            EntryAction::Skip(..) => Ok(()),
        }
    }

    /// Notes that this member fetched a good copy of EVE-Scout's feed at
    /// `at` and imported it into the map (ADR 0015), so other members can
    /// skip their own fetch. Writes nothing while the import is off, or
    /// when the map already notes a fetch at `at` or later; returns
    /// whether it wrote.
    pub fn note_eve_scout_fetch(&mut self, at: Timestamp) -> Result<bool, EditError> {
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        if !import_on(&state) || state.eve_scout_fetched_at.is_some_and(|noted| noted >= at) {
            return Ok(false);
        }
        self.put(&ROOT, EVE_SCOUT_FETCHED_AT, at.0);
        Ok(true)
    }

    /// Retires the imported connections whose entry has left EVE-Scout's
    /// feed as at `now` (spec #131 §7), in this one edit: those
    /// [`plan_retirement`] picks, by the clock or by absence from `copy` (a
    /// good copy's generation time and the [`Listings`] that have noted it;
    /// `None` with no new copy). Each, earliest first, gets ADR 0011's
    /// removal ([`retirement_cascade`]) at its instant, with
    /// `/source_dismissed_at`, and the signatures it leaves in systems still
    /// on the map that only removed imports claim, as the import wrote them
    /// (#288). One an earlier retirement
    /// already took is dismissed at the mark it got. Returns the plan.
    pub fn retire_eve_scout(
        &mut self,
        hole_types: &impl HoleTypes,
        now: Timestamp,
        copy: Option<(Timestamp, &Listings)>,
    ) -> Result<Vec<Retirement>, EditError> {
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let plan = plan_retirement(&state, hole_types, now, copy);
        self.write_retirements(&plan)?;
        Ok(plan)
    }

    /// Turns the EVE-Scout import on or off for everyone on the map (spec
    /// #131 §9), as at `at`: the switch and its change time, last write
    /// wins. Turning it off also retires every live import in this one
    /// edit ([`plan_switch_off`]), and returns those retirements. Setting
    /// it to its current value writes nothing.
    pub fn set_eve_scout_import(
        &mut self,
        on: bool,
        at: Timestamp,
    ) -> Result<Vec<Retirement>, EditError> {
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        if state.eve_scout_import.on == on {
            return Ok(Vec::new());
        }
        self.put(&ROOT, EVE_SCOUT_IMPORT, on);
        self.put(&ROOT, EVE_SCOUT_IMPORT_CHANGED_AT, at.0);
        if on {
            return Ok(Vec::new());
        }
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let plan = plan_switch_off(&state, at);
        self.write_retirements(&plan)?;
        Ok(plan)
    }

    /// Writes each of `plan`'s retirements, in order: ADR 0011's removal
    /// ([`retirement_cascade`]) at its instant for one still on the map, then
    /// the deletion of the signatures it left
    /// ([`signatures_left_by_retirement`]), except for the switch's; and
    /// for one an earlier retirement already took, the marker at the mark
    /// it got. The marker is `/source_dismissed_at`, or `/source_off_at`
    /// for the switch's ([`Retire::Off`]).
    fn write_retirements(&mut self, plan: &[Retirement]) -> Result<(), EditError> {
        for retirement in plan {
            if retirement.why == Retire::Off {
                self.write_switch_off(retirement)?;
                continue;
            }
            let state = self.state().map_err(|_| EditError::NotInitialised)?;
            let Some(connection) = state.connections.get(&retirement.connection) else {
                continue;
            };
            if is_on_map(&state, connection) {
                let Ok(cascade) = retirement_cascade(&state, retirement.connection) else {
                    continue;
                };
                let removal = Removal {
                    systems: cascade.systems,
                    connections: cascade.connections,
                    signatures: Default::default(),
                };
                self.remove_dismissing(&cascade.starts, &removal, retirement.at)?;
                let state = self.state().map_err(|_| EditError::NotInitialised)?;
                for key in signatures_left_by_retirement(&state, &removal.connections) {
                    self.remove_signature(&key)?;
                }
            } else if let Some(at) = connection.removed_at {
                self.dismiss_imports(&state, [retirement.connection], at)?;
            }
        }
        Ok(())
    }

    /// Retires one live import because the switch is off (spec #131 §9.2):
    /// ADR 0011's removal from it if it is on the map, else just its mark, at
    /// the switch's change time; and `/source_off_at` on it, and on every
    /// other import the removal took, unless already marked.
    fn write_switch_off(&mut self, retirement: &Retirement) -> Result<(), EditError> {
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let Some(connection) = state.connections.get(&retirement.connection) else {
            return Ok(());
        };
        let at = retirement.at;
        let mut taken = BTreeSet::from([retirement.connection]);
        if connection.removed_at.is_some() {
            // An earlier removal in this pass took it.
        } else if is_on_map(&state, connection)
            && let Ok(cascade) = retirement_cascade(&state, retirement.connection)
        {
            taken.extend(cascade.connections.iter().copied());
            let removal = Removal {
                systems: cascade.systems,
                connections: cascade.connections,
                signatures: Default::default(),
            };
            self.remove(&removal, at)?;
        } else {
            let connections = self.collection(CONNECTIONS)?;
            self.put_if_changed(&connections, &removed_at_key(retirement.connection), at.0);
            self.create_restore_counter(&connections, retirement.connection);
        }
        let connections = self.collection(CONNECTIONS)?;
        for id in taken {
            let Some(c) = state.connections.get(&id) else {
                continue;
            };
            if entry_of(c).is_some() && c.source_off_at.is_none() && c.removed_at.is_none() {
                self.put_if_changed(&connections, &format!("{id}/source_off_at"), at.0);
            }
        }
        Ok(())
    }

    /// Restores `entry`'s imported connection, which the switch retired
    /// (spec #131 §9.3): clears its `removed_at` and `/source_off_at`, and
    /// adds again each end the switch removed (its mark equals the
    /// connection's `/source_off_at`). It claims its hub signature again if
    /// a member's "Unknown" made it give that up meanwhile (#597). `state`
    /// is the map before the import.
    fn write_restore(&mut self, state: &MapState, entry: &Entry) -> Result<(), EditError> {
        let source = source_of(entry.id);
        let hub_key = entry.hub_key();
        let Some(connection) = state.connections.values().find(|c| {
            c.source.as_deref() == Some(source.as_str())
                && c.id.founding_signature() == Some(&hub_key)
                && c.source_off_at.is_some()
        }) else {
            return Ok(());
        };
        let id = connection.id;
        for end in [id.low(), id.high()] {
            let removed = state.systems.get(&end).and_then(|s| s.removed_at);
            if removed.is_some() && removed == connection.source_off_at {
                self.add_system(end, entry.created_at)?;
            }
        }
        let connections = self.collection(CONNECTIONS)?;
        self.restore(&connections, id);
        self.put_opt(&connections, &format!("{id}/source_off_at"), None);
        self.claim_hub_signature_again(id, &hub_key)
    }

    /// Shows `entry`'s imported connection again, which has no mark of its
    /// own and is off the map by a removed end (#660): adds its removed ends
    /// again, and claims its hub signature again if a member's "Unknown"
    /// made it give that up meanwhile (#597). A signature it claims that a
    /// member deleted meanwhile is added again. Everything else on it stays.
    fn write_show_again(&mut self, entry: &Entry) -> Result<(), EditError> {
        self.add_system(entry.hub, entry.created_at)?;
        self.add_system(entry.far, entry.created_at)?;
        let id = entry.connection_id();
        self.claim_hub_signature_again(id, &entry.hub_key())?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        for key in [entry.hub_key(), entry.far_key()] {
            // A member may have corrected its far signature.
            let claimed = state.connections[&id]
                .wormhole_in(key.system_id)
                .is_some_and(|w| w.sig_id == Some(key.sig_id));
            if claimed {
                self.write_imported_signature(&state, &key, entry)?;
            }
        }
        Ok(())
    }

    /// Claims hub signature `hub_key` for imported connection `id`, founded
    /// on it, if it gave that up while it was off the map.
    fn claim_hub_signature_again(
        &mut self,
        id: ConnectionId,
        hub_key: &SignatureKey,
    ) -> Result<(), EditError> {
        let connections = self.collection(CONNECTIONS)?;
        let side = side_of(id, hub_key.system_id)?;
        self.put_if_changed(
            &connections,
            &format!("{id}/{side}_sig"),
            hub_key.sig_id.as_str(),
        );
        Ok(())
    }

    /// [`MapDocument::remove`], for a removal starting from the connections
    /// `starts`: each of them that is an imported connection also gets
    /// `/source_dismissed_at` = `at` (spec #131 §7.1), so the import won't
    /// add it again. Every removal trigger writes through here.
    pub fn remove_dismissing(
        &mut self,
        starts: &BTreeSet<ConnectionId>,
        removal: &Removal,
        at: Timestamp,
    ) -> Result<Removed, EditError> {
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let removed = self.remove(removal, at)?;
        self.dismiss_imports(&state, starts.iter().copied(), at)?;
        Ok(removed)
    }

    /// Writes `/source_dismissed_at` = `at` on each of `ids` that `state`
    /// shows to be an imported connection.
    fn dismiss_imports(
        &mut self,
        state: &MapState,
        ids: impl IntoIterator<Item = ConnectionId>,
        at: Timestamp,
    ) -> Result<(), EditError> {
        let connections = self.collection(CONNECTIONS)?;
        for id in ids {
            if state.connections.get(&id).and_then(entry_of).is_some() {
                self.put_if_changed(&connections, &format!("{id}/source_dismissed_at"), at.0);
            }
        }
        Ok(())
    }

    /// Writes `entry` as a new imported connection (spec #131 §4, §5.1):
    /// every value from the entry alone. `state` is the map before the
    /// import.
    fn write_import(&mut self, state: &MapState, entry: &Entry) -> Result<(), EditError> {
        let at = entry.created_at;
        self.add_system(entry.hub, at)?;
        self.add_system(entry.far, at)?;
        for key in [entry.hub_key(), entry.far_key()] {
            self.write_imported_signature(state, &key, entry)?;
        }
        let id = self.add_connection_by_id(entry.connection_id(), at)?;
        let connections = self.collection(CONNECTIONS)?;
        for (side, system) in [("low", id.low()), ("high", id.high())] {
            let wormhole = entry.wormhole_in(system);
            let sig = wormhole.sig_id.as_ref().map(SigId::as_str);
            self.put_opt(&connections, &format!("{id}/{side}_sig"), sig);
        }
        self.write_imported_holes(entry)?;
        self.write_source(entry)?;
        if entry.scout_eol().is_some() {
            self.write_scout_eol(entry, true)?;
        }
        Ok(())
    }

    /// Follows a scout's edit onto `entry`'s imported connection (spec #131
    /// §6.1, §6.2): rewrites only the fields `changes` names, then the
    /// markers. The far signature it replaces is removed unless something
    /// else on the map claims it. `state` is the map as it is now.
    fn write_follow(
        &mut self,
        state: &MapState,
        entry: &Entry,
        changes: Changes,
    ) -> Result<(), EditError> {
        let id = entry.connection_id();
        if changes.far_sig {
            let connection = &state.connections[&id];
            self.write_imported_signature(state, &entry.far_key(), entry)?;
            let connections = self.collection(CONNECTIONS)?;
            let side = side_of(id, entry.far)?;
            self.put_if_changed(
                &connections,
                &format!("{id}/{side}_sig"),
                entry.far_sig.as_str(),
            );
            let old = connection
                .wormhole_in(entry.far)
                .and_then(|w| w.sig_id)
                .filter(|sig| *sig != entry.far_sig)
                .map(|sig_id| SignatureKey {
                    system_id: entry.far,
                    sig_id,
                });
            if let Some(old) = old {
                let elsewhere = state
                    .connections
                    .values()
                    .any(|c| c.id != id && stores_claim(state, c, &old));
                if !elsewhere {
                    self.remove_signature(&old)?;
                }
            }
        }
        if changes.holes {
            self.write_imported_holes(entry)?;
        }
        if let Some(report) = changes.scout_eol {
            self.write_scout_eol(entry, report)?;
        }
        self.write_source(entry)
    }

    /// Follows a scout moving `entry`'s far system (spec #131 §6.3):
    /// re-points the hub signature onto a new hole at the far system, with
    /// re-point's usual removal, at the entry's `updated_at`, then writes
    /// the entry onto that hole as an import creates one. A re-point the
    /// map refuses writes nothing.
    fn write_repoint(&mut self, entry: &Entry) -> Result<(), EditError> {
        self.add_system(entry.far, entry.created_at)?;
        let target = Repoint::To {
            target: entry.far,
            onto: None,
        };
        if !matches!(
            self.repoint_founding(&entry.hub_key(), target, entry.updated_at),
            Ok(Ok(_))
        ) {
            return Ok(());
        }
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        self.write_import(&state, entry)?;
        self.set_first_seen(entry.connection_id(), entry.created_at)
    }

    /// Writes signature `key` of `entry` as an import does (spec #131
    /// §4.3): a new one as a Cosmic Signature in group Wormhole, signal
    /// 100, with the entry's times; one on the map in `state` keeps its
    /// fields, except that group Unknown becomes Wormhole.
    fn write_imported_signature(
        &mut self,
        state: &MapState,
        key: &SignatureKey,
        entry: &Entry,
    ) -> Result<(), EditError> {
        match state.signatures.get(key) {
            None => self.upsert_signature(&Signature {
                system_id: key.system_id,
                sig_id: key.sig_id,
                scan_group: ScanGroup::CosmicSignature,
                group: SignatureGroup::Wormhole,
                name: None,
                signal_strength: 100.0,
                created_at: entry.created_at,
                updated_at: entry.updated_at,
                hole_type: None,
                class: None,
                size: None,
                eol: None,
                mass: None,
            }),
            Some(sig) if sig.group == SignatureGroup::Unknown => {
                let signatures = self.collection(SIGNATURES)?;
                self.put_if_changed(
                    &signatures,
                    &format!("{}/group", signature_entity(key)),
                    group_str(SignatureGroup::Wormhole),
                );
                Ok(())
            }
            Some(_) => Ok(()),
        }
    }

    /// Writes `entry`'s hole types on its connection's ends (spec #131
    /// §4.5): `wh_type` on the side it exits from, K162 on the other.
    fn write_imported_holes(&mut self, entry: &Entry) -> Result<(), EditError> {
        let id = entry.connection_id();
        let connections = self.collection(CONNECTIONS)?;
        for (side, system) in [("low", id.low()), ("high", id.high())] {
            let wormhole = entry.wormhole_in(system);
            let hole = wormhole.hole_type.as_ref().map(HoleType::as_str);
            self.put_opt(&connections, &format!("{id}/{side}_hole"), hole);
        }
        Ok(())
    }

    /// Writes `entry`'s `/source` and its markers (spec #131 §4.2, §6.1)
    /// on its connection.
    fn write_source(&mut self, entry: &Entry) -> Result<(), EditError> {
        let id = entry.connection_id();
        let connections = self.collection(CONNECTIONS)?;
        let key = |field: &str| format!("{id}/{field}");
        self.put_if_changed(&connections, &key("source"), source_of(entry.id).as_str());
        self.put_if_changed(&connections, &key("source_updated_at"), entry.updated_at.0);
        self.put_if_changed(
            &connections,
            &key("source_in_system"),
            i64::from(entry.far.0),
        );
        self.put_if_changed(&connections, &key("source_in_sig"), entry.far_sig.as_str());
        self.put_if_changed(&connections, &key("source_wh_type"), entry.wh_type.as_str());
        self.put_if_changed(
            &connections,
            &key("source_wh_exits_outward"),
            entry.exits_outward,
        );
        Ok(())
    }

    /// Applies `entry`'s scout EOL to its imported connection (spec #131
    /// §5.2–§5.5): records its time in `/source_eol_at` and, if `report`,
    /// writes it as an EOL 4h report by EVE-Scout, on the connection only.
    fn write_scout_eol(&mut self, entry: &Entry, report: bool) -> Result<(), EditError> {
        let Some(at) = entry.scout_eol() else {
            return Ok(());
        };
        let id = entry.connection_id();
        let connections = self.require_connection(id)?;
        if report {
            let bytes = encode_report(Some(eol_byte(EolStage::Eol4h)), at, &eve_scout_actor());
            self.put_if_changed(&connections, &format!("{id}/eol"), bytes);
        }
        self.put_if_changed(&connections, &format!("{id}/source_eol_at"), at.0);
        Ok(())
    }

    /// "Leads to" (spec #100 §5): says wormhole signature `key` leads to
    /// `target`. A sig claimed later by a connection on the map is re-pointed:
    /// it is un-claimed there first (§6.4), on both entries of a hole the view
    /// merges, all in this one edit. A removed connection's claim has lapsed
    /// ([`holds_claim`]), and what it has stored stays. Then, as `choice` says,
    /// it is claimed onto a `key`-system–`target` connection on the map whose
    /// end in `key`'s system is still open ([`MapDocument::claim_signature`]),
    /// or written as a new hole ([`MapDocument::name_unknown_system`]). With
    /// several open ends and [`ConnectionChoice::Decide`], nothing is written.
    ///
    /// A founding signature is refused ([`EditError::FoundingSide`]), as is
    /// a conflicting claim, which only its fix settles
    /// ([`EditError::Conflicting`]), an Abyssal `target`
    /// ([`EditError::Abyssal`]), [`ConnectionChoice::Existing`] with a connection
    /// that isn't one of the open ends ([`EditError::NotOpen`]), and a claim
    /// onto an existing connection of a signature removed imports still claim
    /// ([`EditError::AlreadyClaimed`]).
    pub fn lead_to(
        &mut self,
        key: &SignatureKey,
        target: SystemId,
        choice: ConnectionChoice,
        at: Timestamp,
    ) -> Result<LedTo, EditError> {
        self.require_signature(key)?;
        let mut state = self.state().map_err(|_| EditError::NotInitialised)?;
        check_lead_to(&state, key, Some(target))?;
        if let Some(connection) = founded_on(&state, key) {
            return Err(EditError::FoundingSide {
                connection,
                system: key.system_id,
            });
        }
        // Where the sig is claimed now: by at most one hole on the map, which
        // gives it up (§6.4), on both entries if the view merges them
        // (§7.3). It is cleared here as it will be before the open ends are
        // looked for.
        let holes = crate::unknown::claimants(&state, key);
        let claimants: Vec<ConnectionId> = with_merged_twins(&state, holes)
            .into_iter()
            .filter(|id| {
                state.connections[id]
                    .wormhole_in(key.system_id)
                    .is_some_and(|w| w.sig_id == Some(key.sig_id))
            })
            .collect();
        for id in &claimants {
            if let Some(w) = state
                .connections
                .get_mut(id)
                .and_then(|c| c.wormhole_in_mut(key.system_id))
            {
                w.sig_id = None;
            }
        }
        let open = open_connections(&state, key.system_id, target);
        let onto = match choice {
            ConnectionChoice::Decide => match open.as_slice() {
                [] => None,
                [one] => Some(*one),
                _ => return Ok(LedTo::Choose(open)),
            },
            ConnectionChoice::Existing(id) => {
                let listed = |o: &ConnectionId| same_connection(&state, o, &id);
                if !open.iter().any(listed) {
                    return Err(EditError::NotOpen {
                        connection: id,
                        system: key.system_id,
                    });
                }
                Some(id)
            }
            ConnectionChoice::New => None,
        };
        if onto.is_some()
            && let Some(by) = state
                .connections
                .values()
                .find(|c| holds_claim(&state, c, key))
                .map(|c| c.id)
        {
            // Removed imports still claim it: nothing is written.
            return Err(EditError::AlreadyClaimed {
                signature: *key,
                by,
            });
        }
        let connections = self.collection(CONNECTIONS)?;
        for id in claimants {
            let side = side_of(id, key.system_id)?;
            self.put_opt(&connections, &format!("{id}/{side}_sig"), None);
        }
        match onto {
            Some(id) => {
                self.claim_signature(id, key)?;
                Ok(LedTo::Claimed(id))
            }
            None => self
                .name_unknown_system(key, target, at)
                .map(LedTo::Founded),
        }
    }

    /// Maps a jump through a wormhole from `from` to `to` at `at` (spec #100
    /// §4), first adding either system that isn't on the map (or restoring
    /// it), with `at` as its `added_at`.
    ///
    /// If the two are already joined by a connection on the map that isn't
    /// dead at `at` ([`dies_at`](crate::dies_at)), the jump went through it,
    /// also if it is marked collapsed: nothing is written and that connection
    /// (the bare one if there are several) is returned.
    ///
    /// Otherwise it is a new hole. It replaces the dead ones between the two,
    /// which are removed with their signatures ([`dead_removal`]). Only then,
    /// if exactly one unknown system in `from` is a [`jump_candidates`] for the
    /// jump, is that one resolved: the edit is the same as
    /// [naming](MapDocument::name_unknown_system) `to` as the system it leads
    /// to. With none or several, the plain connection is added (see
    /// [`MapDocument::add_connection`], first seen at `at`) and no signature is
    /// claimed.
    ///
    /// It depends only on the map's state and `at`, never on what is showing
    /// or on when it is written, so members whose maps are in the same state
    /// make the same edit. Returns the connection, and whether the jump went
    /// through one already on the map.
    pub fn map_jump(
        &mut self,
        from: SystemId,
        to: SystemId,
        at: Timestamp,
        data: &(impl HoleTypes + HoleSpawns + SystemClasses),
    ) -> Result<MappedJump, EditError> {
        ConnectionId::new(from, to).map_err(EditError::SelfConnection)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let dead = dead_between(&state, from, to, at, data);
        if let Some(through) = joining(&state, from, to).find(|c| !dead.contains(&c.id)) {
            return Ok(MappedJump {
                connection: through.id,
                was_connected: true,
            });
        }
        self.add_system(from, at)?;
        self.add_system(to, at)?;
        // With both ends back, as either's mark may have kept a connection off
        // the map (ADR 0011): a dead one between the two, or one that claims
        // one of the signatures.
        let mut state = self.state().map_err(|_| EditError::NotInitialised)?;
        let replaced = dead_removal(&state, from, to, at, data);
        if !replaced.connections.is_empty() {
            self.remove_dismissing(&replaced.connections, &replaced, at)?;
            state = self.state().map_err(|_| EditError::NotInitialised)?;
        }
        let connection = if let [only] = jump_candidates(&state, from, to, at, data).as_slice() {
            self.name_unknown_system(only, to, at)?
        } else {
            self.add_connection(from, to, at)?
        };
        Ok(MappedJump {
            connection,
            was_connected: false,
        })
    }

    /// Claims wormhole signature `key` for connection `id`, already on the
    /// map (spec #100 §6.2, §6.6): writes its sig into the connection's end
    /// in the signature's system, replacing any sig claimed there later.
    /// The signature's hole type, size and mass report carry over into fields
    /// still empty, its EOL report unless the connection has a later one
    /// (ADR 0012), and first seen becomes the earlier of the connection's
    /// and the signature's `created_at`.
    ///
    /// If the view shows `id` as one hole with a twin (ADR 0010), the claim
    /// is written to both, so they never split. Refused on a founding
    /// signature's side ([`EditError::FoundingSide`]), and for a sig
    /// another connection claims ([`EditError::AlreadyClaimed`]).
    pub fn claim_signature(
        &mut self,
        id: ConnectionId,
        key: &SignatureKey,
    ) -> Result<(), EditError> {
        let signatures = self.require_signature(key)?;
        let holes = self.claimable_side(id, key.system_id)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let by = state
            .connections
            .values()
            .find(|c| !holes.contains(&c.id) && holds_claim(&state, c, key))
            .map(|c| c.id);
        if let Some(by) = by {
            return Err(EditError::AlreadyClaimed {
                signature: *key,
                by,
            });
        }
        for id in holes {
            self.write_claim(id, key, &signatures)?;
        }
        Ok(())
    }

    /// Un-claims the sig claimed later at connection `id`'s end in `system`
    /// (spec #100 §6.4): a plain edit that clears only the sig, so its
    /// unknown system comes back. What the claim carried over stays. Like
    /// [`MapDocument::claim_signature`], it writes to both entries of a
    /// hole the view merges, and is refused on a founding signature's side.
    pub fn unclaim_signature(
        &mut self,
        id: ConnectionId,
        system: SystemId,
    ) -> Result<(), EditError> {
        let connections = self.collection(CONNECTIONS)?;
        for id in self.claimable_side(id, system)? {
            let side = side_of(id, system)?;
            self.put_opt(&connections, &format!("{id}/{side}_sig"), None);
        }
        Ok(())
    }

    /// The entries of the hole connection `id` is shown as (it, and its
    /// merged twin if any), when their end in `system` holds no founding
    /// signature.
    fn claimable_side(
        &self,
        id: ConnectionId,
        system: SystemId,
    ) -> Result<Vec<ConnectionId>, EditError> {
        self.require_connection(id)?;
        side_of(id, system)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        if founded_in(&state, id, system).is_some() {
            return Err(EditError::FoundingSide {
                connection: id,
                system,
            });
        }
        Ok(with_merged_twin(&state, id))
    }

    /// Clears `key` on the end of each of `ids` that has it claimed in
    /// `state`, and notes each on `removed`, so undo can put it back.
    fn give_up_claims(
        &mut self,
        removed: &mut Removed,
        state: &MapState,
        ids: impl IntoIterator<Item = ConnectionId>,
        key: &SignatureKey,
    ) -> Result<(), EditError> {
        let connections = self.collection(CONNECTIONS)?;
        for id in ids {
            let holds = state.connections[&id]
                .wormhole_in(key.system_id)
                .is_some_and(|w| w.sig_id == Some(key.sig_id));
            if holds {
                let side = side_of(id, key.system_id)?;
                self.put_opt(&connections, &format!("{id}/{side}_sig"), None);
                removed.cleared_claims.push((id, *key));
            }
        }
        Ok(())
    }

    /// Notes on `removed` that a claim it wrote replaced connection `id`'s
    /// EOL report `was` (ADR 0012), so undo can put it back.
    fn note_replaced_eol(
        &self,
        removed: &mut Removed,
        id: ConnectionId,
        was: Option<Report<EolStage>>,
    ) -> Result<(), EditError> {
        let Some(was) = was else { return Ok(()) };
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let now = state.connections.get(&id).and_then(|c| c.eol.clone());
        if let Some(carried) = now
            && carried != was
        {
            removed.replaced_eol.push(ReplacedEol {
                connection: id,
                was,
                carried,
            });
        }
        Ok(())
    }

    /// Writes claim `key` into connection `id`, with what carries over.
    fn write_claim(
        &mut self,
        id: ConnectionId,
        key: &SignatureKey,
        signatures: &ObjId,
    ) -> Result<(), EditError> {
        let connections = self.require_connection(id)?;
        let side = side_of(id, key.system_id)?;
        let sig = |field: &str| format!("{}/{field}", signature_entity(key));
        let conn = |field: &str| format!("{id}/{field}");
        self.put_if_changed(
            &connections,
            &conn(&format!("{side}_sig")),
            key.sig_id.as_str(),
        );
        for (from, to) in [
            ("hole", format!("{side}_hole")),
            ("mass", "mass".to_owned()),
            ("size", "size".to_owned()),
        ] {
            if let Some(value) = self.reader().scalar(signatures, &sig(from)) {
                self.put_once(&connections, &conn(&to), value);
            }
        }
        self.carry_eol(signatures, &sig("eol"), &connections, &conn("eol"));
        let time = |value: Option<ScalarValue>| match value {
            Some(ScalarValue::Int(t)) => Some(t),
            _ => None,
        };
        let created_at = time(self.reader().scalar(signatures, &sig("created_at")));
        let first_seen = time(self.reader().scalar(&connections, &conn("first_seen")));
        if let (Some(created_at), Some(first_seen)) = (created_at, first_seen)
            && created_at < first_seen
        {
            self.put(&connections, &conn("first_seen"), created_at);
        }
        Ok(())
    }

    /// Removes a signature. Returns whether it was on the map.
    pub fn remove_signature(&mut self, key: &SignatureKey) -> Result<bool, EditError> {
        let signatures = self.collection(SIGNATURES)?;
        let prefix = format!("{}/", signature_entity(key));
        let keys: Vec<String> = self
            .doc
            .map_range(&signatures, prefix.clone()..)
            .map(|item| item.key.into_owned())
            .take_while(|k| k.starts_with(&prefix))
            .collect();
        for k in &keys {
            self.doc
                .delete(&signatures, k.as_str())
                .expect("deleting from an existing map can't fail");
        }
        Ok(!keys.is_empty())
    }

    // ----- Reads -----

    /// The map's current state, with the homes in force.
    pub fn state(&self) -> Result<MapState, ReadError> {
        let mut state = self.reader().state(self.id.map_id)?;
        if let Some(signed) = &self.signed_homes {
            state.homes = Homes::try_from(signed.clone()).ok();
        }
        Ok(state)
    }

    /// The map as it was at `heads`, from an earlier call to
    /// [`MapDocument::heads`]. Its homes are the document's at that point.
    pub fn state_at(&self, heads: &Heads) -> Result<MapState, ReadError> {
        let heads = heads.hashes();
        if heads
            .iter()
            .any(|h| ReadDoc::get_change_by_hash(&self.doc, h).is_none())
        {
            return Err(ReadError::UnknownHeads);
        }
        Reader {
            doc: &self.doc,
            heads: Some(&heads),
        }
        .state(self.id.map_id)
    }

    // ----- Helpers -----

    fn reader(&self) -> Reader<'_> {
        Reader {
            doc: &self.doc,
            heads: None,
        }
    }

    fn require_initialised(&self) -> Result<(), EditError> {
        if self.is_initialised() {
            Ok(())
        } else {
            Err(EditError::NotInitialised)
        }
    }

    /// The collection map at `key`, once the map has arrived.
    fn collection(&self, key: &str) -> Result<ObjId, EditError> {
        self.require_initialised()?;
        self.reader().root_map(key).ok_or(EditError::NotInitialised)
    }

    /// The systems collection, after checking `system` is in it.
    fn require_system(&self, system: SystemId) -> Result<ObjId, EditError> {
        let systems = self.collection(SYSTEMS)?;
        match self
            .reader()
            .scalar(&systems, &format!("{system}/added_at"))
        {
            Some(_) => Ok(systems),
            None => Err(EditError::UnknownSystem(system)),
        }
    }

    /// The signatures collection, after checking `key` is in it.
    fn require_signature(&self, key: &SignatureKey) -> Result<ObjId, EditError> {
        let signatures = self.collection(SIGNATURES)?;
        let created_at = format!("{}/created_at", signature_entity(key));
        match self.reader().scalar(&signatures, &created_at) {
            Some(_) => Ok(signatures),
            None => Err(EditError::UnknownSignature(*key)),
        }
    }

    /// Writes what `signature` says was seen of its wormhole, as it says it:
    /// for a signature written back whole.
    fn put_signature_facts(&mut self, signature: &Signature) -> Result<(), EditError> {
        let key = signature.key();
        self.set_signature_hole(&key, signature.hole_type.as_ref())?;
        self.set_signature_class(&key, signature.class)?;
        self.set_signature_size(&key, signature.size)?;
        let signatures = self.require_signature(&key)?;
        let entity = signature_entity(&key);
        if let Some(r) = &signature.eol {
            let report = encode_report(Some(eol_byte(r.value)), r.at, &r.by);
            self.put_if_changed(&signatures, &format!("{entity}/eol"), report);
        }
        if let Some(r) = &signature.mass {
            let report = encode_report(Some(mass_byte(r.value)), r.at, &r.by);
            self.put_if_changed(&signatures, &format!("{entity}/mass"), report);
        }
        Ok(())
    }

    /// The connections collection, after checking `id` is in it.
    fn require_connection(&self, id: ConnectionId) -> Result<ObjId, EditError> {
        let connections = self.collection(CONNECTIONS)?;
        match self
            .reader()
            .scalar(&connections, &format!("{id}/first_seen"))
        {
            Some(_) => Ok(connections),
            None => Err(EditError::UnknownConnection(id)),
        }
    }

    /// Clears the mark of system or connection `id` in its collection `obj`
    /// and counts the restore, if it is removed; returns whether it was.
    fn restore(&mut self, obj: &ObjId, id: impl fmt::Display + Copy) -> bool {
        if self.reader().scalar(obj, &removed_at_key(id)).is_none() {
            return false;
        }
        self.put_opt(obj, &removed_at_key(id), None);
        let restored = restored_key(id);
        if self.reader().scalar(obj, &restored).is_some() {
            self.doc
                .increment(obj, restored, 1)
                .expect("incrementing a counter in an existing map can't fail");
        } else {
            // Marked before the counter existed. Two of these made
            // concurrently are rival values, not increments, so for
            // such an item #164 still holds once.
            self.put(obj, &restored, ScalarValue::counter(1));
        }
        true
    }

    /// Creates the `restored` counter of system or connection `id` in its
    /// collection `obj`, if it has none, for when it is marked removed: the
    /// members who add it again then increment one counter, and concurrent
    /// restores add up.
    fn create_restore_counter(&mut self, obj: &ObjId, id: impl fmt::Display) {
        self.put_once(obj, &restored_key(id), ScalarValue::counter(0));
    }

    /// How many times system or connection `id` in the collection `obj` was
    /// added again after being removed, as of `heads`, or now.
    fn restore_count(&self, obj: &ObjId, id: impl fmt::Display, heads: Option<&Heads>) -> i64 {
        let heads = heads.map(Heads::hashes);
        let reader = Reader {
            doc: &self.doc,
            heads: heads.as_deref(),
        };
        match reader.scalar(obj, &restored_key(id)) {
            Some(ScalarValue::Counter(c)) => i64::from(&c),
            _ => 0,
        }
    }

    /// Whether the mark of hole `id` has been written since the edit that
    /// pointed a signature at it, which left the document at `after`: it is
    /// removed now, or was removed and added again. The edit itself left it
    /// unmarked. One removed since whose removal was undone is as the edit
    /// left it.
    fn marked_since(&self, connections: &ObjId, id: ConnectionId, after: &Heads) -> bool {
        self.reader()
            .scalar(connections, &removed_at_key(id))
            .is_some()
            || self.restore_count(connections, id, None)
                != self.restore_count(connections, id, Some(after))
    }

    /// The fields of connection `id` that adding it again clears or
    /// overwrites, as they are now.
    fn connection_fields(&self, id: ConnectionId) -> Result<ConnectionFields, EditError> {
        let connections = self.collection(CONNECTIONS)?;
        let reader = self.reader();
        Ok(ConnectionFields(
            overwritten_on_readd()
                .filter_map(|field| {
                    let value = reader.scalar(&connections, &format!("{id}/{field}"))?;
                    Some((field, value))
                })
                .collect(),
        ))
    }

    /// Puts connection `id`, which an edit brought back from removed and
    /// left as at `after`, back as it was (ADR 0011): each field in
    /// `fields` that still holds what the edit left there, judged by value,
    /// not op. The founding side always gets back what it held: nothing if
    /// it had given the founding signature up, as a hole re-pointed off it
    /// does, else that signature. A claim on the far end written since
    /// is cleared, and the old one goes back only where no other
    /// connection, on the map or off it, holds it now; its merged twin isn't
    /// another.
    fn put_back(
        &mut self,
        id: ConnectionId,
        fields: &ConnectionFields,
        after: &Heads,
    ) -> Result<(), EditError> {
        let connections = self.collection(CONNECTIONS)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let founding_end = id.founding_signature().map(|f| f.system_id);
        let after = after.hashes();
        let then = Reader {
            doc: &self.doc,
            heads: Some(&after),
        };
        let claimed_elsewhere = |system: SystemId, value: &ScalarValue| {
            let ScalarValue::Str(sig) = value else {
                return false;
            };
            let Ok(sig_id) = SigId::parse(sig) else {
                return false;
            };
            let key = SignatureKey {
                system_id: system,
                sig_id,
            };
            state
                .connections
                .values()
                .any(|c| !same_connection(&state, &c.id, &id) && stores_claim(&state, c, &key))
        };
        let mut writes = Vec::new();
        for field in overwritten_on_readd() {
            let key = format!("{id}/{field}");
            let unchanged =
                self.reader().scalar(&connections, &key) == then.scalar(&connections, &key);
            let old = fields.0.get(field);
            // The end whose claim this field is, for a claim.
            let claim_end = match field {
                "low_sig" => Some(id.low()),
                "high_sig" => Some(id.high()),
                _ => None,
            };
            let value = match claim_end {
                Some(end) if Some(end) == founding_end => old.cloned(),
                Some(end) if unchanged => old.filter(|v| !claimed_elsewhere(end, v)).cloned(),
                Some(_) => None,
                None if unchanged => old.cloned(),
                None => continue,
            };
            writes.push((key, value));
        }
        for (key, value) in writes {
            match value {
                Some(value) => self.put_if_changed(&connections, &key, value),
                None => self.put_opt(&connections, &key, None),
            }
        }
        Ok(())
    }

    /// Clears the report in `field` of connection `id`: see
    /// [`MapDocument::clear_eol`].
    fn clear_report(&mut self, id: ConnectionId, field: ReportField) -> Result<(), EditError> {
        let connections = self.require_connection(id)?;
        let signatures = self.collection(SIGNATURES)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        let entries = with_merged_twin(&state, id)
            .into_iter()
            .chain(removed_twins(&state, id));
        for id in entries {
            self.put_opt(&connections, &format!("{id}/{field}"), None);
            let Some(connection) = state.connections.get(&id) else {
                continue;
            };
            for system in [id.low(), id.high()] {
                let claimed = connection.wormhole_in(system).and_then(|w| w.sig_id);
                let Some(sig_id) = claimed else { continue };
                let key = SignatureKey {
                    system_id: system,
                    sig_id,
                };
                let reported_at = state.signatures.get(&key).and_then(|sig| match field {
                    ReportField::Eol => sig.eol.as_ref().map(|r| r.at),
                    ReportField::Mass => sig.mass.as_ref().map(|r| r.at),
                });
                // Reported since the connection went off the map, it is the
                // signature's own.
                let carried = taken_off_at(&state, connection)
                    .is_none_or(|taken_off_at| reported_at.is_some_and(|at| at <= taken_off_at));
                if stores_claim(&state, connection, &key) && carried {
                    let copy = format!("{}/{field}", signature_entity(&key));
                    self.put_opt(&signatures, &copy, None);
                }
            }
        }
        Ok(())
    }

    /// Clears the report in `field` of signature `key`: see
    /// [`MapDocument::clear_signature_eol`].
    fn clear_signature_report(
        &mut self,
        key: &SignatureKey,
        field: ReportField,
    ) -> Result<(), EditError> {
        let signatures = self.require_signature(key)?;
        let state = self.state().map_err(|_| EditError::NotInitialised)?;
        if let Some(c) = state
            .connections
            .values()
            .find(|c| holds_claim(&state, c, key))
        {
            return Err(EditError::AlreadyClaimed {
                signature: *key,
                by: c.id,
            });
        }
        self.put_opt(
            &signatures,
            &format!("{}/{field}", signature_entity(key)),
            None,
        );
        Ok(())
    }

    /// Carries the EOL report under `from` in `from_obj` (a signature's)
    /// to `to` in `to_obj` (a connection's) when the latter has none or an
    /// earlier one (ADR 0012).
    fn carry_eol(&mut self, from_obj: &ObjId, from: &str, to_obj: &ObjId, to: &str) {
        let reader = self.reader();
        let Some(value) = reader.scalar(from_obj, from) else {
            return;
        };
        let later = match reader.scalar(to_obj, to) {
            None => true,
            Some(held) => match (decode_eol(&value), decode_eol(&held)) {
                (Some(new), Some(old)) => new.at > old.at,
                _ => false,
            },
        };
        if later {
            self.put(to_obj, to, value);
        }
    }

    /// Writes report `value` unless the key already holds exactly that, and
    /// returns what [`MapDocument::undo_report`] needs to put back what the
    /// key held.
    fn put_report(&mut self, obj: &ObjId, key: &str, value: Vec<u8>) -> Option<ReportWritten> {
        let value = ScalarValue::Bytes(value);
        let was = self.reader().scalar(obj, key);
        if was.as_ref() == Some(&value) {
            return None;
        }
        self.put(obj, key, value);
        let (_, op) = self
            .reader()
            .get(obj, key)
            .expect("a value just written can be read");
        Some(ReportWritten {
            epoch: self.id.epoch,
            obj: obj.clone(),
            key: key.to_owned(),
            op,
            was,
        })
    }

    /// Writes `value` unless the key already holds a value.
    fn put_once(&mut self, obj: &ObjId, key: &str, value: impl Into<ScalarValue>) {
        if self.reader().scalar(obj, key).is_none() {
            self.put(obj, key, value);
        }
    }

    /// Writes `value` unless the key already holds exactly that value, so
    /// repeating an edit adds nothing to the history.
    fn put_if_changed(&mut self, obj: &ObjId, key: &str, value: impl Into<ScalarValue>) {
        let value = value.into();
        if self.reader().scalar(obj, key).as_ref() != Some(&value) {
            self.put(obj, key, value);
        }
    }

    /// Writes `value`, or deletes the key for `None`.
    fn put_opt(&mut self, obj: &ObjId, key: &str, value: Option<&str>) {
        match value {
            Some(value) => self.put_if_changed(obj, key, value),
            None => {
                if self.reader().scalar(obj, key).is_some() {
                    self.doc
                        .delete(obj, key)
                        .expect("deleting from an existing map can't fail");
                }
            }
        }
    }

    /// A flag that reads as `false` when absent, so `false` is only written to
    /// clear a `true`.
    fn put_flag(&mut self, obj: &ObjId, key: &str, value: bool) {
        let current = self
            .reader()
            .scalar(obj, key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if current != value {
            self.put(obj, key, value);
        }
    }

    fn put(&mut self, obj: &ObjId, key: &str, value: impl Into<ScalarValue>) {
        self.doc
            .put(obj, key, value.into())
            .expect("writing a scalar into an existing map can't fail");
    }
}

/// Reads the map out of the document, now or at given heads.
struct Reader<'a> {
    doc: &'a AutoCommit,
    heads: Option<&'a [ChangeHash]>,
}

type Fields = BTreeMap<String, ScalarValue>;

impl Reader<'_> {
    fn get(&self, obj: &ObjId, key: &str) -> Option<(Value<'_>, ObjId)> {
        let got = match self.heads {
            None => self.doc.get(obj, key),
            Some(heads) => self.doc.get_at(obj, key, heads),
        };
        got.ok().flatten()
    }

    /// The value under `key`. For an EOL report it is the readable one
    /// with the latest report time among the values concurrent edits left
    /// there (ADR 0012), whichever of them Automerge picked.
    fn scalar(&self, obj: &ObjId, key: &str) -> Option<ScalarValue> {
        if is_eol_key(key) {
            return self.latest_eol(obj, key);
        }
        match self.get(obj, key)? {
            (Value::Scalar(s), _) => Some(s.into_owned()),
            _ => None,
        }
    }

    /// The readable EOL report under `key` that ranks latest
    /// ([`Report::cmp_latest`]).
    fn latest_eol(&self, obj: &ObjId, key: &str) -> Option<ScalarValue> {
        let all = match self.heads {
            None => self.doc.get_all(obj, key),
            Some(heads) => self.doc.get_all_at(obj, key, heads),
        };
        all.ok()?
            .into_iter()
            .filter_map(|(value, _)| match value {
                Value::Scalar(s) => Some(s.into_owned()),
                Value::Object(_) => None,
            })
            .filter_map(|value| Some((decode_eol(&value)?, value)))
            .max_by(|(a, _), (b, _)| a.cmp_latest(b))
            .map(|(_, value)| value)
    }

    fn root_map(&self, key: &str) -> Option<ObjId> {
        match self.get(&ROOT, key)? {
            (Value::Object(ObjType::Map), id) => Some(id),
            _ => None,
        }
    }

    /// Groups the `<entity>/<field>` keys of the collection `key` by entity.
    fn entities(&self, key: &str) -> Option<BTreeMap<String, Fields>> {
        let obj = self.root_map(key)?;
        Some(self.entities_in(&obj, ""))
    }

    /// Groups the `<prefix><entity>/<field>` keys of `obj` by entity.
    fn entities_in(&self, obj: &ObjId, prefix: &str) -> BTreeMap<String, Fields> {
        let range = match self.heads {
            None => self.doc.map_range(obj, prefix.to_owned()..),
            Some(heads) => self.doc.map_range_at(obj, prefix.to_owned().., heads),
        };
        let mut out: BTreeMap<String, Fields> = BTreeMap::new();
        for item in range {
            let Some(key) = item.key.strip_prefix(prefix) else {
                // Keys come in order, so the rest don't have it either.
                break;
            };
            let Some((entity, field)) = key.rsplit_once('/') else {
                continue;
            };
            let automerge::ValueRef::Scalar(value) = item.value else {
                continue;
            };
            // An EOL report is read with its rule (`scalar`), the rest as
            // the range gives them.
            let value = if is_eol_key(&item.key) {
                let Some(value) = self.scalar(obj, &item.key) else {
                    continue;
                };
                value
            } else {
                ScalarValue::from(value)
            };
            out.entry(entity.to_owned())
                .or_default()
                .insert(field.to_owned(), value);
        }
        out
    }

    fn roster(&self) -> Vec<RosterEntry> {
        let mut roster: Vec<_> = self
            .entities_in(&ROOT, ROSTER_PREFIX)
            .iter()
            .filter_map(|(entity, fields)| read_roster_entry(entity, fields))
            .collect();
        roster.sort_by(|a, b| (&a.member, a.character_id).cmp(&(&b.member, b.character_id)));
        roster
    }

    fn map_destinations(&self) -> BTreeMap<SystemId, Timestamp> {
        self.entities_in(&ROOT, DESTINATIONS_PREFIX)
            .iter()
            .filter_map(|(entity, fields)| {
                let system = SystemId(entity.parse().ok()?);
                // Written another way, such as "+30002187", it would show and
                // no edit could remove it.
                if system.to_string() != *entity {
                    return None;
                }
                Some((system, Timestamp(int(fields, DESTINATION_ADDED_AT)?)))
            })
            .collect()
    }

    fn homes(&self) -> Option<Homes> {
        let (Value::Object(ObjType::List), list) = self.get(&ROOT, HOMES)? else {
            return None;
        };
        let range = match self.heads {
            None => self.doc.list_range(&list, ..),
            Some(heads) => self.doc.list_range_at(&list, .., heads),
        };
        let homes = range
            .map(|item| match item.value {
                automerge::ValueRef::Scalar(v) => ScalarValue::from(v)
                    .as_i64()
                    .and_then(|id| u32::try_from(id).ok())
                    .map(SystemId),
                automerge::ValueRef::Object(_) => None,
            })
            .collect::<Option<Vec<_>>>()?;
        Homes::try_from(homes).ok()
    }

    fn state(&self, map_id: MapId) -> Result<MapState, ReadError> {
        let not_init = || ReadError::NotInitialised;
        let name = self
            .scalar(&ROOT, NAME)
            .and_then(|n| MapName::new(n.as_str()?.to_owned()).ok())
            .ok_or_else(not_init)?;
        let systems = self.entities(SYSTEMS).ok_or_else(not_init)?;
        let connections = self.entities(CONNECTIONS).ok_or_else(not_init)?;
        let signatures = self.entities(SIGNATURES).ok_or_else(not_init)?;
        Ok(MapState {
            meta: MapMeta { id: map_id, name },
            homes: self.homes(),
            systems: systems
                .iter()
                .filter_map(|(k, f)| read_system(k, f))
                .map(|s| (s.id, s))
                .collect(),
            connections: connections
                .iter()
                .filter_map(|(k, f)| read_connection(k, f))
                .map(|c| (c.id, c))
                .collect(),
            signatures: signatures
                .iter()
                .filter_map(|(k, f)| read_signature(k, f))
                .map(|s| (s.key(), s))
                .collect(),
            eve_scout_import: ImportSwitch {
                on: self
                    .scalar(&ROOT, EVE_SCOUT_IMPORT)
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
                changed_at: self
                    .scalar(&ROOT, EVE_SCOUT_IMPORT_CHANGED_AT)
                    .and_then(|v| v.as_i64())
                    .map(Timestamp),
            },
            eve_scout_fetched_at: self
                .scalar(&ROOT, EVE_SCOUT_FETCHED_AT)
                .and_then(|v| v.as_i64())
                .map(Timestamp),
            roster: self.roster(),
            map_destinations: self.map_destinations(),
        })
    }
}

fn int(fields: &Fields, key: &str) -> Option<i64> {
    fields.get(key)?.as_i64()
}

fn text<'f>(fields: &'f Fields, key: &str) -> Option<&'f str> {
    fields.get(key)?.as_str()
}

fn roster_key(member: &str, character_id: u64, field: &str) -> String {
    format!("{ROSTER_PREFIX}{member}/{character_id}/{field}")
}

fn destination_key(system: SystemId) -> String {
    format!("{DESTINATIONS_PREFIX}{system}/{DESTINATION_ADDED_AT}")
}

fn read_roster_entry(entity: &str, fields: &Fields) -> Option<RosterEntry> {
    let (member, character_id) = entity.rsplit_once('/')?;
    Some(RosterEntry {
        character_id: character_id.parse().ok()?,
        name: text(fields, ROSTER_NAME)?.to_owned(),
        member: member.to_owned(),
        joined_at: Timestamp(int(fields, ROSTER_JOINED_AT)?),
    })
}

fn read_system(entity: &str, fields: &Fields) -> Option<System> {
    let id = SystemId(entity.parse().ok()?);
    let mut system = System::new(id, Timestamp(int(fields, "added_at")?));
    system.label = text(fields, "label").map(str::to_owned);
    system.notes = text(fields, "notes").map(str::to_owned);
    system.pinned = fields
        .get("pinned")
        .and_then(ScalarValue::as_bool)
        .unwrap_or(false);
    system.removed_at = int(fields, REMOVED_AT).map(Timestamp);
    Some(system)
}

fn read_connection(entity: &str, fields: &Fields) -> Option<Connection> {
    let id: ConnectionId = entity.parse().ok()?;
    let wormhole = |side: &str| Wormhole {
        sig_id: text(fields, &format!("{side}_sig")).and_then(|s| SigId::parse(s).ok()),
        hole_type: text(fields, &format!("{side}_hole")).and_then(|h| HoleType::parse(h).ok()),
    };
    Some(Connection {
        id,
        low_wormhole: wormhole("low"),
        high_wormhole: wormhole("high"),
        first_seen: Timestamp(int(fields, "first_seen")?),
        eol: read_eol(fields),
        mass: read_mass(fields),
        size: text(fields, "size").and_then(Size::from_short_name),
        collapsed: read_report(fields, "collapsed"),
        removed_at: int(fields, REMOVED_AT).map(Timestamp),
        source: text(fields, "source").map(str::to_owned),
        source_dismissed_at: int(fields, "source_dismissed_at").map(Timestamp),
        source_off_at: int(fields, "source_off_at").map(Timestamp),
        markers: SourceMarkers {
            updated_at: int(fields, "source_updated_at").map(Timestamp),
            in_system: int(fields, "source_in_system")
                .and_then(|s| u32::try_from(s).ok())
                .map(SystemId),
            in_sig: text(fields, "source_in_sig").and_then(|s| SigId::parse(s).ok()),
            wh_type: text(fields, "source_wh_type").and_then(|h| HoleType::parse(h).ok()),
            exits_outward: fields
                .get("source_wh_exits_outward")
                .and_then(ScalarValue::as_bool),
        },
        source_eol_at: int(fields, "source_eol_at").map(Timestamp),
    })
}

fn read_signature(entity: &str, fields: &Fields) -> Option<Signature> {
    let (system, sig) = entity.split_once(':')?;
    Some(Signature {
        system_id: SystemId(system.parse().ok()?),
        sig_id: SigId::parse(sig).ok()?,
        scan_group: scan_group_from_str(text(fields, "scan_group")?)?,
        group: group_from_str(text(fields, "group")?)?,
        name: text(fields, "name").map(str::to_owned),
        signal_strength: fields.get("signal")?.as_f64()? as f32,
        created_at: Timestamp(int(fields, "created_at")?),
        updated_at: Timestamp(int(fields, "updated_at")?),
        hole_type: text(fields, "hole").and_then(|h| HoleType::parse(h).ok()),
        class: text(fields, "class").and_then(TargetClass::from_short_name),
        size: text(fields, "size").and_then(Size::from_short_name),
        eol: read_eol(fields),
        mass: read_mass(fields),
    })
}

/// The report with no value under `key`, if there is a readable one.
fn read_report(fields: &Fields, key: &str) -> Option<Report> {
    let bytes = fields.get(key)?.as_bytes()?;
    decode_report(bytes, false).map(|(_, at, by)| Report::new(at, by))
}

/// Whether `key` is an entity's EOL report field.
fn is_eol_key(key: &str) -> bool {
    key.ends_with("/eol")
}

/// The EOL report, if there is a readable one. One in the old stage-less
/// format reads as none (ADR 0012).
fn read_eol(fields: &Fields) -> Option<Report<EolStage>> {
    decode_eol(fields.get("eol")?)
}

fn decode_eol(value: &ScalarValue) -> Option<Report<EolStage>> {
    let (value, at, by) = decode_report(value.as_bytes()?, true)?;
    Some(Report {
        value: eol_from_byte(value?)?,
        at,
        by,
    })
}

/// The mass report, if there is a readable one.
fn read_mass(fields: &Fields) -> Option<Report<MassState>> {
    let bytes = fields.get("mass")?.as_bytes()?;
    let (value, at, by) = decode_report(bytes, true)?;
    Some(Report {
        value: mass_from_byte(value?)?,
        at,
        by,
    })
}

/// The key of the `removed_at` mark of system or connection `id`.
fn removed_at_key(id: impl fmt::Display) -> String {
    format!("{id}/{REMOVED_AT}")
}

/// The key of the `restored` counter of system or connection `id`.
fn restored_key(id: impl fmt::Display) -> String {
    format!("{id}/restored")
}

/// Whether a connection on the map in `now` claims `key` that didn't in `then`
/// (#572). Entries are compared, not the ID the view lists them under, which
/// changes when a hole gains a merged twin. False with no `then`, as for a
/// removal that moved no signature.
fn claimed_since(then: Option<&MapState>, now: &MapState, key: &SignatureKey) -> bool {
    let claiming = |state: &MapState| -> BTreeSet<ConnectionId> {
        state
            .connections
            .values()
            .filter(|c| is_on_map(state, c) && holds_claim(state, c, key))
            .map(|c| c.id)
            .collect()
    };
    then.is_some_and(|then| !claiming(now).is_subset(&claiming(then)))
}

/// Whether `system` has been used between `then` and `now` (#114): it gained
/// a connection on the map other than those in `added`, the end in it of one in
/// `added` changed (a sig claimed there, a hole type), a signature in it was
/// added, changed or deleted, or its label, notes or pin changed.
///
/// `restored` is `now` once undo has cleared the marks it wrote: a
/// connection added or changed since that is on the map only in it, because its
/// far end comes back, counts too (#144). One unchanged since doesn't: it is
/// what the system had from before.
fn used_since(
    then: &MapState,
    now: &MapState,
    restored: &MapState,
    system: SystemId,
    added: &[ConnectionId],
) -> bool {
    let ends_in = |state: &MapState| -> Vec<Option<Wormhole>> {
        added
            .iter()
            .map(|id| {
                state
                    .connections
                    .get(id)
                    .and_then(|c| c.wormhole_in(system).cloned())
            })
            .collect()
    };
    if ends_in(now) != ends_in(then) {
        return true;
    }
    let annotations = |state: &MapState| -> Option<(Option<String>, Option<String>, bool)> {
        state
            .systems
            .get(&system)
            .map(|s| (s.label.clone(), s.notes.clone(), s.pinned))
    };
    if annotations(now) != annotations(then) {
        return true;
    }
    let signatures_in = |state: &MapState| -> Vec<Signature> {
        state
            .signatures
            .values()
            .filter(|s| s.system_id == system)
            .cloned()
            .collect()
    };
    if signatures_in(now) != signatures_in(then) {
        return true;
    }
    let shown_to = |state: &MapState| -> BTreeSet<ConnectionId> {
        state
            .connections
            .values()
            .filter(|c| c.id.low() == system || c.id.high() == system)
            .filter(|c| !added.contains(&c.id) && is_on_map(state, c))
            .map(|c| c.id)
            .collect()
    };
    let shown_then = shown_to(then);
    if !shown_to(now).is_subset(&shown_then) {
        return true;
    }
    // Changed is judged on `now`, so the marks undo clears aren't a change.
    shown_to(restored)
        .difference(&shown_then)
        .any(|id| then.connections.get(id) != now.connections.get(id))
}

fn signature_entity(key: &SignatureKey) -> String {
    format!("{}:{}", key.system_id, key.sig_id)
}

/// Refuses `target` as where signature `key` leads: its own system
/// ([`EditError::SelfConnection`]) or an Abyssal one, which no wormhole
/// leads to ([`EditError::Abyssal`]).
fn require_named(key: &SignatureKey, target: SystemId) -> Result<(), EditError> {
    ConnectionId::new(key.system_id, target).map_err(EditError::SelfConnection)?;
    if classify(target) == Space::Abyssal {
        return Err(EditError::Abyssal(target));
    }
    Ok(())
}

/// Whether "Leads to" may say signature `key` leads to `target` in
/// `state` (spec #100 §5.3, §9), or, with `None`, to anywhere at all
/// (re-pointing it, or "Unknown"). Refused: `key`'s own system, an Abyssal
/// system, and a conflicting claim ([`EditError::Conflicting`]), which only
/// the conflict's fix settles.
pub fn check_lead_to(
    state: &MapState,
    key: &SignatureKey,
    target: Option<SystemId>,
) -> Result<(), EditError> {
    if let Some(target) = target {
        require_named(key, target)?;
    }
    if crate::unknown::is_conflicting(state, key) {
        return Err(EditError::Conflicting(*key));
    }
    Ok(())
}

/// The field prefix of connection `id`'s end in `system`: `"low"` or
/// `"high"`.
fn side_of(id: ConnectionId, system: SystemId) -> Result<&'static str, EditError> {
    if system == id.low() {
        Ok("low")
    } else if system == id.high() {
        Ok("high")
    } else {
        Err(EditError::NotAnEnd {
            connection: id,
            system,
        })
    }
}

/// A report as one scalar, so its parts always change together: an optional
/// value byte, then the time (8 bytes, big-endian), then the reporter's actor
/// ID.
fn encode_report(value: Option<u8>, at: Timestamp, by: &ActorId) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 + by.0.len());
    out.extend(value);
    out.extend_from_slice(&at.0.to_be_bytes());
    out.extend_from_slice(&by.0);
    out
}

fn decode_report(bytes: &[u8], has_value: bool) -> Option<(Option<u8>, Timestamp, ActorId)> {
    let (value, rest) = if has_value {
        let (v, rest) = bytes.split_first()?;
        (Some(*v), rest)
    } else {
        (None, bytes)
    };
    let (at, by) = rest.split_first_chunk::<8>()?;
    Some((
        value,
        Timestamp(i64::from_be_bytes(*at)),
        ActorId(by.to_vec()),
    ))
}

/// An EOL stage's byte: its hours left at most. Never 0, which is how a
/// stage-less report from before (ADR 0012) starts, as the high byte of
/// its time.
fn eol_byte(stage: EolStage) -> u8 {
    match stage {
        EolStage::Eol4h => 4,
        EolStage::Eol1h => 1,
    }
}

fn eol_from_byte(byte: u8) -> Option<EolStage> {
    match byte {
        4 => Some(EolStage::Eol4h),
        1 => Some(EolStage::Eol1h),
        _ => None,
    }
}

fn mass_byte(mass: MassState) -> u8 {
    match mass {
        MassState::Reduced => 1,
        MassState::Critical => 2,
    }
}

fn mass_from_byte(byte: u8) -> Option<MassState> {
    match byte {
        1 => Some(MassState::Reduced),
        2 => Some(MassState::Critical),
        _ => None,
    }
}

fn scan_group_str(group: ScanGroup) -> &'static str {
    match group {
        ScanGroup::CosmicSignature => "cosmic_signature",
        ScanGroup::CosmicAnomaly => "cosmic_anomaly",
    }
}

fn scan_group_from_str(text: &str) -> Option<ScanGroup> {
    [ScanGroup::CosmicSignature, ScanGroup::CosmicAnomaly]
        .into_iter()
        .find(|g| scan_group_str(*g) == text)
}

const GROUPS: [SignatureGroup; 7] = [
    SignatureGroup::Wormhole,
    SignatureGroup::Data,
    SignatureGroup::Relic,
    SignatureGroup::Gas,
    SignatureGroup::Combat,
    SignatureGroup::Ore,
    SignatureGroup::Unknown,
];

fn group_str(group: SignatureGroup) -> &'static str {
    match group {
        SignatureGroup::Wormhole => "wormhole",
        SignatureGroup::Data => "data",
        SignatureGroup::Relic => "relic",
        SignatureGroup::Gas => "gas",
        SignatureGroup::Combat => "combat",
        SignatureGroup::Ore => "ore",
        SignatureGroup::Unknown => "unknown",
    }
}

fn group_from_str(text: &str) -> Option<SignatureGroup> {
    GROUPS.into_iter().find(|g| group_str(*g) == text)
}

fn read_header(bytes: &[u8]) -> Result<(DocumentId, &[u8]), LoadError> {
    if bytes.len() < SAVE_HEADER_LEN || &bytes[..4] != SAVE_MAGIC || bytes[4] != SAVE_VERSION {
        return Err(LoadError::NotAMapDocument);
    }
    let (header, body) = bytes.split_at(SAVE_HEADER_LEN);
    let mut map_id = [0; 16];
    map_id.copy_from_slice(&header[5..21]);
    let mut seq = [0; 4];
    seq.copy_from_slice(&header[21..25]);
    let mut epoch_id = [0; 16];
    epoch_id.copy_from_slice(&header[25..41]);
    let id = DocumentId {
        map_id: MapId(map_id),
        epoch: Epoch {
            seq: u32::from_be_bytes(seq),
            id: epoch_id,
        },
    };
    Ok((id, body))
}
