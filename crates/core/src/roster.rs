//! The roster: every character switched on in the map (ADR 0017).

use serde::{Deserialize, Serialize};

use crate::time::Timestamp;

/// One character on the map's roster.
///
/// Written once, by the member the character belongs to. It says nothing
/// about what the character is doing: that is presence, which never goes in
/// the map. A character used by two members has an entry for each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RosterEntry {
    /// The EVE character ID.
    pub character_id: u64,
    /// The character's name when it joined.
    pub name: String,
    /// The member it belongs to: that member's onion address for this map.
    /// Unsigned, like everything in the map (ADR 0004).
    pub member: String,
    /// When it was first switched on in the map, by its member's clock.
    pub joined_at: Timestamp,
}
