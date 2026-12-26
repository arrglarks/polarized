//! Reads characters' Local chat logs. It alone knows about files, encoding
//! and languages.
//!
//! [`files`] lists the chat logs and tells their channel, [`character`] picks
//! the one that is a character's log, [`follow`] reads what is new in it, and
//! [`lines`] tells which lines are arrivals and what they name. [`places`]
//! finds the folders. All of it gets at files through [`disk`], on the threads of [`worker`].

mod character;
mod disk;
mod files;
mod follow;
mod lines;
mod places;
mod worker;

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use polarized_core::SystemId;

use self::character::{CharacterLog, Round};
pub use self::disk::{Disk, FileStatus, LogFiles};
pub(crate) use self::files::ChatLog;
use self::files::Listing;
#[cfg(feature = "replay")]
pub(crate) use self::files::Session;
use self::places::is_missing;
pub use self::places::{LogPlaces, NotEveLogs, Os, eve_logs_picked};
use self::worker::Worker;

/// How often the folders are listed for new files. They can hold tens of
/// thousands (R2).
const LIST_INTERVAL: Duration = Duration::from_secs(3);

/// How often the default folders are looked for while there is none (F8).
const LOOK_INTERVAL: Duration = Duration::from_secs(60);

/// Follows the newest Local chat log of each character in EVE's logs
/// folders.
#[derive(Debug)]
pub struct LogReader {
    files: Arc<dyn LogFiles>,
    look_in: LogFolders,
    /// When the default folders were last looked for.
    looked_at: Option<SystemTime>,
    /// Looks for them.
    finder: Worker<Vec<PathBuf>>,
    /// Whether that has given an answer.
    has_looked: bool,
    folders: Vec<Folder>,
    /// The characters looked for, by ID.
    characters: BTreeMap<u64, Character>,
    /// Those that are still to be told [`LogNews::Gone`].
    gone: BTreeSet<u64>,
    unrecognised_lines: usize,
}

/// Which folders the logs are read in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogFolders {
    /// None: no file or folder is opened (V3).
    Off,
    /// The default folders that these places have. Looked for again while
    /// there is none (F8).
    Default(LogPlaces),
    /// These `logs` folders of EVE's. One that isn't there is trouble for the
    /// characters without a log elsewhere.
    Given(Vec<PathBuf>),
}

/// What reading the logs has come to, whichever characters there are (N1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogStatus {
    /// It isn't known yet whether there is a folder.
    Looking,
    /// There is no default folder.
    NotFound,
    /// The logs in this folder are read. Of several, it is the one with the
    /// newest Local file.
    Reading(PathBuf),
    /// This folder can't be read, or was given and isn't there.
    CantRead(PathBuf),
}

/// One of EVE's `logs` folders, with a `Chatlogs` folder in it.
#[derive(Debug)]
struct Folder {
    path: PathBuf,
    /// When it was last listed, and for which characters.
    listed: Option<(SystemTime, Vec<u64>)>,
    /// Lists it.
    worker: Worker<Listing>,
    state: FolderState,
}

/// How listing a folder last went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FolderState {
    NotListedYet,
    Listed,
    /// It isn't there, which is trouble only if it was given.
    Missing,
    /// Listing it failed or hasn't returned.
    InTrouble,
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
        let mut reader = Self {
            files,
            look_in: LogFolders::Off,
            looked_at: None,
            finder: Worker::default(),
            has_looked: false,
            folders: Vec::new(),
            characters: BTreeMap::new(),
            gone: BTreeSet::new(),
            unrecognised_lines: 0,
        };
        reader.look_in(LogFolders::Given(folders));
        reader
    }

    /// Reads the logs in `folders` from the next [`read`](Self::read) on. If
    /// those are others than until now, everything read so far is forgotten:
    /// what the logs there say already is a starting point (J2).
    pub fn look_in(&mut self, folders: LogFolders) {
        if folders == self.look_in {
            return;
        }
        self.looked_at = None;
        self.finder = Worker::default();
        self.has_looked = false;
        self.read_in(match &folders {
            LogFolders::Off | LogFolders::Default(_) => Vec::new(),
            LogFolders::Given(folders) => folders.clone(),
        });
        self.look_in = folders;
    }

    /// What reading has come to by the last [`read`](Self::read). `None` if
    /// it is off.
    pub fn status(&self) -> Option<LogStatus> {
        if self.look_in == LogFolders::Off {
            return None;
        }
        let files = self.characters.values().filter_map(|c| c.file.as_ref());
        let newest = files.max_by_key(|file| file.session);
        let is_used = |folder: &&Folder| newest.is_some_and(|file| folder.has(file));
        let in_state = |state| self.folders.iter().find(move |f| f.state == state);
        let told = (self.folders.iter())
            .find(is_used)
            .filter(|folder| folder.state != FolderState::Missing)
            .or_else(|| in_state(FolderState::Listed))
            .or_else(|| in_state(FolderState::InTrouble))
            .or_else(|| self.folders.first());
        Some(match (told, &self.look_in) {
            (Some(folder), look_in) => match folder.state {
                FolderState::NotListedYet => LogStatus::Looking,
                FolderState::Listed => LogStatus::Reading(folder.path.clone()),
                FolderState::Missing if matches!(look_in, LogFolders::Default(_)) => {
                    LogStatus::NotFound
                }
                FolderState::Missing | FolderState::InTrouble => {
                    LogStatus::CantRead(folder.path.clone())
                }
            },
            (None, LogFolders::Default(_)) if !self.has_looked => LogStatus::Looking,
            (None, _) => LogStatus::NotFound,
        })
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
        self.look_for_folders(now);
        let mut news = Vec::new();
        for id in mem::take(&mut self.gone) {
            news.extend(characters.contains(&id).then_some((id, LogNews::Gone)));
        }
        if self.look_in != LogFolders::Off {
            news.extend(self.read_logs(characters, now));
        }
        news
    }

    /// Looks for the default folders while there is none, if that is due.
    fn look_for_folders(&mut self, now: SystemTime) {
        let LogFolders::Default(places) = &self.look_in else {
            return;
        };
        let mut states = self.folders.iter().map(|folder| folder.state);
        if !states.all(|state| state == FolderState::Missing) {
            return;
        }
        if !self.finder.is_running() && is_due(self.looked_at, LOOK_INTERVAL, now) {
            self.looked_at = Some(now);
            let (places, files) = (places.clone(), self.files.clone());
            self.finder.start(move || Ok(places.folders(&*files)));
        }
        if let Some(found) = self.finder.take() {
            self.has_looked = true;
            let found = found.unwrap_or_default();
            if !found.is_empty() {
                self.read_in(found);
            }
        }
    }

    /// Begins anew with `folders`.
    fn read_in(&mut self, folders: Vec<PathBuf>) {
        self.folders = folders.into_iter().map(Folder::new).collect();
        let characters = mem::take(&mut self.characters);
        let told = characters.into_iter().filter(|(_, c)| c.has_news);
        self.gone.extend(told.map(|(id, _)| id));
    }

    /// Lists the folders and reads what is new in the logs in them.
    fn read_logs(&mut self, characters: &[u64], now: SystemTime) -> Vec<(u64, LogNews)> {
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
        // A folder that was given has to be there (N4).
        let is_given = matches!(self.look_in, LogFolders::Given(_));
        let is_folder_in_trouble = (self.folders.iter()).any(|folder| match folder.state {
            FolderState::InTrouble => true,
            FolderState::Missing => is_given,
            FolderState::NotListedYet | FolderState::Listed => false,
        });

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
            state: FolderState::NotListedYet,
        }
    }

    /// Whether `file` is in it.
    fn has(&self, file: &ChatLog) -> bool {
        file.path.starts_with(&self.path)
    }

    /// Starts listing it if that is due and the last listing has returned.
    fn start_listing(&mut self, characters: &[u64], now: SystemTime, files: &Arc<dyn LogFiles>) {
        let is_due = (self.listed.as_ref()).is_none_or(|(at, listed_for)| {
            listed_for != characters || is_due(Some(*at), LIST_INTERVAL, now)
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
            Some(Ok(_)) => self.state = FolderState::Listed,
            Some(Err(error)) if is_missing(error) => self.state = FolderState::Missing,
            Some(Err(_)) => self.state = FolderState::InTrouble,
            None if self.worker.is_running() => self.state = FolderState::InTrouble,
            None => {}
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

/// Whether what was last done at `last` is to be done again at `now`.
fn is_due(last: Option<SystemTime>, interval: Duration, now: SystemTime) -> bool {
    // The clock may have been set back.
    last.is_none_or(|last| now < last || now >= last + interval)
}

/// `bytes` as UTF-16LE, without half a unit at the end (R5).
fn utf16_units(bytes: &[u8]) -> Vec<u16> {
    let (units, _) = bytes.as_chunks();
    units.iter().map(|unit| u16::from_le_bytes(*unit)).collect()
}
