//! Who wrote something to the map.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A member's Automerge actor ID: the bytes the member writes its changes under.
///
/// It is random, created once per member (one installation's place in one
/// map), and passed in by the caller. `core` never derives it from anything
/// machine-wide, so actor IDs can't link one installation's maps (ADR 0004).
///
/// Authorship is unsigned: it helps a group spot a vandal but proves nothing.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ActorId(pub Vec<u8>);

/// Lowercase hex, the same way Automerge displays actor IDs.
impl fmt::Display for ActorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}
