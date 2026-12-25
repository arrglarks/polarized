//! One character's jump source: a plain state machine, with no files,
//! network or clock.
//!
//! What ESI says and what the character's Local chat log says come in by
//! ways of their own, [`esi`] and [`log`]. Each has the state that only it
//! writes.

mod esi;
mod log;

use std::time::SystemTime;

use polarized_core::SystemId;
use polarized_esi::{Jump, LocationAnswer};

use self::esi::Esi;
use self::log::Log;
use crate::log_reader::LogNews;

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
    esi: Esi,
    log: Log,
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
    /// The log reader read something in its Local chat log.
    Log(LogNews),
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
    /// Its Local chat log, which ESI only checks.
    Log,
    Esi(EsiReason),
}

/// Why ESI is the jump source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EsiReason {
    /// The character has no Local chat log on this computer.
    NoLog,
}

impl JumpSource {
    /// Takes in what was learned at `now`, and returns what happened, in
    /// order.
    pub fn hear(&mut self, input: Input, now: SystemTime) -> Vec<Outcome> {
        match input {
            Input::EsiAnswer(answer) => self.esi_answered(answer),
            Input::EsiJump(jump) => self.esi_jumped(jump, now),
            Input::Log(news) => self.log_told(news, now),
        }
    }

    /// Forgets what ESI said about the character, as when its expired login
    /// is renewed and ESI's last answer is out of date (#61). What its log
    /// says still holds (J6).
    pub fn forget_esi(&mut self) {
        self.esi = Esi::default();
    }

    /// The system the character is in, once known.
    pub fn location(&self) -> Option<SystemId> {
        // An answer about a system the log has already left is late (C1).
        self.log.location.or(self.esi.location)
    }

    /// What its jumps are currently taken from.
    pub fn source(&self) -> Source {
        if self.log.is_source {
            Source::Log
        } else {
            Source::Esi(EsiReason::NoLog)
        }
    }
}
