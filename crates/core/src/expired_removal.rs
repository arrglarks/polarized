//! The option **Remove expired connections automatically** (#720): which
//! connections a map that has it on no longer keeps, and what goes with each.
//!
//! Each map has a shared switch, [`RemoveExpiredSwitch`]: absent means off.
//! While it is on, every running app removes what is due
//! ([`plan_expired_removal`]) with [`MapDocument::remove_expired`]. That goes
//! by the map and the clock alone, in hidden chains too, never by what is
//! showing or who is online. So every member writes the same, whichever of
//! them does it and when.
//!
//! # What is due
//!
//! A connection on the map is due from the time it dies ([`dies_at`]): when it
//! is Expired, or has outlived every hole type if nothing says how long it
//! lives. A collapsed one is due when it would have been had nobody reported
//! the collapse. One recorded as two entries is judged as one hole.
//!
//! An imported connection that its own retirement judges by the clock
//! ([`plan_retirement`](crate::plan_retirement)) is left to that, which keeps
//! the signatures a member edited. That leaves the collapsed ones, and those
//! that nothing seen on them gives a lifetime.
//!
//! # What goes
//!
//! What a removal by hand takes: the connection with its merged twin, and the
//! signatures it claims at both ends, except one that another connection still
//! on the map claims. No system goes. Its `removed_at` is the time it died.
//!
//! [`MapDocument::remove_expired`]: crate::MapDocument::remove_expired

use std::collections::BTreeSet;

use crate::hole::{connections_on_map, hole_of, is_listed, joining};
use crate::removal::removal_of;
use crate::wormhole::{WormholeData, dies_at, seen_estimate};
use crate::{Connection, ConnectionId, MapState, Removal, Timestamp, entry_of};

/// The map's switch for removing expired connections automatically:
/// `remove_expired` and `remove_expired_changed_at` at the document's root.
/// Absent means off, with no change time. Any member can flip it for everyone;
/// concurrent flips are last-write-wins.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RemoveExpiredSwitch {
    pub on: bool,
    /// When a member last flipped it, if ever.
    pub changed_at: Option<Timestamp>,
}

/// One connection that is due, and what goes with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpiredRemoval {
    /// The connection, as the view lists it.
    pub connection: ConnectionId,
    /// When it died: its `removed_at`.
    pub at: Timestamp,
    pub removal: Removal,
}

/// What [`plan_expired_removal`] worked out.
#[derive(Debug, Clone, PartialEq)]
pub struct ExpiredRemovalPlan {
    /// What goes, in the order the connections died.
    pub removals: Vec<ExpiredRemoval>,
    /// The map without it.
    pub after: MapState,
}

/// What is due in `state` at `now`, whether the map has the option on or not.
pub fn plan_expired_removal(
    state: &MapState,
    data: &impl WormholeData,
    now: Timestamp,
) -> ExpiredRemovalPlan {
    let due = |hole: Connection| {
        let at = dies_at(&hole, data);
        (at <= now && !retires_by_clock(&hole, data, now)).then_some((at, hole.id))
    };
    let mut after = state.clone();
    let mut queue: BTreeSet<_> = connections_on_map(state).filter_map(due).collect();
    let mut removals = Vec::new();
    while let Some((at, connection)) = queue.pop_first() {
        let removal = removal_of(&after, [connection]);
        for id in &removal.connections {
            if let Some(c) = after.connections.get_mut(id) {
                c.removed_at = Some(at);
            }
        }
        for key in &removal.signatures {
            after.signatures.remove(key);
        }
        removals.push(ExpiredRemoval {
            connection,
            at,
            removal,
        });
        // With one of a pair's connections gone, two of its entries can be one
        // hole that were two until now.
        queue.retain(|(_, id)| !id.same_pair(&connection));
        queue.extend(
            joining(&after, connection.low(), connection.high())
                .filter(|c| is_listed(&after, &c.id))
                .map(|c| hole_of(&after, c))
                .filter_map(due),
        );
    }
    ExpiredRemovalPlan { removals, after }
}

/// Whether `hole` is an imported connection whose own retirement goes by its
/// estimate. A collapsed one has none.
fn retires_by_clock(hole: &Connection, data: &impl WormholeData, now: Timestamp) -> bool {
    entry_of(hole).is_some() && seen_estimate(hole, data, now).is_some()
}
