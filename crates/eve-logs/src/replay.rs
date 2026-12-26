//! Replays a whole log folder, for the developer tool `replay-logs`
//! (feature `replay`): every session of every character, as if Polarized had
//! run all along and ESI had never answered.
//!
//! [`LogReader`] and [`JumpSource`] do the work, as in the app. Here is only
//! what makes the past happen again, and the counting. Nothing but numbers
//! gets out (V1).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::jump_source::FLAPPING;
use crate::log_reader::{ChatLog, Session};
use crate::{
    Disk, FileStatus, Input, JumpSource, LineKind, LogFiles, LogFolders, LogNews, LogReader,
    Outcome, Place, Settlement,
};

/// What a replay found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Local logs that name at least one system.
    pub logs: usize,
    /// Every jump the jump source told of, through a stargate or not. With
    /// ESI silent, respawns are among them (X1).
    pub jumps: usize,
    /// See [`LogReader::unrecognised_lines`].
    pub unrecognised_lines: usize,
    /// Arrivals whose name doesn't stand for exactly one system (R8).
    pub unusable_names: usize,
    /// See [`JumpSource::flapping_changes`].
    pub flapping_changes: usize,
    /// Chat logs, of any channel, that couldn't be read or are kept online
    /// only. Nothing in them is counted.
    pub unreadable_files: usize,
}

impl fmt::Display for Counts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let too_close = format!("Changes less than {} s apart:", FLAPPING.as_secs());
        for (what, count) in [
            ("Local logs replayed:", self.logs),
            ("Jumps:", self.jumps),
            ("Unrecognised client lines:", self.unrecognised_lines),
            ("Names that match no system:", self.unusable_names),
            (&too_close, self.flapping_changes),
            ("Files that can't be read:", self.unreadable_files),
        ] {
            writeln!(f, "{what:<28} {count}")?;
        }
        Ok(())
    }
}

/// What `replay-logs` does with `args`, the arguments it is given. An error
/// is what to tell the user, and names nothing from the arguments or the
/// logs.
pub fn run(args: &[OsString]) -> Result<Counts, &'static str> {
    let [folder] = args else {
        return Err("usage: replay-logs <EVE's logs folder>");
    };
    // Only the kind: whatever else an error says may name the folder.
    replay(Path::new(folder), Arc::new(Disk)).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => "error: there is no Chatlogs folder in that folder",
        io::ErrorKind::PermissionDenied => "error: no permission to read that folder",
        _ => "error: that folder can't be read",
    })
}

/// Replays the logs in `logs`, an EVE `logs` folder, which is read through
/// `files`. Fails only if the chat logs can't be listed.
pub fn replay(logs: &Path, files: Arc<dyn LogFiles>) -> io::Result<Counts> {
    let mut characters: BTreeMap<u64, BTreeMap<Session, Vec<PathBuf>>> = BTreeMap::new();
    let listed = files.list(&logs.join("Chatlogs"))?;
    for log in listed.into_iter().filter_map(ChatLog::named) {
        let sessions = characters.entry(log.character_id).or_default();
        sessions.entry(log.session).or_default().push(log.path);
    }
    let past = Arc::new(PastFiles {
        files,
        state: Mutex::default(),
    });
    let mut counts = Counts::default();
    for (id, sessions) in characters {
        counts.add_character(id, sessions.into_values(), logs, &past);
    }
    counts.unreadable_files = past.state().unreadable.len();
    Ok(counts)
}

impl Counts {
    /// Replays the character `id`, whose client started `sessions`, each some
    /// files at once, in this order.
    fn add_character(
        &mut self,
        id: u64,
        sessions: impl Iterator<Item = Vec<PathBuf>>,
        logs: &Path,
        past: &Arc<PastFiles>,
    ) {
        /// Long enough for the reader to list the folder again.
        const NEXT_LOOK: Duration = Duration::from_secs(60);
        /// Long enough to settle what is held when the last log ends.
        const AFTERWARDS: Duration = Duration::from_secs(3600);

        let mut reader = LogReader::new(past.clone());
        reader.look_in(LogFolders::Given(vec![logs.into()]));
        let mut looked_at = UNIX_EPOCH;
        // Only what is new since the reader's first look counts from its
        // start (J2), so there is nothing yet.
        past.state().present.clear();
        reader.read(&[id], looked_at);

        let mut source = JumpSource::default();
        // Each line is read when it was written.
        let mut now = UNIX_EPOCH;
        for files in sessions {
            // The files before are done with. Listing them every time would
            // take long.
            past.state().present = files;
            looked_at += NEXT_LOOK;
            for news in read_all(&mut reader, id, looked_at) {
                let LogNews::Arrived(arrival) = news else {
                    // Trouble is with reading now, not in the past.
                    continue;
                };
                now = now.max(arrival.at);
                self.logs += usize::from(arrival.kind == LineKind::StartsFile);
                self.unusable_names += usize::from(arrival.place == Place::Unusable);
                self.add_jumps(&source.hear(Input::Log(news), now));
            }
        }
        self.add_jumps(&source.hear(Input::Tick, now + AFTERWARDS));
        self.unrecognised_lines += reader.unrecognised_lines();
        self.flapping_changes += source.flapping_changes();
    }

    fn add_jumps(&mut self, outcomes: &[Outcome]) {
        let is_jump = |outcome: &&Outcome| match outcome {
            Outcome::Jumped { .. } => true,
            Outcome::Settled { how, .. } => matches!(how, Settlement::Jumped { .. }),
            // A held jump counts once it is settled.
            Outcome::Respawned { .. } | Outcome::Held { .. } => false,
        };
        self.jumps += outcomes.iter().filter(is_jump).count();
    }
}

/// Everything the files present tell, however long the disk takes.
fn read_all(reader: &mut LogReader, id: u64, now: SystemTime) -> Vec<LogNews> {
    let mut all = Vec::new();
    loop {
        let news = reader.read(&[id], now);
        all.extend(news.into_iter().map(|(_, news)| news));
        let trouble =
            (all.iter()).rfind(|news| matches!(news, LogNews::Trouble | LogNews::TroubleOver));
        if trouble != Some(&LogNews::Trouble) {
            return all;
        }
        // A read is late, or has failed. A file isn't tried twice, so that
        // comes to an end.
        thread::sleep(Duration::from_millis(10));
    }
}

/// The files as they were at some time in the past: only some are there yet.
#[derive(Debug)]
struct PastFiles {
    files: Arc<dyn LogFiles>,
    state: Mutex<PastState>,
}

#[derive(Debug, Default)]
struct PastState {
    /// What a listing finds.
    present: Vec<PathBuf>,
    unreadable: BTreeSet<PathBuf>,
}

impl PastFiles {
    fn state(&self) -> MutexGuard<'_, PastState> {
        self.state.lock().expect("nothing panics while holding it")
    }

    /// Notes that `path` can't be read if `result` is an error.
    fn note<T>(&self, path: &Path, result: io::Result<T>) -> io::Result<T> {
        if result.is_err() {
            self.state().unreadable.insert(path.into());
        }
        result
    }
}

impl LogFiles for PastFiles {
    fn list(&self, _: &Path) -> io::Result<Vec<PathBuf>> {
        Ok(self.state().present.clone())
    }

    fn status(&self, path: &Path) -> io::Result<FileStatus> {
        if self.state().unreadable.contains(path) {
            // The reader leaves such a file alone. It would try any other
            // again and again.
            return Ok(FileStatus {
                size: 0,
                is_online_only: true,
            });
        }
        let status = self.note(path, self.files.status(path))?;
        if status.is_online_only {
            self.state().unreadable.insert(path.into());
        }
        Ok(status)
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        self.files.resolve(path)
    }

    fn read(&self, path: &Path, offset: u64, limit: u64) -> io::Result<Vec<u8>> {
        self.note(path, self.files.read(path, offset, limit))
    }
}
