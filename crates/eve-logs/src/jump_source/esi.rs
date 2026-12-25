//! ESI's half of a jump source: what ESI says about the character, and what
//! becomes of it.

use std::time::SystemTime;

use polarized_core::SystemId;
use polarized_esi::{Jump, LocationAnswer};

use super::{JumpSource, Outcome};

/// What ESI has said so far.
#[derive(Debug, Default)]
pub(super) struct Esi {
    /// The system it last named.
    pub(super) location: Option<SystemId>,
}

impl JumpSource {
    pub(super) fn esi_answered(&mut self, answer: LocationAnswer) -> Vec<Outcome> {
        self.esi.location = Some(SystemId(answer.solar_system_id));
        Vec::new()
    }

    pub(super) fn esi_jumped(&mut self, jump: Jump, now: SystemTime) -> Vec<Outcome> {
        if self.log.is_source {
            // The log reports the character's jumps, never both (ADR 0021).
            return Vec::new();
        }
        let Jump {
            from,
            to,
            respawned,
            character_id: _,
        } = jump;
        // The answers have already moved it, perhaps further on.
        vec![if respawned {
            Outcome::Respawned { to: SystemId(to) }
        } else {
            Outcome::Jumped {
                from: SystemId(from),
                to: SystemId(to),
                at: now,
            }
        }]
    }
}
