//! A held jump: a logged change of system that may have been a respawn, and
//! how it is settled (section 3 of #541).

use std::time::{Duration, SystemTime};

use polarized_core::{Space, SystemId, classify};
use polarized_esi::CAPSULE_TYPE_IDS;

use super::{JumpSource, Outcome, Settlement};

/// The longest a change is held.
const LONGEST_HOLD: Duration = Duration::from_secs(30);
/// The end of a hold in which ESI must have been asked for an answer that
/// counts then. Without one, ESI is silent.
const LAST_WORD: Duration = Duration::from_secs(10);

/// The change of system being held. There is at most one: the next logged
/// change settles it (H6).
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
    pub(super) fn settle_by_esi(&mut self) -> Option<Outcome> {
        let held = self.held?;
        let answer = self.esi.last?;
        // A new file may have moved the log on without settling it (J2).
        if self.esi.location() != Some(held.to) || self.log.last != Some(held.to) {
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

    /// Settles the held jump if it has been held for as long as it may be
    /// and ESI is silent about it (H4).
    pub(super) fn settle_by_silence(&mut self, now: SystemTime) -> Option<Outcome> {
        let held = self.held?;
        let ends = held.read_at + LONGEST_HOLD;
        // If ESI contradicts the log, the jump stays held for now (H5).
        if now < ends || self.esi_contradicts_log(ends - LAST_WORD) {
            return None;
        }
        if held.from_dock {
            self.settle(Settlement::Respawned)
        } else {
            self.settle_as_jump()
        }
    }

    /// Whether ESI's last answer was asked for at `since` or later and names
    /// another system than the log.
    fn esi_contradicts_log(&self, since: SystemTime) -> bool {
        self.esi.last.is_some_and(|answer| {
            let system = SystemId(answer.solar_system_id);
            answer.asked_at >= since
                && self.log.last != Some(system)
                // The log says "Unknown" there, which is no disagreement
                // (J4).
                && classify(system) != Space::Abyssal
        })
    }

    /// Settles the held jump, if there is one, as a jump.
    pub(super) fn settle_as_jump(&mut self) -> Option<Outcome> {
        let at = self.held?.at;
        self.settle(Settlement::Jumped { at })
    }

    /// Settles the held jump, if there is one.
    fn settle(&mut self, how: Settlement) -> Option<Outcome> {
        let Held { from, to, .. } = self.held.take()?;
        Some(Outcome::Settled { from, to, how })
    }
}
