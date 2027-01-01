//! One connection recorded as two entries (ADR 0010, spec #100 §7.3): a
//! pair's bare connection and its only signature-keyed one are shown as one
//! connection, unless they have different sigs claimed on the same side.
//! This is a rule for reading only; nothing is written. The helpers here
//! are the shapes the rule takes everywhere else: the twin of an entry,
//! both entries of a merged connection, and listing it once.

use std::collections::BTreeSet;

use crate::connection::{Connection, ConnectionId, Report, Wormhole};
use crate::document::MapState;
use crate::removal::is_on_map;
use crate::system::SystemId;
use crate::time::Timestamp;
use crate::wormhole::{HoleSpawns, HoleTypes, SystemClasses, dies_at};

/// The entry shown as one connection with `id`, if any: for a pair's bare
/// connection, its only signature-keyed one on the map; for that
/// signature-keyed one, the bare one. Both must be on the map and not have
/// different sigs claimed on the same side.
pub fn merged_twin(state: &MapState, id: &ConnectionId) -> Option<ConnectionId> {
    let on_map = |id: &ConnectionId| state.connections.get(id).filter(|c| is_on_map(state, c));
    let this = on_map(id)?;
    let bare = on_map(&ConnectionId::new(id.low(), id.high()).ok()?)?;
    // A pair's entries are next to each other, the bare one first.
    let mut keyed = state
        .connections
        .range(bare.id..)
        .map(|(_, c)| c)
        .take_while(|c| c.id.same_pair(id))
        .filter(|c| c.id.founding_signature().is_some() && is_on_map(state, c));
    let only = keyed.next()?;
    if keyed.next().is_some() || !agree(bare, only) {
        return None;
    }
    Some(if this.id == bare.id { only.id } else { bare.id })
}

/// The entries of the connection `id` is shown as: `id`, then its
/// [`merged_twin`] if it has one.
pub fn with_merged_twin(state: &MapState, id: ConnectionId) -> Vec<ConnectionId> {
    std::iter::once(id).chain(merged_twin(state, &id)).collect()
}

/// The entries off the map that would be one connection with `id` if they came
/// back, as undoing their removal does (ADR 0011): entries of its pair that
/// [`merged_twin`] would pair with it then.
pub(crate) fn removed_twins(state: &MapState, id: ConnectionId) -> Vec<ConnectionId> {
    state
        .connections
        .values()
        .filter(|c| c.id != id && c.id.same_pair(&id) && !is_on_map(state, c))
        .filter(|c| {
            let mut restored = state.clone();
            if let Some(twin) = restored.connections.get_mut(&c.id) {
                twin.removed_at = None;
            }
            merged_twin(&restored, &id) == Some(c.id)
        })
        .map(|c| c.id)
        .collect()
}

/// The entry of the connection `id` is shown as that was founded on a
/// signature in `system` (ADR 0010), if either was.
pub fn founded_in(state: &MapState, id: ConnectionId, system: SystemId) -> Option<ConnectionId> {
    with_merged_twin(state, id).into_iter().find(|h| {
        h.founding_signature()
            .is_some_and(|f| f.system_id == system)
    })
}

/// Every entry of the connections `ids` are shown as: each of them, with
/// its [`merged_twin`] if it has one.
pub fn with_merged_twins(
    state: &MapState,
    ids: impl IntoIterator<Item = ConnectionId>,
) -> BTreeSet<ConnectionId> {
    ids.into_iter()
        .flat_map(|id| with_merged_twin(state, id))
        .collect()
}

/// Whether `a` and `b` are shown as one connection: the same entry, or
/// merged twins.
pub fn same_connection(state: &MapState, a: &ConnectionId, b: &ConnectionId) -> bool {
    a == b || merged_twin(state, a).as_ref() == Some(b)
}

/// The ID the view lists entry `id` under: its signature-keyed twin for the
/// bare entry of a merged connection, else `id` itself.
pub fn listed_as(state: &MapState, id: ConnectionId) -> ConnectionId {
    match merged_twin(state, &id) {
        Some(twin) if id.founding_signature().is_none() => twin,
        _ => id,
    }
}

/// Whether the view lists entry `id` itself: false only for the bare entry
/// of a merged connection, which is listed under its twin ([`listed_as`]).
pub fn is_listed(state: &MapState, id: &ConnectionId) -> bool {
    listed_as(state, *id) == *id
}

/// The hole that entry `c` records, as one connection: [`merged_connection`] of
/// it and its [`merged_twin`] if it has one, else `c` itself.
pub fn hole_of(state: &MapState, c: &Connection) -> Connection {
    match merged_twin(state, &c.id).and_then(|twin| state.connections.get(&twin)) {
        Some(twin) => merged_connection(c, twin),
        None => c.clone(),
    }
}

/// Every connection on the map, with one recorded as two entries listed once,
/// as one hole. In ID order. The view and routes both go by these, so that they
/// agree.
pub fn connections_on_map(state: &MapState) -> impl Iterator<Item = Connection> {
    listed_of(state, state.connections.values())
}

/// Those of `entries` that are on the map and listed ([`is_listed`]), each as
/// one hole.
fn listed_of<'a>(
    state: &'a MapState,
    entries: impl Iterator<Item = &'a Connection>,
) -> impl Iterator<Item = Connection> {
    entries
        .filter(|c| is_on_map(state, c) && is_listed(state, &c.id))
        .map(|c| hole_of(state, c))
}

/// The connections between `system` and `target` that "Leads to" from a
/// signature in `system` can claim at `at` (spec #100 §5.2): connections on the
/// map of that pair whose end in `system` has no sig claimed and holds no
/// founding signature. A dead one isn't among them, as a new hole replaces it
/// (D29 of #745); a collapsed one is. A merged connection is listed once, by
/// its signature-keyed ID. In ID order.
pub fn open_connections(
    state: &MapState,
    system: SystemId,
    target: SystemId,
    at: Timestamp,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Vec<ConnectionId> {
    let mut open = open_ends(state, system, target);
    if !open.is_empty() {
        let dead = dead_between(state, system, target, at, data);
        open.retain(|id| !dead.contains(id));
    }
    open
}

/// [`open_connections`], dead ones included.
pub(crate) fn open_ends(state: &MapState, system: SystemId, target: SystemId) -> Vec<ConnectionId> {
    let Ok(pair) = ConnectionId::new(system, target) else {
        return Vec::new();
    };
    let of_pair = (state.connections.values()).filter(|c| c.id.same_pair(&pair));
    listed_of(state, of_pair)
        .filter(|c| {
            c.wormhole_in(system).is_some_and(|w| w.sig_id.is_none())
                && c.id
                    .founding_signature()
                    .is_none_or(|f| f.system_id != system)
        })
        .map(|c| c.id)
        .collect()
}

/// Every entry on the map that joins `a` and `b`, in ID order, so the pair's
/// bare one first.
pub(crate) fn joining(
    state: &MapState,
    a: SystemId,
    b: SystemId,
) -> impl Iterator<Item = &Connection> {
    let pair = ConnectionId::new(a, b).ok();
    (state.connections.values())
        .filter(move |c| pair.is_some_and(|pair| c.id.same_pair(&pair)))
        .filter(|c| is_on_map(state, c))
}

/// The entries of every connection between `a` and `b` that is on the map and
/// dead at `at` ([`dies_at`]), a merged hole judged as one. It goes by the map
/// and `at` alone, in hidden chains too.
pub(crate) fn dead_between(
    state: &MapState,
    a: SystemId,
    b: SystemId,
    at: Timestamp,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> BTreeSet<ConnectionId> {
    joining(state, a, b)
        .filter(|c| at >= dies_at(&hole_of(state, c), data))
        .map(|c| c.id)
        .collect()
}

/// The one connection that bare entry `a` and its signature-keyed twin `b`
/// (in either order) are shown as: the signature-keyed ID, the earliest first
/// seen, each side's sig and hole type from whichever has one, the newest
/// EOL and mass reports (an EOL report by [`Report::cmp_latest`]), and the
/// earliest collapse.
pub fn merged_connection(a: &Connection, b: &Connection) -> Connection {
    let (keyed, bare) = if a.id.founding_signature().is_some() {
        (a, b)
    } else {
        (b, a)
    };
    let side = |k: &Wormhole, b: &Wormhole| Wormhole {
        sig_id: k.sig_id.or(b.sig_id),
        hole_type: k.hole_type.clone().or_else(|| b.hole_type.clone()),
    };
    Connection {
        id: keyed.id,
        low_wormhole: side(&keyed.low_wormhole, &bare.low_wormhole),
        high_wormhole: side(&keyed.high_wormhole, &bare.high_wormhole),
        first_seen: keyed.first_seen.min(bare.first_seen),
        eol: match (&keyed.eol, &bare.eol) {
            (Some(k), Some(b)) => Some(std::cmp::max_by(k.clone(), b.clone(), |x, y| {
                x.cmp_latest(y)
            })),
            (k, b) => k.clone().or_else(|| b.clone()),
        },
        mass: newest(&keyed.mass, &bare.mass),
        size: keyed.size.or(bare.size),
        collapsed: match (&keyed.collapsed, &bare.collapsed) {
            (Some(k), Some(b)) => Some(if b.at < k.at { b } else { k }.clone()),
            (k, b) => k.clone().or_else(|| b.clone()),
        },
        removed_at: None,
        source: keyed.source.clone().or_else(|| bare.source.clone()),
        source_off_at: keyed.source_off_at.or(bare.source_off_at),
        markers: if keyed.source.is_some() || bare.source.is_none() {
            keyed.markers.clone()
        } else {
            bare.markers.clone()
        },
        source_eol_at: keyed.source_eol_at.or(bare.source_eol_at),
    }
}

/// Whether two connections of one pair have no side with different sigs
/// claimed.
fn agree(a: &Connection, b: &Connection) -> bool {
    let same = |x: &Wormhole, y: &Wormhole| match (x.sig_id, y.sig_id) {
        (Some(x), Some(y)) => x == y,
        _ => true,
    };
    same(&a.low_wormhole, &b.low_wormhole) && same(&a.high_wormhole, &b.high_wormhole)
}

fn newest<T: Clone>(a: &Option<Report<T>>, b: &Option<Report<T>>) -> Option<Report<T>> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if b.at > a.at { b } else { a }.clone()),
        (a, b) => a.clone().or_else(|| b.clone()),
    }
}
