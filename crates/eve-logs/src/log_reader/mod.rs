//! Reads characters' Local chat logs. It alone knows about files, encoding
//! and languages.
//!
//! [`files`] lists the chat logs and tells their channel, [`character`] picks
//! the one that is a character's log, [`follow`] reads what is new in it, and
//! [`lines`] tells which lines are arrivals and what they name. All of it
//! gets at files through [`disk`], on the threads of [`worker`].

mod character;
mod disk;
mod files;
mod follow;
mod lines;
mod worker;

use std::collections::BTreeMap;
use std::io;
use std::mem;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use polarized_core::SystemId;

use self::character::{CharacterLog, Round};
pub use self::disk::{Disk, FileStatus, LogFiles};
use self::files::Listing;
#[cfg(feature = "replay")]
pub(crate) use self::files::{ChatLog, Session};
use self::worker::Worker;

/// How often the folders are listed for new files. They can hold tens of
/// thousands (R2).
const LIST_INTERVAL: Duration = Duration::from_secs(3);

/// Follows the newest Local chat log of each character in EVE's logs
/// folders.
#[derive(Debug)]
pub struct LogReader {
    files: Arc<dyn LogFiles>,
    folders: Vec<Folder>,
    /// The characters looked for, by ID.
    characters: BTreeMap<u64, Character>,
    unrecognised_lines: usize,
}

/// One of EVE's `logs` folders, with a `Chatlogs` folder in it.
#[derive(Debug)]
struct Folder {
    path: PathBuf,
    /// When it was last listed, and for which characters.
    listed: Option<(SystemTime, Vec<u64>)>,
    /// Lists it.
    worker: Worker<Listing>,
    /// Whether the last listing failed or hasn't returned. A folder that
    /// isn't there is none.
    in_trouble: bool,
}

/// A character whose log is read.
#[derive(Debug, Default)]
struct Character {
    /// Its log, which the worker has while it reads.
    log: CharacterLog,
    worker: Worker<(CharacterLog, Round)>,
    /// Whether [`LogNews::Trouble`] was the last thing told about reading.
    in_trouble: bool,
}

/// Something learned from a character's Local chat log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogNews {
    /// The client wrote where the character arrived.
    Arrived(Arrival),
    /// From now on the log can't be read: a read failed or didn't return
    /// (R10). It is tried again at every read. Says nothing about why, so
    /// that no text from a log gets out (V1).
    Trouble,
    /// The log can be read again. What was written meanwhile comes next.
    TroubleOver,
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
        Self::with_files(folders, Arc::new(Disk))
    }

    /// The same, but gets at the files through `files`.
    pub fn with_files(folders: Vec<PathBuf>, files: Arc<dyn LogFiles>) -> Self {
        Self {
            files,
            folders: folders.into_iter().map(Folder::new).collect(),
            characters: BTreeMap::new(),
            unrecognised_lines: 0,
        }
    }

    /// What the logs of `characters` tell that is new at `now`, by character
    /// ID and in the order it was written. Reads files, so it can take a
    /// while, but not forever: a read that doesn't return is left behind, and
    /// gives its news at a later call if it ever does.
    ///
    /// The logs of characters that aren't in `characters` are forgotten. A
    /// file that can't be read is tried again at the next call, from where
    /// the last one stopped.
    pub fn read(&mut self, characters: &[u64], now: SystemTime) -> Vec<(u64, LogNews)> {
        let mut listings = Vec::new();
        for folder in &mut self.folders {
            // One that was late.
            listings.extend(folder.finish_listing());
            folder.start_listing(characters, now, &self.files);
        }
        for folder in &mut self.folders {
            listings.extend(folder.finish_listing());
        }
        let listings = Arc::new(listings);
        let is_folder_in_trouble = self.folders.iter().any(|folder| folder.in_trouble);

        self.characters.retain(|id, _| characters.contains(id));
        let mut rounds: BTreeMap<u64, Vec<Round>> = BTreeMap::new();
        for &id in characters {
            let character = self.characters.entry(id).or_default();
            // One that was late.
            rounds
                .entry(id)
                .or_default()
                .extend(character.finish_round());
            character.start_round(id, &listings, &self.files);
        }
        let mut news = Vec::new();
        for (id, character) in &mut self.characters {
            let mut rounds = rounds.remove(id).unwrap_or_default();
            rounds.extend(character.finish_round());
            self.unrecognised_lines += (rounds.iter())
                .map(|round| round.unrecognised_lines)
                .sum::<usize>();
            let told = character.tell(rounds, is_folder_in_trouble);
            news.extend(told.into_iter().map(|told| (*id, told)));
        }
        news
    }

    /// How many lines of the client's own it has read that it doesn't know:
    /// neither arrivals nor about the connection (R9). If the client words
    /// its arrivals in a new way, they are among them.
    pub fn unrecognised_lines(&self) -> usize {
        self.unrecognised_lines
    }
}

impl Folder {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            listed: None,
            worker: Worker::default(),
            in_trouble: false,
        }
    }

    /// Starts listing it if that is due and the last listing has returned.
    fn start_listing(&mut self, characters: &[u64], now: SystemTime, files: &Arc<dyn LogFiles>) {
        let is_due = self.listed.as_ref().is_none_or(|(at, listed_for)| {
            // The clock may have been set back.
            listed_for != characters || now < *at || now >= *at + LIST_INTERVAL
        });
        if !is_due || self.worker.is_running() {
            return;
        }
        self.listed = Some((now, characters.to_vec()));
        let (path, characters) = (self.path.clone(), characters.to_vec());
        let files = files.clone();
        (self.worker).start(move || Listing::of(path, characters, &*files));
    }

    /// What was listed, if it is there in time and wasn't given before.
    fn finish_listing(&mut self) -> Option<Listing> {
        let listing = self.worker.take();
        match &listing {
            Some(Ok(_)) => self.in_trouble = false,
            Some(Err(error)) => self.in_trouble = error.kind() != io::ErrorKind::NotFound,
            None => self.in_trouble |= self.worker.is_running(),
        }
        listing?.ok()
    }
}

impl Character {
    /// Starts reading what is new, unless the last round hasn't returned.
    fn start_round(&mut self, id: u64, listings: &Arc<Vec<Listing>>, files: &Arc<dyn LogFiles>) {
        if self.worker.is_running() {
            return;
        }
        let mut log = mem::take(&mut self.log);
        let (listings, files) = (listings.clone(), files.clone());
        self.worker.start(move || {
            let round = log.read(id, &listings, &*files);
            Ok((log, round))
        });
    }

    /// What the last round gave, if it is there in time and wasn't given
    /// before.
    fn finish_round(&mut self) -> Option<Round> {
        let (log, round) = self.worker.take()?.unwrap_or_else(|_| {
            // It panicked. Begin again, as if nothing had been read.
            let has_failed = true;
            let round = Round {
                has_failed,
                ..Round::default()
            };
            (CharacterLog::default(), round)
        });
        self.log = log;
        Some(round)
    }

    /// The news in `rounds`, and whether reading has begun or ceased to give
    /// trouble.
    fn tell(&mut self, rounds: Vec<Round>, is_folder_in_trouble: bool) -> Vec<LogNews> {
        let in_trouble = self.worker.is_running()
            || rounds.last().is_some_and(|round| round.has_failed)
            // It may be hiding the character's log.
            || is_folder_in_trouble && !self.log.is_followed();
        let was_in_trouble = mem::replace(&mut self.in_trouble, in_trouble);
        let arrivals = rounds.into_iter().flat_map(|round| round.arrivals);
        let mut news = Vec::new();
        news.extend((was_in_trouble && !in_trouble).then_some(LogNews::TroubleOver));
        news.extend(arrivals.map(LogNews::Arrived));
        news.extend((!was_in_trouble && in_trouble).then_some(LogNews::Trouble));
        news
    }
}

/// `bytes` as UTF-16LE, without half a unit at the end (R5).
fn utf16_units(bytes: &[u8]) -> Vec<u16> {
    let (units, _) = bytes.as_chunks();
    units.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
}
