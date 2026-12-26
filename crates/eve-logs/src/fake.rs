//! Stand-ins for an EVE client that writes a chat log and for a file system
//! that gives trouble, for tests here and in `app` (feature `fake`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::SystemTime;

use crate::{Disk, FileStatus, LogFiles};

/// A chat log as an English client writes it, byte for byte: UTF-16LE, with
/// a byte order mark at the start of the file and of every line.
#[derive(Debug)]
pub struct FakeLog {
    path: PathBuf,
}

impl FakeLog {
    /// The Local chat log of `character_id`, named `listener`, who logged in
    /// at `started`: a new file in the EVE logs folder `logs`, with nothing
    /// in it but its header.
    pub fn start(logs: &Path, character_id: u64, listener: &str, started: SystemTime) -> Self {
        Self::start_channel(logs, character_id, listener, started, "Local", "local")
    }

    /// The same for the channel named `channel`, whose ID is `channel_id`.
    pub fn start_channel(
        logs: &Path,
        character_id: u64,
        listener: &str,
        started: SystemTime,
        channel: &str,
        channel_id: &str,
    ) -> Self {
        let folder = logs.join("Chatlogs");
        fs::create_dir_all(&folder).expect("the logs folder can be made");
        let session = eve_time(started);
        let digits = session.replace(['.', ':'], "").replace(' ', "_");
        let log = Self {
            path: folder.join(format!("{channel}_{digits}_{character_id}.txt")),
        };
        let ruler = format!("{}{}\n\n", " ".repeat(8), "-".repeat(63));
        let fields = [
            ("Channel ID:", channel_id),
            ("Channel Name:", channel),
            ("Listener:", listener),
            ("Session started:", &session),
        ];
        let fields: String = fields
            .iter()
            .map(|(key, value)| format!("{}{key:<17}{value}\n", " ".repeat(10)))
            .collect();
        log.write(&utf16(&format!(
            "\u{feff}\r\n\r\n\n\n{ruler}{}{ruler}",
            fields
        )));
        log
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes that the character arrived in `system` at `at`.
    pub fn arrive(&self, at: SystemTime, system: &str) {
        self.line(
            at,
            "EVE System",
            &format!("Channel changed to Local : {system}"),
        );
    }

    /// Writes a message by `sender`: the client or a player.
    pub fn line(&self, at: SystemTime, sender: &str, text: &str) {
        let at = eve_time(at);
        self.write(&utf16(&format!("\u{feff}[ {at} ] {sender} > {text}\r\n")));
    }

    /// Writes `bytes` as they are, such as half a line.
    pub fn write(&self, bytes: &[u8]) {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| file.write_all(bytes))
            .expect("the log can be written");
    }
}

/// `text` as the client encodes it.
pub fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// `at` in whole seconds as the client writes it: `2026.08.27 19:25:21`.
fn eve_time(at: SystemTime) -> String {
    let rfc3339 = humantime::format_rfc3339_seconds(at).to_string();
    rfc3339.replace('-', ".").replace('T', " ").replace('Z', "")
}

/// The files on the disk, except for the trouble a test gives them. Counts
/// what is read.
#[derive(Debug, Default)]
pub struct FakeFiles {
    state: Mutex<FakeState>,
    answers_again: Condvar,
}

#[derive(Debug, Default)]
struct FakeState {
    locked: BTreeSet<PathBuf>,
    hanging: BTreeSet<PathBuf>,
    online_only: BTreeSet<PathBuf>,
    reads: BTreeMap<PathBuf, Vec<u64>>,
    asked: usize,
}

impl FakeFiles {
    /// Makes every read of `path`, a file or a folder, fail. The error says
    /// more than a real one: the path, with a character's ID in it, and what
    /// is in the file. So a test can tell whether it gets out (V1 of #541).
    pub fn lock(&self, path: &Path) {
        self.state().locked.insert(path.into());
    }

    pub fn unlock(&self, path: &Path) {
        self.state().locked.remove(path);
    }

    /// Makes every read of `path`, a file or a folder, wait until
    /// [`answer_again`](Self::answer_again).
    pub fn hang(&self, path: &Path) {
        self.state().hanging.insert(path.into());
    }

    /// Lets the reads of `path` go on, those that are waiting too.
    pub fn answer_again(&self, path: &Path) {
        self.state().hanging.remove(path);
        self.answers_again.notify_all();
    }

    /// Marks the file at `path` as one whose content isn't on this computer.
    pub fn keep_online_only(&self, path: &Path) {
        self.state().online_only.insert(path.into());
    }

    /// How many bytes each read of the file at `path` gave. Empty if it was
    /// never opened.
    pub fn reads(&self, path: &Path) -> Vec<u64> {
        self.state().reads.get(path).cloned().unwrap_or_default()
    }

    /// How often anything was asked about a file or a folder, whether or not
    /// it is there.
    pub fn asked(&self) -> usize {
        self.state().asked
    }

    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().expect("no test panics while holding it")
    }

    /// Gives a read of `path` its trouble.
    fn access(&self, path: &Path) -> io::Result<()> {
        self.state().asked += 1;
        let state = (self.answers_again)
            .wait_while(self.state(), |state| state.hanging.contains(path))
            .expect("no test panics while holding it");
        if state.locked.contains(path) {
            let content = fs::read(path).unwrap_or_default();
            let units: Vec<_> = (content.as_chunks().0.iter())
                .map(|unit| u16::from_le_bytes(*unit))
                .collect();
            let content = String::from_utf16_lossy(&units);
            return Err(io::Error::other(format!("{path:?} is locked: {content}")));
        }
        Ok(())
    }
}

impl LogFiles for FakeFiles {
    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        self.access(folder)?;
        Disk.list(folder)
    }

    /// Works for a locked file too, as on Windows.
    fn status(&self, path: &Path) -> io::Result<FileStatus> {
        self.state().asked += 1;
        Ok(FileStatus {
            is_online_only: self.state().online_only.contains(path),
            ..Disk.status(path)?
        })
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        self.access(path)?;
        Disk.resolve(path)
    }

    fn read(&self, path: &Path, offset: u64, limit: u64) -> io::Result<Vec<u8>> {
        self.state().reads.entry(path.into()).or_default();
        self.access(path)?;
        let bytes = Disk.read(path, offset, limit)?;
        let mut state = self.state();
        let reads = state.reads.entry(path.into()).or_default();
        reads.push(bytes.len() as u64);
        Ok(bytes)
    }
}
