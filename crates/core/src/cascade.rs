//! What a cascade removal takes (ADR 0011, #84 §2).
//!
//! A cascade removal starts from one connection, R, and takes everything
//! beyond it that no anchor still reaches. [`cascade_removal`] works out that
//! set from a [`MapState`]; every trigger (a claimed signature's ×, the
//! Connection panel's Remove) uses it. A paste's offer removes several
//! claimed signatures at once, so it starts from all their connections
//! together ([`cascade_removal_from`], [`missing_cascade`]). What a trigger then
//! writes is a [`Removal`], applied in one commit by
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
    /// The starting connection, R: one for every trigger but a paste, which
    /// starts from the connection of each missing claimed signature.
    pub starts: BTreeSet<ConnectionId>,
    /// The systems taken. Empty when only R goes.
    pub systems: BTreeSet<SystemId>,
    /// The connections taken: the starting ones, plus every connection with
    /// an end among [`Cascade::systems`].
    pub connections: BTreeSet<ConnectionId>,
    /// Pinned systems the removal leaves with no connection on the map.
    pub lone_pins: BTreeSet<SystemId>,
    /// The ends of the starting connections that survive (for one
    /// connection, one end, or both in a loop).
    pub surviving_ends: BTreeSet<SystemId>,
}

/// Why no cascade removal can start from a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CascadeError {
    /// The connection isn't on the map, or is already removed or hidden.
    NotShown(ConnectionId),
    /// Neither end of the connection reaches a home over open connections,
    /// and no end was chosen to keep. The user picks one of `ends`.
    NoHomeReached { ends: [SystemId; 2] },
    /// The end to keep isn't an end of the connection.
    NotAnEnd {
        connection: ConnectionId,
        system: SystemId,
    },
    /// No connection on the map claims the signature in `system`, so
    /// removing it starts no cascade removal.
    NotClaimed { system: SystemId },
}

impl fmt::Display for CascadeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotShown(id) => write!(f, "connection {id} isn't on the map"),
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
/// Connections already removed, or hidden because an end is removed, are
/// ignored throughout. The anchors are the homes. If neither end of `start`
/// reaches a home over open connections, `keep` (an end of `start`) is the
/// anchor too; without it the result is [`CascadeError::NoHomeReached`].
/// `keep` changes nothing when a home is reached. If the view shows `start`
/// as one hole with a twin ([`merged_twin`](crate::merged_twin)), the twin
/// is a starting connection too.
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

    let surviving_ends = ends.into_iter().filter(|e| !systems.contains(e)).collect();
    Ok(Cascade {
        starts: starts.clone(),
        systems,
        connections,
        lone_pins,
        surviving_ends,
    })
}

/// What retiring imported connection `start` takes (spec #131 §7.1): the
/// [`cascade_removal`] from it, or, when neither end reaches a home, only
/// `start` (with its merged twin) plus each end it leaves with no shown
/// connection that isn't a home or pinned. Retirement has no member to
/// choose an end to keep.
pub fn retirement_cascade(state: &MapState, start: ConnectionId) -> Result<Cascade, CascadeError> {
    match cascade_removal(state, start, None) {
        Err(CascadeError::NoHomeReached { .. }) => {}
        done => return done,
    }
    let starts = with_merged_twins(state, [start]);
    let graph = Graph::new(state, &starts)?;
    let ends: BTreeSet<SystemId> = starts.iter().flat_map(|c| [c.low(), c.high()]).collect();
    let home = |s: SystemId| state.homes.as_ref().is_some_and(|h| h.contains(s));
    let pinned = |s: SystemId| state.systems.get(&s).is_some_and(|s| s.pinned);
    let bare: BTreeSet<SystemId> = ends
        .iter()
        .copied()
        .filter(|s| graph.neighbours.get(s).is_none_or(Vec::is_empty) && !home(*s))
        .collect();
    let (lone_pins, systems) = bare.into_iter().partition(|s| pinned(*s));
    let systems: BTreeSet<SystemId> = systems;
    Ok(Cascade {
        connections: starts.clone(),
        lone_pins,
        surviving_ends: ends.into_iter().filter(|e| !systems.contains(e)).collect(),
        systems,
        starts,
    })
}

/// Every system reached from a home over open connections: shown and not
/// collapsed. These are the systems a cascade removal never takes (ADR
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

/// The connection on the map that claims signature `key`: the shown
/// connection whose wormhole in the signature's system has its sig ID. A
/// signature claimed only by a removed or hidden connection has none.
pub fn claimed_by(state: &MapState, key: &SignatureKey) -> Option<ConnectionId> {
    state
        .connections
        .values()
        .find(|c| {
            is_shown(state, c)
                && c.wormhole_in(key.system_id)
                    .is_some_and(|w| w.sig_id.as_ref() == Some(&key.sig_id))
        })
        .map(|c| c.id)
}

/// What removing claimed signature `key` takes (#84 §2, the signature
/// trigger): the cascade removal from the connection that claims it, or,
/// for a conflicting claim, from every visible claimant at once (spec #100
/// §9.6). If neither end reaches a home, the signature's system is the
/// anchor, so there is no end to choose. [`CascadeError::NotClaimed`] if no
/// connection on the map claims it.
pub fn signature_cascade(state: &MapState, key: &SignatureKey) -> Result<Cascade, CascadeError> {
    let starts = with_merged_twins(state, crate::unknown::claimants(state, key));
    if starts.is_empty() {
        return Err(CascadeError::NotClaimed {
            system: key.system_id,
        });
    }
    cascade_removal_from(state, &starts, Some(key.system_id))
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
/// nothing to preview. [`CascadeError::NotShown`] with `keep` if it isn't
/// one of `key`'s claimants.
pub fn conflict_cascade(
    state: &MapState,
    key: &SignatureKey,
    keep: Option<ConnectionId>,
) -> Result<Cascade, CascadeError> {
    let losers = conflict_losers(state, key, keep)
        .ok_or_else(|| CascadeError::NotShown(keep.expect("only a kept one can be missing")))?;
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

/// The shown connection founded on signature `key` (ADR 0010) that still
/// claims it, if any.
pub fn founded_on(state: &MapState, key: &SignatureKey) -> Option<ConnectionId> {
    state
        .connections
        .values()
        .find(|c| {
            c.id.founding_signature() == Some(key)
                && is_shown(state, c)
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
/// [`CascadeError::NotClaimed`] if no shown connection is founded on `key`.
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

/// What removing the missing signatures `sig_ids` of `system` together
/// takes, as a paste's Remove does (#84 §3, §6): one cascade removal from
/// every connection that claims one of them (every visible claimant of a
/// conflicting claim, spec #100 §9.6, and both entries of a hole the view
/// merges), with `system` as the anchor if no home is reached. IDs the
/// system doesn't have are left out; with none claimed it takes nothing.
pub fn missing_cascade(
    state: &MapState,
    system: SystemId,
    sig_ids: &BTreeSet<SigId>,
) -> Result<MissingCascade, CascadeError> {
    let signatures: BTreeMap<SigId, BTreeSet<ConnectionId>> = sig_ids
        .iter()
        .map(|sig_id| SignatureKey {
            system_id: system,
            sig_id: *sig_id,
        })
        .filter(|key| state.signatures.contains_key(key))
        .map(|key| {
            let claimed = with_merged_twins(state, crate::unknown::claimants(state, &key));
            (key.sig_id, claimed)
        })
        .collect();
    let starts = signatures.values().flatten().copied().collect();
    let cascade = cascade_removal_from(state, &starts, Some(system))?;
    Ok(MissingCascade {
        system,
        signatures,
        cascade,
    })
}

/// Which of a paste's missing signatures its Remove takes (#84 §6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PasteScope {
    /// Every one of them.
    #[default]
    All,
    /// Only those that take no systems (see [`sparing_signatures`]).
    OnlySparing,
}

impl PasteScope {
    /// Those of the missing signatures `sig_ids` of `system` this scope
    /// takes.
    pub fn signatures(
        self,
        state: &MapState,
        system: SystemId,
        sig_ids: &BTreeSet<SigId>,
    ) -> BTreeSet<SigId> {
        match self {
            Self::All => sig_ids.clone(),
            Self::OnlySparing => sparing_signatures(state, system, sig_ids),
        }
    }
}

/// Those of the missing signatures `sig_ids` of `system` that take no
/// systems: the unclaimed ones, and claimed ones whose far end is reached
/// another way. Removed together they still take none: claimed signatures
/// are added in sig ID order while the set taken stays empty, so of two
/// that each leave the other as the way round, only the first is in.
pub fn sparing_signatures(
    state: &MapState,
    system: SystemId,
    sig_ids: &BTreeSet<SigId>,
) -> BTreeSet<SigId> {
    let Ok(all) = missing_cascade(state, system, sig_ids) else {
        return BTreeSet::new();
    };
    let mut spared: BTreeSet<SigId> = BTreeSet::new();
    let mut starts: BTreeSet<ConnectionId> = BTreeSet::new();
    for (sig_id, claimed) in all.signatures {
        if claimed.is_empty() {
            spared.insert(sig_id);
            continue;
        }
        let mut tried = starts.clone();
        tried.extend(claimed);
        if cascade_removal_from(state, &tried, Some(system)).is_ok_and(|c| c.systems.is_empty()) {
            starts = tried;
            spared.insert(sig_id);
        }
    }
    spared
}

/// What removing a paste's missing signatures takes: see
/// [`missing_cascade`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingCascade {
    /// The system pasted into.
    pub system: SystemId,
    /// The missing signatures the system has, each with the connections on
    /// the map that claim it (none if it is unclaimed): every visible
    /// claimant, with its merged twin.
    pub signatures: BTreeMap<SigId, BTreeSet<ConnectionId>>,
    /// What they take together, starting from every claiming connection.
    pub cascade: Cascade,
}

impl MissingCascade {
    /// Whether any of the signatures is claimed, so removing them is a
    /// cascade removal and not a plain delete.
    pub fn claims_any(&self) -> bool {
        !self.cascade.starts.is_empty()
    }

    /// What removing them writes (#84 §3): marks on everything taken, and
    /// the deletion of every one of the signatures, claimed or not. In a
    /// loop, the signatures at the far ends are kept, as with the ×.
    pub fn removal(&self) -> Removal {
        Removal {
            systems: self.cascade.systems.clone(),
            connections: self.cascade.connections.clone(),
            signatures: self
                .signatures
                .keys()
                .map(|sig_id| SignatureKey {
                    system_id: self.system,
                    sig_id: *sig_id,
                })
                .collect(),
        }
    }
}

/// What a cascade removal writes, in one commit: a `removed_at` mark on
/// each system and connection, and the deletion of each signature.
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
    /// a connection that gave one up was hidden or shown again (#597).
    /// `None` for any other removal.
    pub after: Option<Heads>,
    /// Claims it cleared: each connection with the signature its end gave
    /// up. They are the old hole's when a founding signature is re-pointed,
    /// set to "Unknown" (which also clears those of hidden connections,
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
    /// For one that was removed or shown, the fields the edit cleared or overwrote,
    /// as they were: undo writes back each that still holds what the edit
    /// left there.
    pub fields: Option<ConnectionFields>,
    /// The document just after the edit, to tell what has been written on
    /// it since.
    pub after: Heads,
}

/// What a system or connection an edit put on the map was before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddedFrom {
    /// Not on the map at all.
    Absent,
    /// On the map, removed at this time (ADR 0011). Undo marks it with the
    /// same time.
    Removed(Timestamp),
    /// On the map and shown: the edit only started it afresh (switching a
    /// founding signature to none, #397). Undo writes no mark.
    Shown,
}

impl AddedFrom {
    /// The time undo marks it removed with: the mark it had, or, for one
    /// that wasn't on the map, `undone`'s time. `None` for one that was
    /// shown, which stays.
    pub fn mark(self, undone: Timestamp) -> Option<Timestamp> {
        match self {
            AddedFrom::Absent => Some(undone),
            AddedFrom::Removed(at) => Some(at),
            AddedFrom::Shown => None,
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

impl Cascade {
    /// What removing the connection itself writes (the Connection panel's
    /// Remove, #84 §3): marks on everything taken, `start` included, and the
    /// deletion of every signature `start` claims in a surviving end.
    pub fn removing_connection(&self, state: &MapState) -> Removal {
        let claimed = self
            .starts
            .iter()
            .filter_map(|start| state.connections.get(start))
            .flat_map(|c| {
                self.surviving_ends.iter().filter_map(move |&end| {
                    let sig_id = c.wormhole_in(end)?.sig_id?;
                    Some(SignatureKey {
                        system_id: end,
                        sig_id,
                    })
                })
            })
            .filter(|key| state.signatures.contains_key(key))
            .collect();
        Removal {
            systems: self.systems.clone(),
            connections: self.connections.clone(),
            signatures: claimed,
        }
    }

    /// What removing claimed signature `key` writes (#84 §3): marks on
    /// everything taken, `start` included, and the deletion of that one
    /// signature. In a loop, the signature `start` claims at its other end
    /// is kept, for a paste there to offer.
    pub fn removing_signature(&self, key: SignatureKey) -> Removal {
        Removal {
            systems: self.systems.clone(),
            connections: self.connections.clone(),
            signatures: BTreeSet::from([key]),
        }
    }
}

/// Whether connection `c` is on the map as shown: not removed, and neither
/// end removed (ADR 0011).
pub fn is_shown(state: &MapState, c: &Connection) -> bool {
    let removed = |id: SystemId| {
        state
            .systems
            .get(&id)
            .is_some_and(|s| s.removed_at.is_some())
    };
    c.removed_at.is_none() && !removed(c.id.low()) && !removed(c.id.high())
}

/// Whether `system` stands alone on the map: it isn't removed, a home or
/// pinned, and no connection at it is shown. Such a system can be removed by
/// itself (#582): nothing else takes it off the view.
pub fn stands_alone(state: &MapState, system: SystemId) -> bool {
    let home = state.homes.as_ref().is_some_and(|h| h.contains(system));
    !home
        && state
            .systems
            .get(&system)
            .is_some_and(|s| s.removed_at.is_none() && !s.pinned)
        && !state
            .connections
            .values()
            .any(|c| (c.id.low() == system || c.id.high() == system) && is_shown(state, c))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    /// Over open connections only.
    Open,
    /// Over every connection, collapsed included.
    Any,
}

/// The shown connections other than the starting ones.
struct Graph<'a> {
    edges: Vec<&'a Connection>,
    neighbours: BTreeMap<SystemId, Vec<(SystemId, bool)>>,
}

impl<'a> Graph<'a> {
    fn new(state: &'a MapState, starts: &BTreeSet<ConnectionId>) -> Result<Self, CascadeError> {
        if let Some(&hidden) = starts.iter().find(|start| {
            !state
                .connections
                .get(start)
                .is_some_and(|c| is_shown(state, c))
        }) {
            return Err(CascadeError::NotShown(hidden));
        }
        let edges: Vec<&Connection> = state
            .connections
            .values()
            .filter(|c| !starts.contains(&c.id) && is_shown(state, c))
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
