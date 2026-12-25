//! The log's half of a jump source: what the character's Local chat log
//! says, and what becomes of it.

use std::time::SystemTime;

use polarized_core::{SystemId, can_respawn_in};

use super::{JumpSource, Outcome};
use crate::log_reader::{Arrival, LineKind, LogNews, Place};

/// What the log has said so far.
#[derive(Debug, Default)]
pub(super) struct Log {
    /// Whether the character's jumps are taken from it: from the first
    /// system it names.
    pub(super) is_source: bool,
    /// The system it says the character is in, once a line was written
    /// since Polarized began to follow it. The lines from before may be from
    /// a session that has ended (J2).
    pub(super) location: Option<SystemId>,
    /// The system the last arrival named: where a jump to the next one
    /// starts. `None` if there is none, or if it named no known system.
    last: Option<SystemId>,
}

impl JumpSource {
    pub(super) fn log_told(&mut self, news: LogNews, now: SystemTime) -> Vec<Outcome> {
        match news {
            LogNews::Arrived(arrival) => self.log_arrived(arrival, now),
            // For now, ESI doesn't take over.
            LogNews::Trouble | LogNews::TroubleOver => Vec::new(),
        }
    }

    fn log_arrived(&mut self, arrival: Arrival, now: SystemTime) -> Vec<Outcome> {
        let log = &mut self.log;
        let to = match arrival.place {
            Place::System(system) => system,
            // The character is still shown where it was.
            Place::Unknown | Place::Unusable => {
                log.last = None;
                return Vec::new();
            }
        };
        log.is_source = true;
        let from = log.last.replace(to);
        match arrival.kind {
            LineKind::Old => {
                log.location = None;
                return Vec::new();
            }
            LineKind::StartsFile => {
                log.location = Some(to);
                return Vec::new();
            }
            LineKind::Next => log.location = Some(to),
        }
        match from {
            // Nobody respawns there (H1).
            Some(from) if from != to && !can_respawn_in(to) => vec![Outcome::Jumped {
                from,
                to,
                // The line's own time, but this computer's clock may be
                // behind (J3).
                at: arrival.at.min(now),
            }],
            // Into known space or Thera it may have been a respawn. For
            // now, only the character moves.
            _ => Vec::new(),
        }
    }
}
