//! Reads characters' Local chat logs. It alone knows about files, encoding
//! and languages.

use std::time::SystemTime;

use polarized_core::SystemId;

/// Something learned from a character's Local chat log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogNews {
    /// The client wrote where the character arrived.
    Arrived(Arrival),
}

/// A line in which the client names the system the character is in now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrival {
    pub place: Place,
    /// The time stamped on the line, by the clock of EVE's servers.
    pub at: SystemTime,
    pub kind: LineKind,
}

/// What an arrival names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    System(SystemId),
    /// The client's word for "Unknown", as in Abyssal deadspace (R8).
    Unknown,
    /// A name that doesn't stand for exactly one system (R8).
    Unusable,
}

/// Where an arrival's line stands in what was read (J2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// The last arrival already in the file when Polarized began to follow
    /// the character's log. The session it is from may have ended.
    Old,
    /// The first arrival of a file that is new since then: the character
    /// logged in.
    StartsFile,
    /// It comes after another arrival in the same file.
    Next,
}
