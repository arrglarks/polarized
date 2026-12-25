//! ESI's half of a jump source: what ESI says about the character, and what
//! becomes of it.

use std::time::SystemTime;

use polarized_core::SystemId;
use polarized_esi::{Jump, LocationAnswer};

use super::{JumpSource, Outcome};

/// What ESI has said so far.
#[derive(Debug, Default)]
pub(super) struct Esi {
    /// Its last answer.
    pub(super) last: Option<LocationAnswer>,
    /// The last one that named another system than that.
    before: Option<LocationAnswer>,
    /// When it was asked for the answer in which it saw the character's
    /// arrival in the system it last named. `None` if it saw no arrival, or
    /// one the log has already left again (C1).
    pub(super) arrived_at: Option<SystemTime>,
}

impl Esi {
    /// The system it last named.
    pub(super) fn location(&self) -> Option<SystemId> {
        self.last.map(|answer| SystemId(answer.solar_system_id))
    }

    /// Its last answer that named `system`, if it is recent enough to
    /// remember.
    pub(super) fn last_in(&self, system: SystemId) -> Option<LocationAnswer> {
        let mut answers = [self.last, self.before].into_iter().flatten();
        answers.find(|answer| SystemId(answer.solar_system_id) == system)
    }

    /// The log says that the character has left `system`. If ESI still names
    /// it, that is no news about a later visit.
    pub(super) fn log_left(&mut self, system: SystemId) {
        if self.location() == Some(system) {
            self.arrived_at = None;
        }
    }
}

impl JumpSource {
    pub(super) fn esi_answered(&mut self, answer: LocationAnswer) -> Vec<Outcome> {
        let system = SystemId(answer.solar_system_id);
        let late = self.log.left.contains(&system);
        if self.esi.location().is_some_and(|before| before != system) {
            self.esi.before = self.esi.last;
            self.esi.arrived_at = (!late).then_some(answer.asked_at);
        }
        self.esi.last = Some(answer);
        if self.log.last == Some(system) && !late {
            // It has caught up with the log.
            self.log.left.clear();
        }
        self.settle_by_esi().into_iter().collect()
    }

    pub(super) fn esi_jumped(&mut self, jump: Jump) -> Vec<Outcome> {
        if self.log.is_source {
            // The log reports the character's jumps, never both (ADR 0021).
            return Vec::new();
        }
        let Jump {
            from,
            to,
            respawned,
            seen_at,
            character_id: _,
        } = jump;
        // The answers have already moved it, perhaps further on.
        vec![if respawned {
            Outcome::Respawned { to: SystemId(to) }
        } else {
            Outcome::Jumped {
                from: SystemId(from),
                to: SystemId(to),
                at: seen_at,
            }
        }]
    }
}
