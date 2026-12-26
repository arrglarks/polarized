//! A held jump: a logged change of system that may have been a respawn, and
//! how it is settled (section 3 of #541).

use std::time::SystemTime;

use polarized_core::SystemId;
use polarized_esi::CAPSULE_TYPE_IDS;

use super::{JumpSource, Outcome, Settlement, Source};

/// The change of system being held. There is at most one: the next to be held
/// settles it, if nothing else has (see [`JumpSource::settle_early`]).
#[derive(Debug, Clone, Copy)]
pub(super) struct Held {
    pub(super) from: SystemId,
    pub(super) to: SystemId,
    /// The time of the jump, if it was one.
    pub(super) at: SystemTime,
    /// When its line was read.
    pub(super) read_at: SystemTime,
    /// The character was last known to be docked in `from` (H4).
    pub(super) from_dock: bool,
}

impl JumpSource {
    /// Settles the held jump, if ESI's last answer can: it names the log's
    /// current system, and it and the ship are from after the change (H3).
    /// What the log said while ESI was the source doesn't count (C8).
    pub(super) fn settle_by_esi(&mut self) -> Option<Outcome> {
        let held = self.held?;
        let answer = self.esi.last?;
        // A new file may have moved the log on without settling it (J2). An
        // old log, in a folder chosen since, says nothing about now.
        let has_left =
            self.source == Source::Log && self.log.is_current && self.log.last != Some(held.to);
        if self.esi.location() != Some(held.to) || has_left {
            return None;
        }
        // ESI's own arrival there counts too, if that came first.
        let arrived = self.esi.arrived_at.unwrap_or(held.read_at);
        let since = held.read_at.min(arrived);
        if answer.asked_at < since {
            return None;
        }
        if !answer.docked {
            return self.settle_as_jump();
        }
        let ship = answer.ship.filter(|ship| ship.asked_at >= since)?;
        // Clones wake up docked, in a capsule (H2).
        if CAPSULE_TYPE_IDS.contains(&ship.type_id) {
            self.settle(Settlement::Respawned)
        } else {
            self.settle_as_jump()
        }
    }

    /// Settles the held jump, about which ESI was silent (H4).
    pub(super) fn settle_by_silence(&mut self) -> Option<Outcome> {
        if self.held?.from_dock {
            self.settle(Settlement::Respawned)
        } else {
            self.settle_as_jump()
        }
    }

    /// Settles the held jump, if there is one, before its 30 s are over, as
    /// another is to be held: by what ESI has said about it so far.
    pub(super) fn settle_early(&mut self) -> Option<Outcome> {
        let held = self.held?;
        if self.esi_names_another(held.to, held.read_at) {
            self.settle(Settlement::Dropped)
        } else {
            self.settle_by_silence()
        }
    }

    /// Settles the held jump, if there is one, as a jump.
    pub(super) fn settle_as_jump(&mut self) -> Option<Outcome> {
        let at = self.held?.at;
        self.settle(Settlement::Jumped { at })
    }

    /// Settles the held jump, if there is one.
    pub(super) fn settle(&mut self, how: Settlement) -> Option<Outcome> {
        let Held { from, to, .. } = self.held.take()?;
        Some(Outcome::Settled { from, to, how })
    }
}
