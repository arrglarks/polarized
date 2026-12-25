//! One character's jump source: a plain state machine, with no files,
//! network or clock.
//!
//! What ESI says and what the character's Local chat log says come in by
//! ways of their own, [`esi`] and [`log`]. Each keeps what it was told. A
//! logged change that may be a respawn is between the two: [`held`] has it
//! and settles it.

mod esi;
mod held;
mod log;

use std::time::SystemTime;

use polarized_core::SystemId;
use polarized_esi::{Jump, LocationAnswer};

use self::esi::Esi;
use self::held::Held;
use self::log::Log;
use crate::log_reader::LogNews;

/// Decides where one character is and which of its changes of system are
/// jumps.
///
/// Give [`hear`](Self::hear) everything that is learned about the character,
/// in the order it is learned, with the time, and [`Input::Tick`] at least
/// every second: some things happen because nothing is learned. It returns
/// what happened. Where the character is now and where its jumps come from
/// are state, to be read afterwards: [`location`](Self::location) and
/// [`source`](Self::source). A move that is neither a jump nor a respawn,
/// such as to a starting point, shows only in the location.
#[derive(Debug, Default)]
pub struct JumpSource {
    esi: Esi,
    log: Log,
    held: Option<Held>,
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
    /// Time has passed, and nothing was learned.
    Tick,
}

/// Something that happened to the character.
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
    /// Its log says that it went from `from` to `to`, which may have been a
    /// jump or a respawn (H2). [`Settled`](Self::Settled) follows, perhaps
    /// at once, before the character is next [`Held`](Self::Held).
    Held { from: SystemId, to: SystemId },
    /// What the held change from `from` to `to` was. It isn't news about
    /// where the character is: it may have moved on since (H6).
    Settled {
        from: SystemId,
        to: SystemId,
        how: Settlement,
    },
}

/// How a held jump was settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settlement {
    /// It was a jump, at `at`.
    Jumped { at: SystemTime },
    /// It was a respawn: nothing is mapped.
    Respawned,
    /// ESI says that the character isn't there (H5): nothing is mapped. No
    /// jump source tells this yet: a jump that ESI contradicts stays held
    /// until #550.
    Dropped,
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
        let limit_reached = self.settle_by_silence(now);
        let heard = match input {
            Input::EsiAnswer(answer) => self.esi_answered(answer),
            Input::EsiJump(jump) => self.esi_jumped(jump),
            Input::Log(news) => self.log_told(news, now),
            Input::Tick => Vec::new(),
        };
        limit_reached.into_iter().chain(heard).collect()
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
        self.log.location.or(self.esi.location())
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
