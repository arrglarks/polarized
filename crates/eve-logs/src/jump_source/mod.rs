//! One character's jump source: a plain state machine, with no files,
//! network or clock.
//!
//! What ESI says and what the character's Local chat log says come in by
//! ways of their own, [`esi`] and [`log`]. Each keeps what it was told. A
//! logged change that may be a respawn is between the two: [`held`] has it
//! and settles it. Which of the two is believed is for [`source`] to say.

mod esi;
mod held;
mod log;
mod source;

use std::time::SystemTime;

use polarized_core::SystemId;
use polarized_esi::{Jump, LocationAnswer};

use self::esi::Esi;
use self::held::Held;
#[cfg(feature = "replay")]
pub(crate) use self::log::FLAPPING;
use self::log::Log;
pub use self::source::TROUBLE_PATIENCE;
use crate::log_reader::{LogNews, Place};

/// Decides where one character is and which of its changes of system are
/// jumps.
///
/// Give [`hear`](Self::hear), or [`hear_all`](Self::hear_all), everything
/// that is learned about the character, in the order it is learned, with the
/// time, and [`Input::Tick`] at least every second: some things happen
/// because nothing is learned. It returns what happened. Where the character
/// is now and where its jumps come from are state, to be read afterwards:
/// [`location`](Self::location) and [`source`](Self::source). A move that is
/// neither a jump nor a respawn, such as to a starting point, shows only in
/// the location.
#[derive(Debug, Default)]
pub struct JumpSource {
    esi: Esi,
    log: Log,
    held: Option<Held>,
    source: Source,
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

impl Input {
    /// Whether it is a line of the log that names `system`, as far as can be
    /// told: an unusable name could stand for any.
    fn may_name(&self, system: SystemId) -> bool {
        let Self::Log(LogNews::Arrived(arrival)) = self else {
            return false;
        };
        match arrival.place {
            Place::System(named) => named == system,
            Place::Unusable => true,
            Place::Unknown => false,
        }
    }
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
    /// ESI says that the character isn't there (H5): nothing is mapped. If
    /// the log still has it there, it is where ESI says now.
    Dropped,
}

/// What the character's jumps are currently taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Its Local chat log, which ESI only checks.
    Log,
    Esi(EsiReason),
}

/// Why ESI is the jump source: one for each reason that is shown (N3 of
/// #541).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EsiReason {
    /// The character has no current Local chat log on this computer: none at
    /// all, or an old one that ESI doesn't agree with.
    NoLog,
    /// ESI saw a jump that the log didn't name in time.
    MissedJump,
    /// The log flapped between systems, or ESI contradicted it.
    Mismatch,
    /// The log couldn't be read for 10 s.
    Unreadable,
    /// The log named a system in a way that isn't understood.
    NotUnderstood,
}

impl Default for Source {
    /// Without a log ESI is the source from the start (C6).
    fn default() -> Self {
        Self::Esi(EsiReason::NoLog)
    }
}

impl JumpSource {
    /// [`hear`](Self::hear)s all of `inputs`, learned at once, in order. Give
    /// the lines of one read of the log this way: whether a line comes before
    /// or after what ESI has seen can depend on those that follow (J1).
    pub fn hear_all(&mut self, inputs: &[Input], now: SystemTime) -> Vec<Outcome> {
        self.esi.expect(inputs);
        (inputs.iter())
            .flat_map(|input| self.hear(*input, now))
            .collect()
    }

    /// Takes in what was learned at `now`, and returns what happened, in
    /// order.
    pub fn hear(&mut self, input: Input, now: SystemTime) -> Vec<Outcome> {
        let mut outcomes = self.reach_limits(now);
        outcomes.extend(match input {
            Input::EsiAnswer(answer) => self.esi_answered(answer, now),
            Input::EsiJump(jump) => self.esi_jumped(jump),
            Input::Log(news) => self.log_told(news, now),
            Input::Tick => Vec::new(),
        });
        outcomes
    }

    /// Forgets what ESI said about the character, as when its expired login
    /// is renewed and ESI's last answer is out of date (#61). What its log
    /// says still holds (J6).
    pub fn forget_esi(&mut self) {
        self.esi = Esi::default();
    }

    /// The system the character is in, once known.
    pub fn location(&self) -> Option<SystemId> {
        // An answer about a system the log has already left is late (C1), and
        // one about a system it hasn't named waits for it (C3).
        (self.log.location)
            .or(self.esi.before_undecided())
            .or(self.esi.location())
    }

    /// What its jumps are currently taken from. The user is told
    /// [`shown_source`](Self::shown_source).
    pub fn source(&self) -> Source {
        self.source
    }

    /// How many changes of system the log named too soon after the one
    /// before (C4). For the developer tool `replay-logs`.
    pub fn flapping_changes(&self) -> usize {
        self.log.flapping_changes
    }
}
