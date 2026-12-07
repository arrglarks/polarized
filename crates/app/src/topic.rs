//! What the UI sees: state topics and notices (ADR 0008).
//!
//! Each **topic** is one type that is at once the payload of its typed event
//! and the return value of its `get_*` command, and it always carries the
//! topic's **whole** value. A push replaces the last one, so a missed or
//! reordered push does no harm. The UI starts listening, then calls `get_*`.
//!
//! # Adding a topic
//!
//! 1. Define its type here with
//!    `#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]`. The event
//!    name is the type name in kebab case.
//! 2. Build its value in [`Shell`](crate::Shell) from the model there, add a
//!    `get_*` method, and push it with `self.sink.emit(&value)` wherever the
//!    value can change (while holding the model lock, so pushes keep order).
//! 3. Add a `get_*` command in `commands.rs`, and register the command and the
//!    event in [`crate::specta_builder`].
//! 4. Regenerate `ui/src/lib/bindings.ts` (see the crate docs) and subscribe
//!    in the UI with `topic(events.x, commands.getX)` from `ui/src/lib/topic.ts`.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

/// A map ID as the UI sees it: 32 lowercase hex digits.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(transparent)]
#[specta(transparent)]
pub struct MapId(String);

impl MapId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Any string, as the UI might send it. Whether it is a map ID is checked
/// when a command uses it.
impl From<String> for MapId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl From<polarized_runtime::MapId> for MapId {
    fn from(id: polarized_runtime::MapId) -> Self {
        Self(id.to_string())
    }
}

/// Topic `installation`: installation-wide state. Tor status joins it in M2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct Installation {
    /// The map shown in the main view, or `null` when there are no maps.
    pub active_map: Option<MapId>,
}

/// Topic `maps`: every map this installation is in, ordered by name
/// (ignoring case). Peer and sync fields join it in M2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct Maps {
    pub maps: Vec<MapEntry>,
}

/// One map in the [`Maps`] topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct MapEntry {
    pub map_id: MapId,
    pub name: String,
    /// Whether this is the active map. Exactly one entry is active when there
    /// are any maps.
    pub active: bool,
}

/// A one-off message for the user, not state: shown once and forgotten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
#[serde(tag = "kind")]
pub enum Notice {
    /// Something that wasn't the direct result of a command went wrong.
    BackgroundFailure { message: String },
}

/// An EVE character ID. A `number` in TypeScript: IDs are far below 2^53.
///
/// Specta exports 64-bit integers as `bigint` (which JSON can't carry) and
/// `f64` as `number | null`, so the TypeScript shape is borrowed from `u32`,
/// which is a plain `number`. The JSON is the full 64-bit value. `UtcMillis`
/// does the same; reuse the trick for other 64-bit numbers the UI sees.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type,
)]
#[serde(transparent)]
#[specta(transparent = false, type = u32)]
pub struct CharacterId(pub u64);

/// A moment as Unix milliseconds (UTC). A `number` in TypeScript.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Type)]
#[serde(transparent)]
#[specta(transparent = false, type = u32)]
pub struct UtcMillis(pub i64);

/// Topic `characters`: every character logged in on this installation,
/// ordered by name (ignoring case). Per-map switches join it with
/// auto-mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct Characters {
    pub characters: Vec<CharacterEntry>,
}

/// One character in the [`Characters`] topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CharacterEntry {
    pub character_id: CharacterId,
    pub name: String,
    pub status: CharacterStatus,
}

/// How a character is doing. Trouble is state, not a notice, so it stays
/// visible until it's fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum CharacterStatus {
    Ok,
    /// The login has expired or was revoked: log in again.
    TokenExpired,
    /// ESI or EVE SSO failed; it is tried again at `retry_at`.
    EsiError {
        retry_at: UtcMillis,
    },
    /// The character isn't logged in to the game.
    Offline,
}

impl From<polarized_esi::CharacterState> for CharacterEntry {
    fn from(c: polarized_esi::CharacterState) -> Self {
        use polarized_esi::CharacterStatus as Esi;
        Self {
            character_id: CharacterId(c.id),
            name: c.name,
            status: match c.status {
                Esi::Ok => CharacterStatus::Ok,
                Esi::TokenExpired => CharacterStatus::TokenExpired,
                Esi::EsiError { retry_at } => CharacterStatus::EsiError {
                    retry_at: UtcMillis(retry_at),
                },
                Esi::Offline => CharacterStatus::Offline,
            },
        }
    }
}
