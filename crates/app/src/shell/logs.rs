//! Reading the characters' Local chat logs, in a loop of its own (R1 of
//! #541): nothing here waits for ESI, or for a lock held while waiting for
//! it. The setting that switches it off and the choice of folder are here too,
//! with what Settings says about them (F3 to F7 and N1).

use super::*;

use polarized_eve_logs::{
    Arrival, Input, LineKind, LogFolders, LogNews, LogStatus, NotEveLogs, Os, Place,
    eve_logs_picked,
};
use polarized_runtime::Settings;
use tokio::sync::oneshot;

/// How often [`Shell::start_reading_logs`] reads the logs. At most 500 ms, so
/// that a jump is on the map within about a second (R2 of #541).
pub const LOG_TICK: Duration = Duration::from_millis(500);

impl<S: Sink> Shell<S> {
    /// Reads what is new in the Local chat log of every character and
    /// auto-maps their jumps, as if it were `at`, for tests that step
    /// through time. [`start_reading_logs`](Self::start_reading_logs) does
    /// this every [`LOG_TICK`].
    pub async fn read_logs_at(&self, at: SystemTime) {
        self.shared.read_logs(at).await
    }

    /// Reads the logs every [`LOG_TICK`] until shutdown.
    pub fn start_reading_logs(&self) {
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            loop {
                shared.read_logs(SystemTime::now()).await;
                tokio::time::sleep(LOG_TICK).await;
            }
        }));
    }

    /// Chooses whether jumps are mapped from EVE's logs (F1 of #541). It
    /// applies from the next [`read_logs_at`](Self::read_logs_at) on: off, no
    /// file or folder is opened any more. Where there is no folder to read
    /// until the user chooses one, on a Mac, it asks for that first (F3).
    ///
    /// Returns whether the logs are read now: not if the user cancelled that.
    pub async fn set_log_reading(&self, on: bool) -> Result<bool, CommandError> {
        if on && !self.shared.has_folder() {
            self.pick_log_folder(|s| s.read_eve_logs = Some(true))
                .await?;
        } else {
            self.shared
                .change_log_setting(move |s| s.read_eve_logs = Some(on))
                .await?;
        }
        Ok(self.shared.reads_logs())
    }

    /// Asks the user for EVE's logs folder, in the system's dialog, and from
    /// the next [`read_logs_at`](Self::read_logs_at) on reads the logs there
    /// and nowhere else (F6 of #541), unless reading is off. A folder without
    /// chat logs is an error, and nothing changes (F7).
    ///
    /// Returns whether a folder was chosen. If the user cancels, or is being
    /// asked already, nothing changes.
    pub async fn choose_log_folder(&self) -> Result<bool, CommandError> {
        self.pick_log_folder(|_| {}).await
    }

    /// [`choose_log_folder`](Self::choose_log_folder), and makes `change` with
    /// it if a folder is chosen.
    async fn pick_log_folder(
        &self,
        change: impl FnOnce(&mut Settings) + Send + 'static,
    ) -> Result<bool, CommandError> {
        let shared = &self.shared;
        let Ok(_picking) = shared.picking_folder.try_lock() else {
            return Ok(false);
        };
        let Some(picked) = shared.pick_log_folder().await? else {
            return Ok(false);
        };
        let folder = shared.eve_logs_in(picked).await?;
        shared
            .change_log_setting(move |s| {
                s.eve_logs_folder = Some(folder);
                // It works: its chat logs were found just now.
                s.log_folder_trouble_told = false;
                change(s);
            })
            .await?;
        Ok(true)
    }

    /// Forgets the folder that the user chose, and reads the logs in the
    /// default ones again (F6 of #541). On a Mac, which has none, nothing is
    /// read then.
    pub async fn use_default_log_folders(&self) -> Result<(), CommandError> {
        self.shared
            .change_log_setting(|s| s.eve_logs_folder = None)
            .await
    }
}

impl<S: Sink> Shared<S> {
    /// Tells the characters' jump sources what is new in their logs, and that
    /// time has passed.
    async fn read_logs(&self, at: SystemTime) {
        let mut reader = self.log_reader.clone().lock_owned().await;
        let characters: Vec<u64> = self.characters.list().iter().map(|c| c.id).collect();
        let folders = self.log_folders();
        let read_in = folders.clone();
        // Files are read on a thread that nothing else waits for. The reader
        // leaves a read that never returns behind, so this ends.
        let read = tokio::task::spawn_blocking(move || {
            reader.look_in(folders);
            let news = reader.read(&characters, at);
            let status = reader.status();
            (reader, news, status)
        });
        // It fails only if the reader panicked, or at shutdown.
        let Ok((_reader, news, status)) = read.await else {
            return;
        };
        if !news.is_empty() {
            let told = news.iter().map(|&(id, news)| (id, Input::Log(news)));
            self.tell(told, false, at).await;
        }
        {
            // After the news: with a folder found, the characters' jump
            // sources show, and that is what they have been told.
            let mut model = self.model();
            // Unless it is about other folders than are read by now.
            if self.log_folders() == read_in {
                model.log_status = status;
            }
            self.note_who_is_online(&mut model);
            self.push_eve_logs(&mut model);
        }
        for (id, news) in &news {
            let system = match new_place(news) {
                Some(Place::System(system)) => Some(system.0),
                // ESI alone can say where that is (C5).
                Some(Place::Unusable) => None,
                Some(Place::Unknown) | None => continue,
            };
            self.poller.ask_soon(*id, system, at);
        }
        // Whatever was read, or wasn't: time passes for every character.
        self.tick_jump_sources(at).await;
        // Last, as it can write to the disk, which jumps needn't wait for.
        self.follow_chosen_folder(at).await;
    }

    /// Asks the user for a folder. `None` if they cancel.
    async fn pick_log_folder(&self) -> Result<Option<PathBuf>, CommandError> {
        let start = self.picker_start();
        let picker = self.folder_picker.clone();
        let (answer, answered) = oneshot::channel();
        // Not one of the runtime's threads: it waits for those when it shuts
        // down, and the user can leave the dialog open for ever.
        std::thread::spawn(move || {
            let _ = answer.send(picker.pick_folder("Choose EVE's logs folder", start.as_deref()));
        });
        let picked = answered
            .await
            .unwrap_or_else(|_| Err("it stopped working".into()));
        picked.map_err(|e| {
            let message = format!("The dialog for choosing a folder couldn't be opened: {e}");
            CommandError::new(ErrorKind::FolderPicker, message)
        })
    }

    /// Where the user is asked for a folder first: where the logs are read,
    /// or else where EVE keeps them on Windows and a Mac. It may not be
    /// there: looking would have macOS ask the user for permission (F3).
    fn picker_start(&self) -> Option<PathBuf> {
        let chosen = self.installation.settings().eve_logs_folder;
        let read = || match self.model().log_status.clone() {
            Some(LogStatus::Reading(path) | LogStatus::CantRead(path)) => Some(path),
            Some(LogStatus::Looking | LogStatus::NotFound) | None => None,
        };
        let usual = || {
            let mut folder = self.log_places.documents.clone()?;
            folder.extend(["EVE", "logs"]);
            Some(folder)
        };
        chosen.map(PathBuf::from).or_else(read).or_else(usual)
    }

    /// The path of EVE's `logs` folder, given the folder that the user
    /// picked (F7).
    async fn eve_logs_in(&self, picked: PathBuf) -> Result<String, CommandError> {
        let shown = picked.display().to_string();
        let files = self.log_files.clone();
        let found = tokio::task::spawn_blocking(move || eve_logs_picked(&picked, files)).await;
        // It is stored as text.
        let path = found.map(|found| found.map(|folder| folder.into_os_string().into_string()));
        match path {
            Ok(Ok(Ok(path))) => Ok(path),
            Ok(Err(NotEveLogs::NoChatLogs)) => Err(CommandError::new(
                ErrorKind::InvalidArgument,
                format!(
                    "{shown} has no chat logs. Choose EVE's logs folder, such as \
                     Documents/EVE/logs."
                ),
            )),
            Ok(Err(NotEveLogs::CantRead) | Ok(Err(_))) | Err(_) => Err(CommandError::new(
                ErrorKind::Storage,
                format!("Can't read {shown}."),
            )),
        }
    }

    /// Changes whether or where the logs are read, and pushes that. What a
    /// held jump waits for stays as it is (C8).
    async fn change_log_setting(
        &self,
        change: impl FnOnce(&mut Settings) + Send + 'static,
    ) -> Result<(), CommandError> {
        let folders = self.log_folders();
        self.installation.update_settings(change).await?;
        let mut model = self.model();
        if self.log_folders() != folders {
            model.log_status = None;
        }
        model.log_notices.start_over();
        self.push_eve_logs(&mut model);
        Ok(())
    }

    /// Whether the logs are read: as the user chose, or by default.
    fn reads_logs(&self) -> bool {
        self.log_folders() != LogFolders::Off
    }

    /// Whether there is a folder to read them in, or places to look for one.
    fn has_folder(&self) -> bool {
        self.log_places.os.has_default_folders()
            || self.installation.settings().eve_logs_folder.is_some()
    }

    /// Where the logs are read now: nowhere on a Mac until the user has
    /// chosen a folder (V3).
    fn log_folders(&self) -> LogFolders {
        let os = self.log_places.os;
        let settings = self.installation.settings();
        let is_on = (settings.read_eve_logs).unwrap_or(os.reads_logs_by_default());
        match settings.eve_logs_folder {
            _ if !is_on => LogFolders::Off,
            Some(folder) => LogFolders::Given(vec![folder.into()]),
            None if os.has_default_folders() => LogFolders::Default(self.log_places.clone()),
            None => LogFolders::Off,
        }
    }

    /// Pushes the `installation` topic if what it says of EVE's logs
    /// changed: by the setting or by what reading them came to. The
    /// `characters` topic too, if it names jump sources now or doesn't any
    /// more.
    pub(super) fn push_eve_logs(&self, model: &mut Model) {
        let eve_logs = self.eve_logs_topic(model);
        if model.eve_logs != eve_logs {
            let shown_before = self.jump_sources_shown(model);
            model.eve_logs = eve_logs;
            self.sink.emit(&model.installation());
            if self.jump_sources_shown(model) != shown_before {
                self.changed(model, Change::CharacterDetails);
            }
        }
    }

    /// The setting is read here, with the model locked, so that the last push
    /// always says what it is.
    pub(super) fn eve_logs_topic(&self, model: &Model) -> topic::EveLogs {
        let read = self.reads_logs();
        // Not read for the first time yet.
        let status = || model.log_status.clone().unwrap_or(LogStatus::Looking);
        topic::EveLogs {
            read,
            status: read.then(|| status().into()),
            folder_chosen: self.installation.settings().eve_logs_folder.is_some(),
            on_a_mac: self.log_places.os == Os::MacOs,
            notice: self.log_notice(model),
        }
    }
}

/// Where a new line of a log puts its character, for ESI to be asked about
/// (E2 of #541).
fn new_place(news: &LogNews) -> Option<Place> {
    match news {
        LogNews::Arrived(Arrival {
            place,
            kind: LineKind::StartsFile | LineKind::Next,
            ..
        }) => Some(*place),
        _ => None,
    }
}
