//! Reads characters' Local chat logs. It alone knows about files, encoding
//! and languages.
//!
//! [`files`] lists the chat logs and tells their channel, [`character`] picks
//! the one that is a character's log, [`follow`] reads what is new in it, and
//! [`lines`] tells which lines are arrivals and what they name. [`folders`]
//! keeps the folders that are read, and [`places`] finds the default ones. All
//! of it gets at files through [`disk`], on the threads of [`worker`].

mod character;
mod disk;
mod files;
mod folders;
mod follow;
mod lines;
mod places;
mod worker;

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::sync::Arc;
use std::time::SystemTime;

use polarized_core::SystemId;

use self::character::{CharacterLog, Round};
pub use self::disk::{Disk, FileStatus, LogFiles};
pub(crate) use self::files::ChatLog;
use self::files::Listing;
#[cfg(feature = "replay")]
pub(crate) use self::files::Session;
use self::folders::Folders;
pub use self::folders::{LogFolders, LogStatus};
pub use self::places::{LogPlaces, NotEveLogs, Os, eve_logs_picked};
use self::worker::Worker;

/// Follows the newest Local chat log of each character in EVE's logs
/// folders.
#[derive(Debug)]
pub struct LogReader {
    files: Arc<dyn LogFiles>,
    folders: Folders,
    /// The characters looked for, by ID.
    characters: BTreeMap<u64, Character>,
    /// Those that are still to be told [`LogNews::Gone`].
    gone: BTreeSet<u64>,
    unrecognised_lines: usize,
}

/// A character whose log is read.
#[derive(Debug, Default)]
struct Character {
    /// Its log, which the worker has while it reads.
    log: CharacterLog,
    worker: Worker<(CharacterLog, Round)>,
    /// The file that is its log, as of the last round.
    file: Option<ChatLog>,
    /// Whether [`LogNews::Trouble`] was the last thing told about reading.
    in_trouble: bool,
    /// Whether anything was told about it.
    has_news: bool,
}

/// Something learned from a character's Local chat log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogNews {
    /// The client wrote where the character arrived.
    Arrived(Arrival),
    /// The client writes to the character's Local file now, but so far no
    /// line in it was recognised as an arrival. Told once for each file. If
    /// the client has only just started it, the first arrival follows.
    NothingRecognised,
    /// From now on the log can't be read: a read failed or didn't return
    /// (R10). It is tried again at every read. Says nothing about why, so
    /// that no text from a log gets out (V1).
    Trouble,
    /// The log can be read again. What was written meanwhile comes next.
    TroubleOver,
    /// The logs are read in other folders from now on, or not at all: forget
    /// what the log said. If the character has one there, an
    /// [`Old`](LineKind::Old) arrival comes next.
    Gone,
}

/// A line in which the client names the system the character is in now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrival {
    pub place: Place,
    /// The time stamped on the line, by the clock of EVE's servers.
    pub at: SystemTime,
    pub kind: LineKind,
}

impl LogNews {
    /// Where it says the character is now, if it does.
    pub fn new_place(&self) -> Option<Place> {
        match self {
            Self::Arrived(Arrival { place, kind, .. }) if *kind != LineKind::Old => Some(*place),
            _ => None,
        }
    }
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
    /// Gets at files through `files`. It reads nothing until it is told where
    /// to [`look_in`](Self::look_in).
    pub fn new(files: Arc<dyn LogFiles>) -> Self {
        Self {
            files,
            folders: Folders::default(),
            characters: BTreeMap::new(),
            gone: BTreeSet::new(),
            unrecognised_lines: 0,
        }
    }

    /// Reads the logs in `folders` from the next [`read`](Self::read) on. If
    /// those are others than until now, everything read so far is forgotten:
    /// what the logs there say already is a starting point (J2).
    pub fn look_in(&mut self, folders: LogFolders) {
        if self.folders.look_in(folders) {
            self.begin_anew();
        }
    }

    /// What reading has come to by the last [`read`](Self::read). `None` if
    /// it is off.
    pub fn status(&self) -> Option<LogStatus> {
        let files = self.characters.values().filter_map(|c| c.file.as_ref());
        self.folders.status(files.max_by_key(|file| file.session))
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
        if self.folders.find(now, &self.files) {
            self.begin_anew();
        }
        let mut news = Vec::new();
        for id in mem::take(&mut self.gone) {
            news.extend(characters.contains(&id).then_some((id, LogNews::Gone)));
        }
        if !self.folders.is_off() {
            news.extend(self.read_logs(characters, now));
        }
        news
    }

    /// Forgets everything read so far, as the folders are others now.
    fn begin_anew(&mut self) {
        let characters = mem::take(&mut self.characters);
        let told = characters.into_iter().filter(|(_, c)| c.has_news);
        self.gone.extend(told.map(|(id, _)| id));
    }

    /// Lists the folders and reads what is new in the logs in them.
    fn read_logs(&mut self, characters: &[u64], now: SystemTime) -> Vec<(u64, LogNews)> {
        let listings = Arc::new(self.folders.list(characters, now, &self.files));
        let is_folder_in_trouble = self.folders.are_in_trouble();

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
    /// its arrivals in a new way, they are among them. For the developer tool
    /// `replay-logs`.
    pub fn unrecognised_lines(&self) -> usize {
        self.unrecognised_lines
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
        self.file = self.log.followed().cloned();
        Some(round)
    }

    /// The news in `rounds`, and whether reading has begun or ceased to give
    /// trouble.
    fn tell(&mut self, rounds: Vec<Round>, is_folder_in_trouble: bool) -> Vec<LogNews> {
        let in_trouble = self.worker.is_running()
            || rounds.last().is_some_and(|round| round.has_failed)
            // It may be hiding the character's log.
            || is_folder_in_trouble && self.log.followed().is_none();
        let was_in_trouble = mem::replace(&mut self.in_trouble, in_trouble);
        let mut news = Vec::new();
        news.extend((was_in_trouble && !in_trouble).then_some(LogNews::TroubleOver));
        news.extend(rounds.into_iter().flat_map(|round| round.news));
        news.extend((!was_in_trouble && in_trouble).then_some(LogNews::Trouble));
        self.has_news |= !news.is_empty();
        news
    }
}

/// `bytes` as UTF-16LE, without half a unit at the end (R5).
fn utf16_units(bytes: &[u8]) -> Vec<u16> {
    let (units, _) = bytes.as_chunks();
    units.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
}
