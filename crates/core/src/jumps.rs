//! **Jumps away**: how far a system is from a character on the map (spec
//! #382 §8.2). It counts the map's own connections, never stargates.

use std::collections::{BTreeMap, VecDeque};

use crate::cascade::is_shown;
use crate::document::MapState;
use crate::hole::merged_twin;
use crate::system::SystemId;

/// Every system that open connections lead to from `from`, with the fewest
/// of them it takes: `from` itself is at 0. A connection is open while it
/// is shown and not collapsed, whatever its life, mass, size or source.
/// Whether `from` is on the map at all is the caller's to know.
pub fn jumps_from(state: &MapState, from: SystemId) -> BTreeMap<SystemId, u32> {
    let mut neighbours: BTreeMap<SystemId, Vec<SystemId>> = BTreeMap::new();
    for c in state.connections.values().filter(|c| is_shown(state, c)) {
        // The view shows a connection recorded as two entries collapsed if
        // either is.
        let twin = merged_twin(state, &c.id).and_then(|id| state.connections.get(&id));
        if c.is_collapsed() || twin.is_some_and(|twin| twin.is_collapsed()) {
            continue;
        }
        neighbours.entry(c.id.low()).or_default().push(c.id.high());
        neighbours.entry(c.id.high()).or_default().push(c.id.low());
    }
    let mut jumps = BTreeMap::from([(from, 0)]);
    let mut queue = VecDeque::from([(from, 0)]);
    while let Some((system, away)) = queue.pop_front() {
        for &next in neighbours.get(&system).into_iter().flatten() {
            jumps.entry(next).or_insert_with(|| {
                queue.push_back((next, away + 1));
                away + 1
            });
        }
    }
    jumps
}
