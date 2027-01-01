//! Polarized core: the domain model, the CRDT map document, the signature
//! parser and the wormhole rules.
//!
//! This crate does no I/O and has no UI or network code. It must never depend
//! on Tauri, Arti or tokio networking.
//!
//! # Domain model
//!
//! Plain types for what a map holds, named as in `GLOSSARY.md`:
//!
//! - [`MapMeta`] (map ID and shared name) and [`Homes`], one per map.
//! - [`System`]s keyed by [`SystemId`], [`Connection`]s keyed by
//!   [`ConnectionId`], and [`Signature`]s keyed by [`SignatureKey`].
//! - [`RosterEntry`]s, the characters switched on in the map (ADR 0017).
//! - [`DocumentId`] (map ID plus [`Epoch`]) identifies a map document and is
//!   held outside it.
//!
//! Systems and connections are never deleted: connections are marked
//! collapsed, a removal marks its connections `removed_at` (off the map from
//! then on, ADR 0011), and pruning happens only in a re-base (ADR 0002).
//! What is on the map isn't always showing: [`chains`](chains()) says which of
//! it is. Presence, layout and roles are never part of the map.
//!
//! # Map document
//!
//! [`MapDocument`] stores one map in one epoch in Automerge, with typed edits,
//! reads (now or at earlier [`Heads`]), save/load, and sync as opaque byte
//! messages per [`PeerSyncState`]. It knows nothing about transports.

// `fixtures` adds edits that skip the document's rules (#115). Runtime's and
// app's `fixtures` features turn this one on, so this guards them too.
#[cfg(all(feature = "fixtures", not(debug_assertions)))]
compile_error!("the `fixtures` feature is for tests of debug builds only");

pub use acl::{
    Acl, CarriedHomes, DifferentFoundingOwner, DifferentMap, Handover, HomeList, InvalidSnapshot,
    ManagersList, MapRoles, MemberBinding, Ownership, RoleSnapshots, SigningKey, SigningPublicKey,
    Snapshot,
};
pub use actor::ActorId;
pub use chains::{Chain, Chains, Kept, OpenPanel, Reason, anchored, chains};
pub use connection::{
    Connection, ConnectionId, EolStage, HoleType, InvalidConnectionId, InvalidHoleType, MassState,
    Report, SelfConnection, SourceMarkers, Wormhole,
};
pub use document::{
    ConnectionChoice, ConnectionFields, EditError, Heads, LedTo, LoadError, MapDocument, MapState,
    MappedJump, MarkOp, PeerSyncState, ReadError, RemovedMapDestination, Repoint, ReportWritten,
    SyncError, Unpinned, check_lead_to,
};
pub use eve_scout::{
    EVE_SCOUT_SOURCE, Entry, EntryAction, EntryId, ImportPlan, ImportSwitch, Listed, Listings,
    Retire, Retirement, Skip, entry_of, eve_scout_actor, import_on, plan_import, plan_retirement,
    plan_switch_off, source_of,
};
pub use expired_removal::{
    ExpiredRemoval, ExpiredRemovalPlan, RemoveExpiredSwitch, plan_expired_removal,
};
pub use hole::{
    connections_on_map, founded_in, hole_of, is_listed, listed_as, merged_connection, merged_twin,
    open_connections, same_connection, with_merged_twin, with_merged_twins,
};
pub use jumps::jumps_from;
pub use kill::{Kill, KillmailId, RECENT_KILL};
pub use map::{DocumentId, Epoch, InvalidMapId, InvalidMapName, MapId, MapMeta, MapName};
pub use narrowing::{
    EndFacts, EndNarrowing, Narrowing, PairFacts, Possible, Provenance, Resolved,
    hole_type_matches, narrow, narrow_connection, narrow_signature,
};
pub use policy::{AccessPolicy, InvalidAccessPolicy};
pub use removal::{
    AddedConnection, AddedFrom, Mark, Removal, RemovalError, Removed, ReplacedEol, claimed_by,
    conflict_losers, conflict_removal, connection_removal, founded_on, is_on_map, missing_removal,
    repoint_removal, signature_removal,
};
pub use roster::RosterEntry;
pub use routes::{
    Entered, Note, Preference, Route, RouteSettings, Routes, RoutesTo, Security, Step,
};
pub use scan::{
    ParsedScan, ParsedSig, SigDiff, SkippedLine, looks_like_scanner_paste, merge, parse_scan,
};
pub use signature::{InvalidSigId, ScanGroup, SigId, Signature, SignatureGroup, SignatureKey};
pub use system::{Homes, InvalidHomes, LastHome, System, SystemId};
pub use time::Timestamp;
pub use unknown::{
    claim_suggestions, claimants, end_candidates, holds_claim, is_claimed, is_conflicting,
    jump_candidates, unknown_systems,
};
pub use wormhole::{
    EOL_4H_LIFETIME, Estimate, GateGraph, HoleSpawns, HoleTypeInfo, HoleTypes, LifeStatus, Size,
    Space, SpawnClass, SystemClasses, SystemSecurity, TargetClass, WormholeData, can_respawn_in,
    classify, connection_size, dies_at, estimate, hole_type_class, pair_info, should_map_jump,
    signature_estimate, signature_expires_at,
};

pub mod acl;
pub mod actor;
pub mod chains;
pub mod connection;
pub mod document;
pub mod eve_scout;
pub mod expired_removal;
pub mod hex;
pub mod hole;
pub mod jumps;
pub mod kill;
pub mod map;
pub mod narrowing;
pub mod policy;
pub mod removal;
pub mod roster;
pub mod routes;
pub mod scan;
pub mod signature;
pub mod system;
pub mod time;
pub mod unknown;
pub mod wormhole;
