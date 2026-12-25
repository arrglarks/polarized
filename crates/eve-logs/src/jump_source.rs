//! One character's jump source: a plain state machine, with no files,
//! network or clock.

use std::time::SystemTime;

use polarized_core::SystemId;
use polarized_esi::{Jump, LocationAnswer};

/// Decides where one character is and which of its changes of system are
/// jumps.
///
/// Give [`hear`](Self::hear) everything that is learned about the character,
/// in the order it is learned, with the time. It returns what happened.
/// Where the character is now and where its jumps come from are state, to
/// be read afterwards: [`location`](Self::location) and
/// [`source`](Self::source). A move that is neither a jump nor a respawn,
/// such as to a starting point, shows only in the location.
#[derive(Debug, Default)]
pub struct JumpSource {
    /// The system ESI last named.
    location: Option<SystemId>,
}

/// Something learned about the character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// ESI said where the character is.
    EsiAnswer(LocationAnswer),
    /// ESI's poller saw a change of system without a gap in polling, and
    /// has settled whether it was a respawn. Comes after the answers of the
    /// same poll.
    EsiJump(Jump),
}

/// Something that happened to the character. The selected system follows
/// each of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It jumped, at `at`. Whether that can have been through a wormhole is
    /// for the map to say (J5).
    Jumped {
        from: SystemId,
        to: SystemId,
        at: SystemTime,
    },
    /// It respawned in `to`: nothing is mapped.
    Respawned { to: SystemId },
}

/// What the character's jumps are currently taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Esi(EsiReason),
}

/// Why ESI is the jump source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EsiReason {
    /// The character has no Local chat log on this computer.
    NoLog,
}

impl JumpSource {
    /// Takes in what was learned at `_now`, and returns what happened, in
    /// order.
    pub fn hear(&mut self, input: Input, _now: SystemTime) -> Vec<Outcome> {
        match input {
            Input::EsiAnswer(answer) => {
                self.location = Some(SystemId(answer.solar_system_id));
                Vec::new()
            }
            // The answers have already moved it, perhaps further on.
            Input::EsiJump(Jump {
                from,
                to,
                respawned,
                seen_at,
                character_id: _,
            }) => vec![if respawned {
                Outcome::Respawned { to: SystemId(to) }
            } else {
                Outcome::Jumped {
                    from: SystemId(from),
                    to: SystemId(to),
                    at: seen_at,
                }
            }],
        }
    }

    /// The system the character is in, once known.
    pub fn location(&self) -> Option<SystemId> {
        self.location
    }

    /// What its jumps are currently taken from.
    pub fn source(&self) -> Source {
        Source::Esi(EsiReason::NoLog)
    }
}
