//! A **kill** as zKillboard published it (spec #382 §3–4).
//!
//! Kills are held in memory and passed between members, and are never part
//! of the map document (ADR 0019).

use std::time::Duration;

use crate::{SystemId, Timestamp};

/// How long a kill is **recent**, from its own time and however late it
/// arrives: the same for every member.
pub const RECENT_KILL: Duration = Duration::from_secs(3 * 3600);

/// The game's own ID for a kill, the same on every killboard. Repeats of a
/// kill are recognised by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KillmailId(pub u64);

/// One kill: what members share of it. It names no pilot, corporation or
/// alliance (ADR 0019).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kill {
    pub id: KillmailId,
    pub system: SystemId,
    /// When it happened, which can be long before it was published.
    pub killed_at: Timestamp,
    /// The type of what was destroyed: a ship, capsule, structure or
    /// deployable.
    pub ship_type: u32,
    /// Whether only NPCs did it, by zKillboard's mark.
    pub npc_only: bool,
    /// zKillboard's value of it in whole ISK, if it gave one.
    pub isk: Option<u64>,
}

impl Kill {
    /// Whether it is recent at `at`: at most [`RECENT_KILL`] old. One dated
    /// after `at` is too.
    pub fn is_recent_at(&self, at: Timestamp) -> bool {
        let age = at.0.saturating_sub(self.killed_at.0);
        u128::try_from(age).unwrap_or(0) <= RECENT_KILL.as_millis()
    }
}
