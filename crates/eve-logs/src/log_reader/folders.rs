//! The folders that the logs are read in: which they are, and how listing
//! them goes.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use super::places::is_missing;
use super::worker::Worker;
use super::{ChatLog, Listing, LogFiles, LogPlaces};

/// How often the folders are listed for new files. They can hold tens of
/// thousands (R2).
const LIST_INTERVAL: Duration = Duration::from_secs(3);

/// How often the default folders are looked for while there is none (F8).
const LOOK_INTERVAL: Duration = Duration::from_secs(60);

/// Which folders the logs are read in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum LogFolders {
    /// None: no file or folder is opened (V3).
    #[default]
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

/// The folders that the logs are read in, and how those are found.
#[derive(Debug, Default)]
pub(super) struct Folders {
    look_in: LogFolders,
    /// When the default folders were last looked for.
    looked_at: Option<SystemTime>,
    /// Looks for them.
    finder: Worker<Vec<PathBuf>>,
    /// Whether that has given an answer.
    has_looked: bool,
    folders: Vec<Folder>,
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

impl Folders {
    /// Uses `look_in` from now on. Returns whether that is anything else than
    /// until now.
    pub(super) fn look_in(&mut self, look_in: LogFolders) -> bool {
        if look_in == self.look_in {
            return false;
        }
        let given = match &look_in {
            LogFolders::Off | LogFolders::Default(_) => Vec::new(),
            LogFolders::Given(folders) => folders.clone(),
        };
        *self = Self {
            look_in,
            folders: given.into_iter().map(Folder::new).collect(),
            ..Self::default()
        };
        true
    }

    /// Whether no folder is to be read.
    pub(super) fn is_off(&self) -> bool {
        self.look_in == LogFolders::Off
    }

    /// Looks for the default folders while there is none, if that is due.
    /// Returns whether it has found any: they replace those until now.
    pub(super) fn find(&mut self, now: SystemTime, files: &Arc<dyn LogFiles>) -> bool {
        let LogFolders::Default(places) = &self.look_in else {
            return false;
        };
        let mut states = self.folders.iter().map(|folder| folder.state);
        if !states.all(|state| state == FolderState::Missing) {
            return false;
        }
        if !self.finder.is_running() && is_due(self.looked_at, LOOK_INTERVAL, now) {
            self.looked_at = Some(now);
            let (places, files) = (places.clone(), files.clone());
            self.finder.start(move || Ok(places.folders(&*files)));
        }
        let Some(found) = self.finder.take() else {
            return false;
        };
        self.has_looked = true;
        let found = found.unwrap_or_default();
        if found.is_empty() {
            return false;
        }
        self.folders = found.into_iter().map(Folder::new).collect();
        true
    }

    /// Lists those that are due, and gives what was listed, also what was
    /// late.
    pub(super) fn list(
        &mut self,
        characters: &[u64],
        now: SystemTime,
        files: &Arc<dyn LogFiles>,
    ) -> Vec<Listing> {
        let mut listings = Vec::new();
        for folder in &mut self.folders {
            // One that was late.
            listings.extend(folder.finish_listing());
            folder.start_listing(characters, now, files);
        }
        for folder in &mut self.folders {
            listings.extend(folder.finish_listing());
        }
        listings
    }

    /// Whether one of them can't be read. One that was given has to be there
    /// (N4).
    pub(super) fn are_in_trouble(&self) -> bool {
        let is_given = matches!(self.look_in, LogFolders::Given(_));
        self.folders.iter().any(|folder| match folder.state {
            FolderState::InTrouble => true,
            FolderState::Missing => is_given,
            FolderState::NotListedYet | FolderState::Listed => false,
        })
    }

    /// What reading them has come to, if `newest` is the newest of the
    /// characters' logs. `None` if it is off.
    pub(super) fn status(&self, newest: Option<&ChatLog>) -> Option<LogStatus> {
        if self.is_off() {
            return None;
        }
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

/// Whether what was last done at `last` is to be done again at `now`.
fn is_due(last: Option<SystemTime>, interval: Duration, now: SystemTime) -> bool {
    // The clock may have been set back.
    last.is_none_or(|last| now < last || now >= last + interval)
}
