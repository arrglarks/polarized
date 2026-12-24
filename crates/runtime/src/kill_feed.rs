//! zKillboard's feed of kills, as the runtime sees it (spec #382 §1.3,
//! ADR 0020). The runtime decides when an installation reads and what it
//! keeps ([`KillReader`](crate::KillReader)), but has no HTTP client:
//! `polarized_zkillboard::Feed` implements [`KillFeed`], for the app and the
//! always-on member alike, and its docs say how the real feed works.

use std::fmt;
use std::time::{Duration, SystemTime};

use polarized_core::{Kill, Timestamp};
use polarized_net::BoxFuture;

/// zKillboard's feed: one file per kill, numbered in order, the same for
/// every client. It keeps to zKillboard's limits by itself, whatever it is
/// told.
pub trait KillFeed: Send + Sync {
    /// Reads from `from` on, wherever it was reading before.
    fn start(&self, from: Start);

    /// Stops reading. What zKillboard's limits forbid stays forbidden.
    fn stop(&self);

    /// Makes the next request if one is due at `at`, the time now: at most
    /// one, and none when not reading.
    fn poll(&self, at: SystemTime) -> BoxFuture<'_, Polled>;

    /// When the next request may be made, or `None` when not reading.
    fn due(&self) -> Option<SystemTime>;

    /// How the reading is going.
    fn state(&self) -> FeedState;
}

/// Where [`KillFeed::start`] starts reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// At this number's file. One that has no file yet is waited for, so
    /// use [`After`](Self::After) for a number that may be made up or too
    /// old.
    At(u64),
    /// At the number after this one, which another member may have made up:
    /// its file is asked for first, once. If there is none, it reads nothing
    /// ([`Polled::Missing`]). If it was uploaded over 3 hours ago, reading
    /// starts as for [`Recent`](Self::Recent).
    After(u64),
    /// At the first file uploaded in the last 3 hours ([`RECENT_KILL`](polarized_core::RECENT_KILL)), or the
    /// next one to come if there is none.
    Recent,
}

/// A kill read from the feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadKill {
    /// The number of its file. The same kill can come again under another.
    pub number: u64,
    pub kill: Kill,
    /// When zKillboard uploaded the file, by its own clock. Judge by this
    /// whether the kill is recent.
    pub uploaded_at: Timestamp,
}

impl ReadKill {
    /// Whether the kill was recent when zKillboard uploaded it. No clock of
    /// this machine comes into it: a wrong one must not decide which kills
    /// the other members get (ADR 0020).
    pub fn is_recent(&self) -> bool {
        self.kill.is_recent_at(self.uploaded_at)
    }
}

/// Why a request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// No answer in time.
    TimedOut,
    /// No answer: the connection failed.
    Unreachable,
    /// zKillboard blocks this address, with this status: 429 or 403.
    Blocked(u16),
    /// Any other status that isn't an answer.
    Status(u16),
    /// The body isn't the file asked for.
    Junk,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TimedOut => f.write_str("timed out"),
            Self::Unreachable => f.write_str("couldn't be reached"),
            Self::Blocked(code) => write!(f, "blocks this address (HTTP {code})"),
            Self::Status(code) => write!(f, "returned HTTP {code}"),
            Self::Junk => f.write_str("returned junk"),
        }
    }
}

/// What one [`KillFeed::poll`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Polled {
    /// Nothing to report: no request was due, or reading was stopped or
    /// moved while it ran, which drops its answer.
    NotDue,
    /// The next kill.
    Read(ReadKill),
    /// The next number's file has no usable kill. Reading goes on after it.
    Skipped { number: u64 },
    /// The next number has no file yet.
    NoFile,
    /// One step of finding where to start: a look for the first file of the
    /// last 3 hours, or a number of [`Start::After`] that has its file.
    Searching,
    /// The number of [`Start::After`] has no file: it is made up, or more
    /// than a day old. Reading has stopped.
    Missing { number: u64 },
    /// The request failed. It is tried again when [`KillFeed::due`] says.
    Failed(Failure),
}

/// How the reading is going, for the Network menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedState {
    /// It isn't reading.
    Stopped,
    /// It has read nothing since it started: zKillboard hasn't answered
    /// yet, or it is looking for the first file of the last 3 hours.
    Starting,
    /// It reads files uploaded a while ago: `to_go` is how far behind the
    /// last one was.
    CatchingUp { to_go: Duration },
    /// It is at most 2 minutes behind.
    Reading,
    /// The last request failed.
    Failing {
        failure: Failure,
        retry_at: SystemTime,
    },
    /// zKillboard blocks this address: nothing is asked before `until`.
    Blocked {
        until: SystemTime,
        /// Whether zKillboard asked for this wait. If not, it named none
        /// and this is Polarized's own choice, of an hour.
        asked: bool,
    },
}
