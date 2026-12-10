//! One hole recorded as two connections (ADR 0010, spec #100 §7.3): a
//! pair's bare connection and its only signature-keyed one are shown as one
//! hole, unless they have different sigs claimed on the same side. This is a
//! rule for reading only; nothing is written.

use crate::cascade::is_shown;
use crate::connection::{Connection, ConnectionId, Report, Wormhole};
use crate::document::MapState;

/// The connection shown as one hole with `id`, if any: for a pair's bare
/// connection, its only shown signature-keyed one; for that signature-keyed
/// one, the bare one. Both must be shown and not have different sigs claimed
/// on the same side.
pub fn merged_twin(state: &MapState, id: &ConnectionId) -> Option<ConnectionId> {
    let shown = |id: &ConnectionId| state.connections.get(id).filter(|c| is_shown(state, c));
    let this = shown(id)?;
    let bare = shown(&ConnectionId::new(id.low(), id.high()).ok()?)?;
    let mut keyed = state.connections.values().filter(|c| {
        c.id.founding_signature().is_some()
            && (c.id.low(), c.id.high()) == (id.low(), id.high())
            && is_shown(state, c)
    });
    let only = keyed.next()?;
    if keyed.next().is_some() || !agree(bare, only) {
        return None;
    }
    Some(if this.id == bare.id { only.id } else { bare.id })
}

/// The one hole that bare connection `a` and its signature-keyed twin `b`
/// (in either order) are shown as: the signature-keyed ID, the earliest first
/// seen, each side's sig and hole type from whichever has one, the newest
/// EOL and mass reports, and the earliest collapse.
pub fn merged_hole(a: &Connection, b: &Connection) -> Connection {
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
        eol: newest(&keyed.eol, &bare.eol),
        mass: newest(&keyed.mass, &bare.mass),
        collapsed: match (&keyed.collapsed, &bare.collapsed) {
            (Some(k), Some(b)) => Some(if b.at < k.at { b } else { k }.clone()),
            (k, b) => k.clone().or_else(|| b.clone()),
        },
        removed_at: None,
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
