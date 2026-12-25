//! Reads characters' Local chat logs. It alone knows about files, encoding
//! and languages.
//!
//! [`files`] finds the file that is a character's log, [`follow`] reads what
//! is new in it, and [`lines`] tells which lines are arrivals and what they
//! name.

mod files;
mod follow;
mod lines;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use polarized_core::SystemId;

use self::files::{ChatLog, chat_logs};
use self::follow::Followed;

/// How often the folders are listed for new files. They can hold tens of
/// thousands (R2).
const LIST_INTERVAL: Duration = Duration::from_secs(3);

/// Follows the newest Local chat log of each character in EVE's logs
/// folders.
#[derive(Debug)]
pub struct LogReader {
    /// EVE's `logs` folders, each with a `Chatlogs` folder in it.
    folders: Vec<PathBuf>,
    /// The log of each character looked for, by ID; `None` if it had none.
    logs: BTreeMap<u64, Option<Followed>>,
    /// When the folders were last listed, and for which characters.
    listed: Option<(SystemTime, Vec<u64>)>,
}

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

impl LogReader {
    /// Reads the logs in `folders`: EVE's `logs` folders.
    pub fn new(folders: Vec<PathBuf>) -> Self {
        Self {
            folders,
            logs: BTreeMap::new(),
            listed: None,
        }
    }

    /// What the logs of `characters` tell that is new at `now`, by character
    /// ID and in the order it was written. Reads files, so it can take a
    /// while.
    ///
    /// The logs of characters that aren't in `characters` are forgotten. A
    /// file that can't be read is tried again at the next read, from where
    /// the last one stopped.
    pub fn read(&mut self, characters: &[u64], now: SystemTime) -> Vec<(u64, LogNews)> {
        self.logs.retain(|id, _| characters.contains(id));
        let mut arrivals: Vec<(u64, Arrival)> = Vec::new();
        // The end of a file comes before a newer file.
        for (id, log) in &mut self.logs {
            let read = log.as_mut().and_then(|log| log.read().ok());
            arrivals.extend(read.into_iter().flatten().map(|arrival| (*id, arrival)));
        }
        if self.is_listing_due(characters, now) {
            self.listed = Some((now, characters.to_vec()));
            for id in self.find_newer(characters) {
                let log = self.logs.get_mut(&id).and_then(Option::as_mut);
                let read = log.and_then(|log| log.read().ok());
                arrivals.extend(read.into_iter().flatten().map(|arrival| (id, arrival)));
            }
        }
        (arrivals.into_iter())
            .map(|(id, arrival)| (id, LogNews::Arrived(arrival)))
            .collect()
    }

    fn is_listing_due(&self, characters: &[u64], now: SystemTime) -> bool {
        self.listed.as_ref().is_none_or(|(at, listed_for)| {
            // The clock may have been set back.
            listed_for != characters || now < *at || now >= *at + LIST_INTERVAL
        })
    }

    /// Follows the newest Local file of each of `characters` that has one
    /// newer than it is followed in, and returns the IDs of those.
    fn find_newer(&mut self, characters: &[u64]) -> Vec<u64> {
        let listings: Vec<Vec<ChatLog>> = (self.folders.iter())
            .filter_map(|folder| chat_logs(folder, characters).ok())
            .collect();
        if listings.is_empty() {
            // Nobody's log has been looked for yet: what is in a folder that
            // appears later may be old.
            return Vec::new();
        }
        let mut files: Vec<ChatLog> = listings.into_iter().flatten().collect();
        files.sort_by_key(|file| std::cmp::Reverse(file.session));
        let mut found = Vec::new();
        for &id in characters {
            let is_first_look = !self.logs.contains_key(&id);
            let log = self.logs.entry(id).or_default();
            let session = log.as_ref().map(Followed::session);
            let newest = (files.iter())
                .filter(|file| file.character_id == id)
                .take_while(|file| Some(file.session) > session)
                .find(|file| file.is_local().unwrap_or(false));
            if let Some(file) = newest.cloned() {
                *log = Some(if is_first_look {
                    Followed::from_its_end(file)
                } else {
                    Followed::from_its_start(file)
                });
                found.push(id);
            }
        }
        found
    }
}

/// `bytes` as UTF-16LE, without half a unit at the end (R5).
fn utf16_units(bytes: &[u8]) -> Vec<u16> {
    let (units, _) = bytes.as_chunks();
    units.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
}
