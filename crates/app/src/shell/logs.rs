//! Reading the characters' Local chat logs, in a loop of its own (R1 of
//! #541): nothing here waits for ESI, or for a lock held while waiting for
//! it. The setting that switches it off is here too, with what Settings says
//! about it (F4 and N1).

use super::*;

use polarized_eve_logs::{Arrival, Input, LineKind, LogFolders, LogNews, LogStatus, Os, Place};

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
    /// file or folder is opened any more.
    pub async fn set_log_reading(&self, on: bool) -> Result<(), CommandError> {
        self.shared
            .installation
            .update_settings(move |s| s.read_eve_logs = Some(on))
            .await?;
        self.shared.push_eve_logs(&mut self.model());
        Ok(())
    }
}

impl<S: Sink> Shared<S> {
    /// Tells the characters' jump sources what is new in their logs, and that
    /// time has passed.
    async fn read_logs(&self, at: SystemTime) {
        let mut reader = self.log_reader.clone().lock_owned().await;
        let characters: Vec<u64> = self.characters.list().iter().map(|c| c.id).collect();
        let folders = self.log_folders();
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
            model.log_status = status;
            self.push_eve_logs(&mut model);
        }
        for (id, news) in &news {
            if let Some(system) = names_system_now(news) {
                self.poller.ask_soon(*id, system.0, at);
            }
        }
        // Whatever was read, or wasn't: time passes for every character.
        self.tick_jump_sources(at).await;
    }

    /// Whether the logs are read: as the user chose, or by default.
    fn reads_logs(&self) -> bool {
        (self.installation.settings().read_eve_logs)
            .unwrap_or_else(|| self.log_places.os.reads_logs_by_default())
    }

    /// Where the logs are read now.
    fn log_folders(&self) -> LogFolders {
        if self.reads_logs() {
            LogFolders::Default(self.log_places.clone())
        } else {
            LogFolders::Off
        }
    }

    /// Pushes the `installation` topic if what it says of EVE's logs
    /// changed: by the setting or by what reading them came to. The
    /// `characters` topic too, if it names jump sources now or doesn't any
    /// more.
    fn push_eve_logs(&self, model: &mut Model) {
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
    pub(super) fn eve_logs_topic(&self, model: &Model) -> Option<topic::EveLogs> {
        if self.log_places.os == Os::MacOs {
            // It needs a folder that the user has chosen (F3).
            return None;
        }
        let read = self.reads_logs();
        // Not read for the first time yet.
        let status = || model.log_status.clone().unwrap_or(LogStatus::Looking);
        Some(topic::EveLogs {
            read,
            status: read.then(|| status().into()),
        })
    }
}

/// The system a new line of a log puts its character in, for ESI to be asked
/// about (E2 of #541).
fn names_system_now(news: &LogNews) -> Option<SystemId> {
    match news {
        LogNews::Arrived(Arrival {
            place: Place::System(system),
            kind: LineKind::StartsFile | LineKind::Next,
            ..
        }) => Some(*system),
        _ => None,
    }
}
