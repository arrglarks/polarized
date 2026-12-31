//! What a removal takes (ADR 0011, ADR 0024).
//!
//! Removing a connection takes that connection alone, with the signatures of
//! its wormholes ([`removal_of`]). What lies beyond it stays on the map, and
//! shows while something anchors it ([`chains`](crate::chains())). Each
//! trigger has a function that works out from a [`MapState`] what it takes:
//! [`connection_removal`], [`signature_removal`] and [`missing_removal`]. It
//! goes by the map alone, never by what is showing or who is online, so every
//! member writes the same.
//!
//! Correcting where a hole leads and retiring an import still take what lies
//! beyond as well, as a [`Cascade`]: everything that no home reaches any more.
//!
//! What a trigger writes is a [`Removal`], applied in one commit by
//! [`MapDocument::remove`](crate::MapDocument::remove).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

use crate::connection::{Connection, ConnectionId, EolStage, Report};
use crate::document::{ConnectionFields, Heads, MapState, MarkOp};
use crate::hole::{same_connection, with_merged_twins};
use crate::map::Epoch;
use crate::signature::{SigId, Signature, SignatureKey};
use crate::system::SystemId;
use crate::time::Timestamp;

/// What a cascade removal starting from [`Cascade::starts`] takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cascade {
    /// The starting connection, with its merged twin, or several to remove
    /// together.
    pub starts: BTreeSet<ConnectionId>,
    /// The systems taken. Empty when only R goes.
    pub systems: BTreeSet<SystemId>,
    /// The connections taken: the starting ones, plus every connection with
    /// an end among [`Cascade::systems`].
    pub connections: BTreeSet<ConnectionId>,
    /// Pinned systems the removal leaves with no connection on the map.
    pub lone_pins: BTreeSet<SystemId>,
}

/// Why nothing can be removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CascadeError {
    /// The connection isn't on the map ([`is_on_map`]).
    NotOnMap(ConnectionId),
    /// Neither end of the connection reaches a home over open connections,
    /// and no end was chosen to keep. The user picks one of `ends`.
    NoHomeReached { ends: [SystemId; 2] },
    /// The end to keep isn't an end of the connection.
    NotAnEnd {
        connection: ConnectionId,
        system: SystemId,
    },
    /// No connection on the map claims the signature in `system`, so
    /// removing it takes none.
    NotClaimed { system: SystemId },
}

impl fmt::Display for CascadeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOnMap(id) => write!(f, "connection {id} isn't on the map"),
            Self::NoHomeReached { .. } => {
                f.write_str("neither end reaches a home: choose which end to keep")
            }
            Self::NotAnEnd { connection, system } => {
                write!(f, "system {system} isn't an end of connection {connection}")
            }
            Self::NotClaimed { system } => {
                write!(f, "no connection claims the signature in system {system}")
            }
        }
    }
}

impl std::error::Error for CascadeError {}

/// What a cascade removal starting from `start` takes in `state` (#84 §2).
///
/// Connections that aren't on the map ([`is_on_map`]) are ignored throughout.
/// The anchors are the homes. If neither end of `start` reaches a home over
/// open connections, `keep` (an end of `start`) is the anchor too; without it
/// the result is [`CascadeError::NoHomeReached`]. `keep` changes nothing when a
/// home is reached. If the view shows `start` as one hole with a twin
/// ([`merged_twin`](crate::merged_twin)), the twin is a starting connection
/// too.
///
/// - **Survivors** are the systems an anchor reaches over open (not
///   collapsed) connections, without `start`, plus every pinned system. A
///   pin survives but anchors nothing beyond it.
/// - **Systems taken** are those reachable from either end of `start` over
///   any connection, collapsed included, without `start`, that aren't
///   survivors. The walk passes through pins and stops at survivors.
/// - **Connections taken** are `start` plus every connection with an end
///   among the systems taken.
pub fn cascade_removal(
    state: &MapState,
    start: ConnectionId,
    keep: Option<SystemId>,
) -> Result<Cascade, CascadeError> {
    // A connection recorded as a bare entry and its signature-keyed twin is
    // one connection: both are the starting connection (ADR 0010, #84 §1).
    let starts = with_merged_twins(state, [start]);
    cascade_removal_from(state, &starts, keep)
}

/// What one cascade removal from several starting connections at once
/// takes in `state`: the rules of [`cascade_removal`], with all of `starts`
/// left out of the walks and the walk going from all their ends. Removing
/// them together can take more than removing each alone: two connections
/// whose far ends are linked each leave the other as a way round, but not
/// both.
///
/// `keep` must be an end of every starting connection. It is an anchor too
/// when no end of any of them reaches a home. No starting connection takes
/// nothing.
pub fn cascade_removal_from(
    state: &MapState,
    starts: &BTreeSet<ConnectionId>,
    keep: Option<SystemId>,
) -> Result<Cascade, CascadeError> {
    let graph = Graph::new(state, starts)?;
    if let Some(system) = keep
        && let Some(&connection) = starts
            .iter()
            .find(|c| c.low() != system && c.high() != system)
    {
        return Err(CascadeError::NotAnEnd { connection, system });
    }
    let ends: BTreeSet<SystemId> = starts.iter().flat_map(|c| [c.low(), c.high()]).collect();
    let homes: Vec<SystemId> = state
        .homes
        .as_ref()
        .map(|h| h.as_slice().to_vec())
        .unwrap_or_default();

    let mut anchored = graph.reach(homes.iter().copied(), Walk::Open, |_| false);
    if let Some(first) = starts.first()
        && !ends.iter().any(|e| anchored.contains(e))
    {
        let kept = keep.ok_or(CascadeError::NoHomeReached {
            ends: [first.low(), first.high()],
        })?;
        anchored.extend(graph.reach([kept], Walk::Open, |_| false));
    }
    let pinned = |s: SystemId| state.systems.get(&s).is_some_and(|s| s.pinned);

    let reached = graph.reach(ends.iter().copied(), Walk::Any, |s| anchored.contains(&s));
    let systems: BTreeSet<SystemId> = reached
        .iter()
        .copied()
        .filter(|s| !anchored.contains(s) && !pinned(*s))
        .collect();

    let mut connections = starts.clone();
    connections.extend(
        graph
            .edges
            .iter()
            .filter(|c| systems.contains(&c.id.low()) || systems.contains(&c.id.high()))
            .map(|c| c.id),
    );

    // A pin the walk reached keeps none of its connections.
    let lone_pins = reached
        .into_iter()
        .filter(|s| pinned(*s) && !anchored.contains(s))
        .filter(|s| {
            graph
                .edges
                .iter()
                .filter(|c| c.id.low() == *s || c.id.high() == *s)
                .all(|c| connections.contains(&c.id))
        })
        .collect();

    Ok(Cascade {
        starts: starts.clone(),
        systems,
        connections,
        lone_pins,
    })
}

/// What retiring imported connection `start` takes (spec #131 §7.1): the
/// [`cascade_removal`] from it, or, when neither end reaches a home, only
/// `start` (with its merged twin) plus each end it leaves with no connection on
/// the map that isn't a home or pinned. Retirement has no member to choose an
/// end to keep.
pub fn retirement_cascade(state: &MapState, start: ConnectionId) -> Result<Cascade, CascadeError> {
    match cascade_removal(state, start, None) {
        Err(CascadeError::NoHomeReached { .. }) => {}
        done => return done,
    }
    let starts = with_merged_twins(state, [start]);
    let graph = Graph::new(state, &starts)?;
    let ends: BTreeSet<SystemId> = starts.iter().flat_map(|c| [c.low(), c.high()]).collect();
    let home = |s: SystemId| state.is_home(s);
    let pinned = |s: SystemId| state.systems.get(&s).is_some_and(|s| s.pinned);
    let bare: BTreeSet<SystemId> = ends
        .iter()
        .copied()
        .filter(|s| graph.neighbours.get(s).is_none_or(Vec::is_empty) && !home(*s))
        .collect();
    let (lone_pins, systems) = bare.into_iter().partition(|s| pinned(*s));
    Ok(Cascade {
        connections: starts.clone(),
        lone_pins,
        systems,
        starts,
    })
}

/// Every system reached from a home over open connections: on the map and
/// not collapsed. These are the systems a cascade removal never takes (ADR
/// 0011), and an EVE-Scout entry touches a map through them (spec #131
/// §3.1). A pinned system no home reaches, an island, a system reached only
/// through collapsed connections and a removed system aren't in it; a home
/// that isn't removed always is.
pub fn reached_from_homes(state: &MapState) -> BTreeSet<SystemId> {
    let graph = Graph::new(state, &BTreeSet::new()).expect("there are no starts to check");
    let homes = state
        .homes
        .iter()
        .flat_map(|h| h.as_slice().iter().copied());
    let removed = |id: &SystemId| {
        state
            .systems
            .get(id)
            .is_some_and(|s| s.removed_at.is_some())
    };
    let mut reached = graph.reach(homes, Walk::Open, |_| false);
    reached.retain(|id| !removed(id));
    reached
}

/// The connection that claims signature `key`: the one on the map whose
/// wormhole in the signature's system has its sig ID. A signature claimed
/// only by connections off the map has none.
pub fn claimed_by(state: &MapState, key: &SignatureKey) -> Option<ConnectionId> {
    state
        .connections
        .values()
        .find(|c| {
            is_on_map(state, c)
                && c.wormhole_in(key.system_id)
                    .is_some_and(|w| w.sig_id.as_ref() == Some(&key.sig_id))
        })
        .map(|c| c.id)
}

/// The claimants of conflicting claim `key` that lose when the member keeps
/// `keep`, or every one with `None` ("Neither (unknown)", spec #100 §9.5),
/// as [`claimants`](crate::claimants) lists them. `keep` may name either
/// entry of a hole the view merges. `None` if `keep` isn't a claimant.
pub fn conflict_losers(
    state: &MapState,
    key: &SignatureKey,
    keep: Option<ConnectionId>,
) -> Option<Vec<ConnectionId>> {
    let all = crate::unknown::claimants(state, key);
    let Some(keep) = keep else {
        return Some(all);
    };
    let kept = |id: &ConnectionId| same_connection(state, id, &keep);
    if !all.iter().any(kept) {
        return None;
    }
    Some(all.into_iter().filter(|id| !kept(id)).collect())
}

/// What fixing conflicting claim `key` by keeping `keep` (`None`: neither)
/// takes (spec #100 §9.5): the cascade removal from every losing claimant
/// founded on `key`, anchored on the signature's system if no home is
/// reached, which keeps the signature, as re-pointing it would (§8). The
/// other losers only give the sig up, as a plain edit.
///
/// [`CascadeError::NotClaimed`] if no loser was founded on `key`: there is
/// nothing to preview. [`CascadeError::NotOnMap`] with `keep` if it isn't
/// one of `key`'s claimants.
pub fn conflict_cascade(
    state: &MapState,
    key: &SignatureKey,
    keep: Option<ConnectionId>,
) -> Result<Cascade, CascadeError> {
    let losers = conflict_losers(state, key, keep)
        .ok_or_else(|| CascadeError::NotOnMap(keep.expect("only a kept one can be missing")))?;
    let founding = losers
        .into_iter()
        .filter(|id| id.founding_signature() == Some(key));
    let starts = with_merged_twins(state, founding);
    if starts.is_empty() {
        return Err(CascadeError::NotClaimed {
            system: key.system_id,
        });
    }
    cascade_removal_from(state, &starts, Some(key.system_id))
}

/// The connection on the map founded on signature `key` (ADR 0010) that still
/// claims it, if any.
pub fn founded_on(state: &MapState, key: &SignatureKey) -> Option<ConnectionId> {
    state
        .connections
        .values()
        .find(|c| {
            c.id.founding_signature() == Some(key)
                && is_on_map(state, c)
                && c.wormhole_in(key.system_id)
                    .is_some_and(|w| w.sig_id == Some(key.sig_id))
        })
        .map(|c| c.id)
}

/// What correcting founding signature `key` takes (spec #100 §8): the
/// cascade removal from the connection founded on it, with the signature's
/// system as the anchor if no home is reached. When it is re-pointed to
/// `target`, the signature's system is always an anchor, and the walk goes
/// as if it and `target` were already joined by an open connection, so
/// both, and everything they reach, survive; `None` is "Unknown", with no
/// new connection.
/// [`CascadeError::NotClaimed`] if no connection on the map is founded on
/// `key`.
pub fn repoint_cascade(
    state: &MapState,
    key: &SignatureKey,
    target: Option<SystemId>,
) -> Result<Cascade, CascadeError> {
    let start = founded_on(state, key).ok_or(CascadeError::NotClaimed {
        system: key.system_id,
    })?;
    let Some(target) = target.filter(|&t| t != key.system_id) else {
        return cascade_removal(state, start, Some(key.system_id));
    };
    let mut ahead = state.clone();
    if let Some(system) = ahead.systems.get_mut(&target) {
        system.removed_at = None;
    }
    // The signature's system stays, even when only the old hole reached
    // it (an imported Thera, say): it holds the signature, and the new hole
    // starts there.
    if let Some(homes) = ahead.homes.as_mut() {
        homes.add(key.system_id);
    }
    let new = ConnectionId::founded(key.system_id, target, *key)
        .expect("two different systems, and the signature is in one of them");
    if new != start {
        let mut open = state.connections[&start].clone();
        open.id = new;
        open.removed_at = None;
        open.collapsed = None;
        ahead.connections.insert(new, open);
    }
    cascade_removal(&ahead, start, Some(key.system_id))
}

/// What removing `connections` takes (D12 and D13 of #745): each of them with
/// its merged twin, and the signatures they claim at both ends, except one that
/// another connection still on the map claims. It takes no system, not even one
/// that this leaves without connections.
///
/// `connections` must be on the map.
pub fn removal_of(
    state: &MapState,
    connections: impl IntoIterator<Item = ConnectionId>,
) -> Removal {
    let connections = with_merged_twins(state, connections);
    let mut signatures = claims_of(state, &connections);
    let staying = state.connections.values().filter(|c| is_on_map(state, c));
    for c in staying.filter(|c| !connections.contains(&c.id)) {
        for key in claims(c) {
            signatures.remove(&key);
        }
    }
    Removal {
        connections,
        signatures,
        ..Removal::default()
    }
}

/// What removing connection `id` by hand takes, the Connection panel's Remove:
/// see [`removal_of`]. If the connection has a conflicting claim, that leaves
/// the disputed signature to the others, so it settles the conflict or makes
/// it smaller. [`CascadeError::NotOnMap`] if it isn't on the map.
pub fn connection_removal(state: &MapState, id: ConnectionId) -> Result<Removal, CascadeError> {
    let on_map = |c| is_on_map(state, c);
    if !state.connections.get(&id).is_some_and(on_map) {
        return Err(CascadeError::NotOnMap(id));
    }
    Ok(removal_of(state, [id]))
}

/// What removing claimed signature `key` takes: the signature, and the
/// connection that claims it as [`connection_removal`] would take it.
///
/// With a conflicting claim (D15 of #745) every connection that claims it goes,
/// but the signatures at their far ends stay: only one of those holes is the
/// signature's, so another's may be a live one.
///
/// [`CascadeError::NotClaimed`] if no connection on the map claims it:
/// removing it is then a plain delete.
pub fn signature_removal(state: &MapState, key: &SignatureKey) -> Result<Removal, CascadeError> {
    let removal = removing_signatures(state, BTreeSet::from([*key]));
    if removal.connections.is_empty() {
        return Err(CascadeError::NotClaimed {
            system: key.system_id,
        });
    }
    Ok(removal)
}

/// What removing the missing signatures `sig_ids` of `system` together takes,
/// as a paste's offer does: what [`signature_removal`] says of each claimed
/// one, and the others alone. IDs that the system doesn't have are left out.
pub fn missing_removal(state: &MapState, system: SystemId, sig_ids: &BTreeSet<SigId>) -> Removal {
    let keys = sig_ids.iter().map(|&sig_id| SignatureKey {
        system_id: system,
        sig_id,
    });
    let had = keys.filter(|key| state.signatures.contains_key(key));
    removing_signatures(state, had.collect())
}

/// What removing `keys`, all of one system, takes: every connection that claims
/// one of them, with the signatures at the far ends of those that no other
/// connection disputes.
fn removing_signatures(state: &MapState, keys: BTreeSet<SignatureKey>) -> Removal {
    let mut connections = BTreeSet::new();
    let mut disputed = BTreeSet::new();
    for key in &keys {
        let claimants = crate::unknown::claimants(state, key);
        if claimants.len() > 1 {
            disputed.extend(claimants.iter().copied());
        }
        connections.extend(claimants);
    }
    let mut removal = removal_of(state, connections);
    for key in claims_of(state, &with_merged_twins(state, disputed)) {
        removal.signatures.remove(&key);
    }
    removal.signatures.extend(keys);
    removal
}

/// The signatures that `connections` claim, at either end.
fn claims_of(state: &MapState, connections: &BTreeSet<ConnectionId>) -> BTreeSet<SignatureKey> {
    connections
        .iter()
        .filter_map(|id| state.connections.get(id))
        .flat_map(claims)
        .collect()
}

/// The signatures of connection `c`'s two wormholes, as far as they are known.
fn claims(c: &Connection) -> impl Iterator<Item = SignatureKey> {
    [c.id.low(), c.id.high()]
        .into_iter()
        .filter_map(|system_id| {
            let sig_id = c.wormhole_in(system_id)?.sig_id?;
            Some(SignatureKey { system_id, sig_id })
        })
}

/// What a removal writes, in one commit: a `removed_at` mark on each system and
/// connection, and the deletion of each signature the map has. Removing a
/// connection or a signature marks no system.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removal {
    pub systems: BTreeSet<SystemId>,
    pub connections: BTreeSet<ConnectionId>,
    pub signatures: BTreeSet<SignatureKey>,
}

/// What [`MapDocument::remove`](crate::MapDocument::remove) wrote: enough
/// to undo it (ADR 0011) without adding anything to the document.
#[derive(Debug, Clone, PartialEq)]
pub struct Removed {
    /// The epoch it was written in. Its ops mean nothing in another, so
    /// undo is refused there.
    pub epoch: Epoch,
    /// Each `removed_at` written, with the op that wrote it.
    pub marks: Vec<Mark>,
    /// A full copy of each signature deleted.
    pub signatures: Vec<Signature>,
    /// When it was written.
    pub at: Timestamp,
    /// The entries of the hole a re-point moved its founding signature off
    /// (spec #100 §8), a switch of founding signature replaced (#397), or
    /// that lost a conflicting claim on its founding signature (§9.5),
    /// empty for any other removal. Undo writes back or clears the claims
    /// below, and takes off what it added, only if it clears one of their
    /// marks: if another op holds them too (the same edit made
    /// concurrently), the old hole stays removed, and everything else the
    /// edit wrote but its other marks stays too (ADR 0011).
    pub old_hole: Vec<ConnectionId>,
    /// The hole that took the old one's place: a re-point's new hole, or
    /// what a switch of founding signature replaced it with. `None` if it
    /// was claimed onto a connection already on the map, and for any other
    /// removal. If its mark has been written since, undo leaves the old
    /// hole removed (#569).
    pub new_hole: Option<ConnectionId>,
    /// The document just after an edit that has an old hole or fixed a
    /// conflicting claim, to tell what has been written since: whether the
    /// new hole was removed, even if it was added again, whether another
    /// connection claimed a signature the edit cleared (#572), and whether
    /// a connection that gave one up went off the map or came back (#597).
    /// `None` for any other removal.
    pub after: Option<Heads>,
    /// Claims it cleared: each connection with the signature its end gave
    /// up. They are the old hole's when a founding signature is re-pointed,
    /// set to "Unknown" (which also clears those of connections off the map,
    /// #597) or switched (#397), and the losers' when a conflicting claim is
    /// fixed. Undo writes each back where the end is still empty, unless
    /// the signature or the connection has moved on since
    /// ([`MapDocument::undo_removal`](crate::MapDocument::undo_removal)).
    pub cleared_claims: Vec<(ConnectionId, SignatureKey)>,
    /// Claims it wrote onto a connection already on the map (re-pointing a
    /// founding signature onto an open end, §8.1). Undo clears each where
    /// the end still holds it.
    pub written_claims: Vec<(ConnectionId, SignatureKey)>,
    /// EOL reports those claims replaced with their signature's later one
    /// (ADR 0012). Undo puts each back where the connection still holds
    /// the report its claim carried.
    pub replaced_eol: Vec<ReplacedEol>,
    /// Connections it added, brought back from removed or started afresh
    /// (re-pointing a founding signature to a new hole, §8.1, or switching
    /// it, #397). Undo takes each back to what it was (ADR 0011).
    pub added: Vec<AddedConnection>,
    /// Systems it put on the map (the target of a re-point onto a new hole,
    /// §8.3) that were absent or removed before. Undo marks each removed
    /// again, unless it has been used since (#114).
    pub added_systems: Vec<AddedSystem>,
}

/// A connection's EOL report that a claim replaced with its signature's.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplacedEol {
    pub connection: ConnectionId,
    /// The report the connection had.
    pub was: Report<EolStage>,
    /// The signature's report the claim wrote over it.
    pub carried: Report<EolStage>,
}

/// A system an edit put on the map, for undo to take off again.
#[derive(Debug, Clone, PartialEq)]
pub struct AddedSystem {
    pub system: SystemId,
    /// What it was before the edit.
    pub was: AddedFrom,
    /// The document just after the edit, to tell what has changed in the
    /// system since: what it had then, kept from before it was removed,
    /// isn't a use.
    pub after: Heads,
}

/// A connection an edit added, for undo to take off again.
#[derive(Debug, Clone, PartialEq)]
pub struct AddedConnection {
    pub connection: ConnectionId,
    /// What it was before the edit. Undo marks one that was removed with
    /// the time it had: a signature added after it is a new sighting that
    /// the connection doesn't claim.
    pub was: AddedFrom,
    /// For one that was in the map, removed or not, the fields the edit cleared
    /// or overwrote, as they were: undo writes back each that still holds what
    /// the edit left there.
    pub fields: Option<ConnectionFields>,
    /// The document just after the edit, to tell what has been written on
    /// it since.
    pub after: Heads,
}

/// What a system or connection an edit put on the map was before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddedFrom {
    /// Not in the map at all.
    Absent,
    /// Removed at this time (ADR 0011). Undo marks it with the same time.
    Removed(Timestamp),
    /// On the map: the edit only started it afresh (switching a founding
    /// signature to none, #397). Undo writes no mark.
    OnMap,
}

impl AddedFrom {
    /// The time undo marks it removed with: the mark it had, or, for one
    /// that wasn't in the map, `undone`'s time. `None` for one that was
    /// on the map, which stays.
    pub fn mark(self, undone: Timestamp) -> Option<Timestamp> {
        match self {
            AddedFrom::Absent => Some(undone),
            AddedFrom::Removed(at) => Some(at),
            AddedFrom::OnMap => None,
        }
    }
}

impl Removed {
    /// How many systems it marked removed.
    pub fn systems_marked(&self) -> usize {
        self.marks
            .iter()
            .filter(|m| matches!(m.target, Marked::System(_)))
            .count()
    }

    /// How many connections it marked removed.
    pub fn connections_marked(&self) -> usize {
        self.marks
            .iter()
            .filter(|m| matches!(m.target, Marked::Connection(_)))
            .count()
    }

    /// Whether it marked `system` removed.
    pub fn marked_system(&self, system: SystemId) -> bool {
        self.marks
            .iter()
            .any(|m| m.target == Marked::System(system))
    }
}

/// One `removed_at` written by a removal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub target: Marked,
    /// The Automerge op that wrote the mark. Undo clears the mark only if
    /// the key still holds exactly this op.
    pub op: MarkOp,
}

/// The system or connection a [`Mark`] is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Marked {
    System(SystemId),
    Connection(ConnectionId),
}

/// Whether connection `c` is on the map: not removed, and neither end
/// removed (ADR 0011). This goes by the marks alone, so it is the same for
/// every member. Whether it is showing is for [`chains`](crate::chains()) to
/// say.
pub fn is_on_map(state: &MapState, c: &Connection) -> bool {
    let removed = |id: SystemId| {
        state
            .systems
            .get(&id)
            .is_some_and(|s| s.removed_at.is_some())
    };
    c.removed_at.is_none() && !removed(c.id.low()) && !removed(c.id.high())
}

/// Whether `system` stands alone on the map: it isn't removed, a home or
/// pinned, and has no connection on the map. Such a system can be removed by
/// itself (#582): nothing else takes it off the view.
pub fn stands_alone(state: &MapState, system: SystemId) -> bool {
    !state.is_home(system)
        && state
            .systems
            .get(&system)
            .is_some_and(|s| s.removed_at.is_none() && !s.pinned)
        && !state
            .connections
            .values()
            .any(|c| (c.id.low() == system || c.id.high() == system) && is_on_map(state, c))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// Over open connections only.
    Open,
    /// Over every connection, collapsed included.
    Any,
}

/// The connections on the map other than the starting ones.
struct Graph<'a> {
    edges: Vec<&'a Connection>,
    neighbours: BTreeMap<SystemId, Vec<(SystemId, bool)>>,
}

impl<'a> Graph<'a> {
    fn new(state: &'a MapState, starts: &BTreeSet<ConnectionId>) -> Result<Self, CascadeError> {
        if let Some(&off_map) = starts.iter().find(|start| {
            !state
                .connections
                .get(start)
                .is_some_and(|c| is_on_map(state, c))
        }) {
            return Err(CascadeError::NotOnMap(off_map));
        }
        let edges: Vec<&Connection> = state
            .connections
            .values()
            .filter(|c| !starts.contains(&c.id) && is_on_map(state, c))
            .collect();
        let mut neighbours: BTreeMap<SystemId, Vec<(SystemId, bool)>> = BTreeMap::new();
        for c in &edges {
            let open = !c.is_collapsed();
            neighbours
                .entry(c.id.low())
                .or_default()
                .push((c.id.high(), open));
            neighbours
                .entry(c.id.high())
                .or_default()
                .push((c.id.low(), open));
        }
        Ok(Self { edges, neighbours })
    }

    /// Every system reached from `from` (included), not walking on from a
    /// system for which `stop` holds.
    fn reach(
        &self,
        from: impl IntoIterator<Item = SystemId>,
        walk: Walk,
        stop: impl Fn(SystemId) -> bool,
    ) -> BTreeSet<SystemId> {
        let mut seen: BTreeSet<SystemId> = BTreeSet::new();
        let mut queue: VecDeque<SystemId> = VecDeque::new();
        for s in from {
            if seen.insert(s) {
                queue.push_back(s);
            }
        }
        while let Some(s) = queue.pop_front() {
            if stop(s) {
                continue;
            }
            for &(next, open) in self.neighbours.get(&s).into_iter().flatten() {
                if (open || walk == Walk::Any) && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        seen
    }
}
