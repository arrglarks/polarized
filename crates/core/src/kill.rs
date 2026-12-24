//! A **kill** as zKillboard published it (spec #382 §3–4).
//!
//! Kills are held in memory and passed between members, and are never part
//! of the map document (ADR 0019).
//!
//! How a [`Kill`] serialises is part of the peer protocol: a change to its
//! fields, their order or their types takes new protocol versions.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{SystemId, Timestamp};

/// How long a kill is **recent**, from its own time and however late it
/// arrives: the same for every member.
pub const RECENT_KILL: Duration = Duration::from_secs(3 * 3600);

/// The game's own ID for a kill, the same on every killboard. Repeats of a
/// kill are recognised by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct KillmailId(pub u64);

/// One kill: what members share of it. It names no pilot, corporation or
/// alliance (ADR 0019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kill {
    pub id: KillmailId,
    pub system: SystemId,
    /// When it happened, which can be long before it was published.
    /// The game gives it in whole seconds, and so it is sent.
    #[serde(with = "whole_seconds")]
    pub killed_at: Timestamp,
    /// The type of what was destroyed: a ship, capsule, structure or
    /// deployable.
    pub ship_type: u32,
    /// Whether only NPCs did it, by zKillboard's mark.
    pub npc_only: bool,
    /// zKillboard's value of it in whole ISK, if it gave one.
    pub isk: Option<u64>,
}

/// The highest killmail ID and ISK value a kill can have: the highest
/// whole number the UI tells apart from the next one, 2^53 - 1. Real ones
/// are nowhere near it.
const MOST: u64 = (1 << 53) - 1;

impl Kill {
    /// Whether its numbers can be a real kill's. One that another member
    /// made up may have others, which the UI and zKillboard's links can't
    /// carry.
    pub fn is_plausible(&self) -> bool {
        self.id.0 <= MOST && self.isk.is_none_or(|isk| isk <= MOST)
    }

    /// Whether it is recent at `at`: at most [`RECENT_KILL`] old. One dated
    /// after `at` is too.
    pub fn is_recent_at(&self, at: Timestamp) -> bool {
        let age = at.0.saturating_sub(self.killed_at.0);
        u128::try_from(age).unwrap_or(0) <= RECENT_KILL.as_millis()
    }
}

/// A time as whole seconds since 1970 in a `u32`, which lasts until 2106.
/// One outside that becomes the nearest that fits.
mod whole_seconds {
    use serde::{Deserialize, Deserializer, Serializer};

    use crate::Timestamp;

    pub fn serialize<S: Serializer>(at: &Timestamp, to: S) -> Result<S::Ok, S::Error> {
        let seconds = at.0.div_euclid(1000).clamp(0, i64::from(u32::MAX));
        to.serialize_u32(u32::try_from(seconds).expect("clamped"))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Timestamp, D::Error> {
        let seconds = u32::deserialize(from)?;
        Ok(Timestamp(i64::from(seconds) * 1000))
    }
}
