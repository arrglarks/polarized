//! Plays what the EVE client and ESI tell about characters on one clock, a
//! second at a time.
//!
//! A test says what happens now (a line in a log with [`Timeline::log`], an
//! answer of ESI with [`Timeline::sso`]) and then lets time pass with
//! [`Timeline::run_to`], which has the shell read the logs and poll ESI at
//! every second on the way.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_app::{FolderPicker, OpenOptions, Shell};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};
use polarized_eve_logs::fake::{FakeFiles, FakeLog};
use polarized_eve_logs::{LogPlaces, Os};

use super::kill_world::released;
use super::{Recorder, sso_login};

pub struct Timeline {
    pub sso: FakeSso,
    /// Gives trouble with the logs.
    pub files: Arc<FakeFiles>,
    /// Picks a folder as the user would.
    pub picker: Arc<FakePicker>,
    keychain: Arc<MemoryKeychain>,
    dir: tempfile::TempDir,
    /// The time it starts at: now, in whole seconds as the client writes
    /// them.
    start: SystemTime,
    /// The seconds since then.
    now: Cell<u64>,
    /// The log each character's client writes to, if one was started.
    logs: RefCell<BTreeMap<u64, FakeLog>>,
}

impl Timeline {
    pub async fn new() -> Self {
        let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let time = Self {
            sso: FakeSso::start().await,
            files: Arc::default(),
            picker: Arc::default(),
            keychain: Arc::new(MemoryKeychain::default()),
            dir: tempfile::tempdir().unwrap(),
            start: UNIX_EPOCH + Duration::from_secs(since_epoch.as_secs()),
            now: Cell::new(0),
            logs: RefCell::default(),
        };
        time.eve_logs_in("Documents");
        time
    }

    /// An installation that reads the logs, and polls ESI, only as time
    /// passes here.
    pub async fn open(&self) -> Shell<Recorder> {
        self.open_with(OpenOptions::default()).await
    }

    /// [`open`](Self::open) with `options`, except for the logs: as on a
    /// Linux computer whose default folder has them.
    pub async fn open_with(&self, options: OpenOptions) -> Shell<Recorder> {
        self.open_on(Os::Linux, options).await
    }

    /// The same as on `os`.
    pub async fn open_on(&self, os: Os, options: OpenOptions) -> Shell<Recorder> {
        let options = OpenOptions {
            log_places: LogPlaces {
                os,
                home: None,
                documents: Some(self.dir.path().join("Documents")),
            },
            log_files: self.files.clone(),
            folder_picker: self.picker.clone(),
            ..options
        };
        let login = sso_login(&self.sso, self.keychain.clone());
        let data = self.data();
        released(&data).await;
        Shell::open_with(data, Recorder::default(), login, options)
            .await
            .unwrap()
    }

    /// The installation's data directory.
    pub fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    /// EVE's `logs` folder, which has no chat log at first.
    pub fn eve_logs(&self) -> PathBuf {
        self.logs_folder("Documents")
    }

    /// Makes EVE's `logs` folder in the folder named `place`, which is
    /// none of the default ones unless it is "Documents".
    pub fn eve_logs_in(&self, place: &str) -> PathBuf {
        let logs = self.logs_folder(place);
        std::fs::create_dir_all(logs.join("Chatlogs")).unwrap();
        logs
    }

    fn logs_folder(&self, place: &str) -> PathBuf {
        // Folder by folder, as Settings shows it on Windows too.
        let mut logs = self.dir.path().to_owned();
        logs.extend([place, "EVE", "logs"]);
        logs
    }

    /// The time `secs` after the start.
    pub fn at(&self, secs: u64) -> SystemTime {
        self.start + Duration::from_secs(secs)
    }

    /// The time now.
    pub fn now(&self) -> SystemTime {
        self.at(self.secs())
    }

    /// The seconds since the start.
    pub fn secs(&self) -> u64 {
        self.now.get()
    }

    /// Logs a character in to Polarized. For ESI it is in space in `system`.
    pub async fn log_in(&self, shell: &Shell<Recorder>, id: u64, name: &str, system: u32) {
        self.sso.set_character(id, FakeCharacter::in_space(system));
        self.sso.will_log_in(id, name);
        shell.login_character().await.unwrap();
    }

    /// The character's client starts a Local chat log now, as at each login
    /// to EVE. It says nothing yet.
    pub fn start_log(&self, id: u64) {
        self.start_log_in(&self.eve_logs(), id);
    }

    /// The same in the `logs` folder `logs`.
    pub fn start_log_in(&self, logs: &Path, id: u64) {
        let log = FakeLog::start(logs, id, "Somebody", self.now());
        self.logs.borrow_mut().insert(id, log);
    }

    /// The character's log names `system` now.
    pub fn log(&self, id: u64, system: &str) {
        self.logs.borrow()[&id].arrive(self.now(), system);
    }

    /// `sender`, a player or the client, writes `text` in the character's
    /// Local now.
    pub fn say(&self, id: u64, sender: &str, text: &str) {
        self.logs.borrow()[&id].line(self.now(), sender, text);
    }

    /// The file the character's client writes to.
    pub fn log_path(&self, id: u64) -> PathBuf {
        self.logs.borrow()[&id].path().into()
    }

    /// It is `secs` after the start now, and nothing was read or polled
    /// meanwhile, as when the computer sleeps.
    pub fn skip_to(&self, secs: u64) {
        self.now.set(secs);
    }

    /// Lets time pass until `secs` after the start. The shell reads the logs,
    /// polls ESI and hides the chains that everyone left for long enough, now
    /// and at every second up to then.
    pub async fn run_to(&self, shell: &Shell<Recorder>, secs: u64) {
        loop {
            shell.read_logs_at(self.now()).await;
            shell.poll_characters_at(self.now()).await;
            shell.end_waits_at(self.now());
            if self.now.get() >= secs {
                break;
            }
            self.now.set(self.now.get() + 1);
        }
    }
}

/// A user who is asked for a folder. The dialog stays open until there is
/// an answer.
#[derive(Default)]
pub struct FakePicker {
    state: Mutex<FakeDialogs>,
    answered: Condvar,
}

#[derive(Default)]
struct FakeDialogs {
    answers: VecDeque<Option<PathBuf>>,
    /// Where each dialog so far opened.
    opened: Vec<Option<PathBuf>>,
}

impl FakePicker {
    /// Picks `folder` in the dialog that is open, or in the next one.
    pub fn pick(&self, folder: impl Into<PathBuf>) {
        self.answer(Some(folder.into()));
    }

    /// The same, but cancels it.
    pub fn cancel(&self) {
        self.answer(None);
    }

    fn answer(&self, answer: Option<PathBuf>) {
        self.state.lock().unwrap().answers.push_back(answer);
        self.answered.notify_all();
    }

    /// Where each dialog so far opened.
    pub fn opened(&self) -> Vec<Option<PathBuf>> {
        self.state.lock().unwrap().opened.clone()
    }
}

impl FolderPicker for FakePicker {
    fn pick_folder(&self, _: &str, start: Option<&Path>) -> Result<Option<PathBuf>, String> {
        let mut state = self.state.lock().unwrap();
        state.opened.push(start.map(Into::into));
        let mut state = (self.answered)
            .wait_while(state, |state| state.answers.is_empty())
            .unwrap();
        Ok(state.answers.pop_front().unwrap())
    }
}
