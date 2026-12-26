//! Finds EVE's logs folders on this computer (F5 of #541). The places are
//! from `docs/research/eve-log-locations.md` on the branch
//! `research/eve-log-locations`.

use std::collections::BTreeSet;
use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::LogFiles;
use super::worker::Worker;

/// The most that is read of Steam's list of libraries, in bytes.
const LIBRARY_LIST_BYTES: u64 = 1 << 20;

/// An operating system that Polarized runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    /// Linux, and any other: EVE runs in Wine there.
    Linux,
}

impl Os {
    /// The one this program runs on.
    pub fn current() -> Self {
        match env::consts::OS {
            "windows" => Self::Windows,
            "macos" => Self::MacOs,
            _ => Self::Linux,
        }
    }

    /// Whether there are default folders to look in. On a Mac that would have
    /// the system ask the user for permission (F3 of #541).
    pub fn has_default_folders(self) -> bool {
        self != Self::MacOs
    }

    /// Whether logs are read until the user chooses (F2 and F3 of #541).
    /// This is the one place to change that for a system on which reading
    /// them turns out not to work.
    pub fn reads_logs_by_default(self) -> bool {
        match self {
            Self::Windows | Self::Linux => true,
            Self::MacOs => false,
        }
    }
}

/// What tells where EVE's client keeps its logs: the operating system and
/// its base folders, as far as they are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogPlaces {
    pub os: Os,
    /// The user's home folder.
    pub home: Option<PathBuf>,
    /// The user's Documents folder, wherever the system says it is.
    pub documents: Option<PathBuf>,
}

impl LogPlaces {
    /// Those of this computer. Never for tests: they would read the
    /// developer's own logs.
    pub fn of_this_computer() -> Self {
        Self {
            os: Os::current(),
            home: dirs::home_dir(),
            documents: dirs::document_dir(),
        }
    }

    /// Where EVE keeps its `logs` folder on Windows and a Mac. It may not be
    /// there: this looks at nothing.
    pub fn usual_folder(&self) -> Option<PathBuf> {
        self.documents.as_deref().map(logs_in)
    }

    /// The default folders: EVE's `logs` folder in every known place where
    /// there is one with chat logs, each once. Always empty on a Mac, where
    /// looking would have the system ask the user for permission (F3).
    pub fn folders(&self, files: &dyn LogFiles) -> Vec<PathBuf> {
        let mut seen = BTreeSet::new();
        let documents = self.documents_folders(files);
        let mut folders: Vec<_> = documents.iter().map(|folder| logs_in(folder)).collect();
        folders.retain(|folder| {
            match files.resolve(&folder.join("Chatlogs")) {
                Ok(resolved) => seen.insert(resolved),
                // One that is there and can't be read is for the user to
                // know about.
                Err(error) => !is_missing(&error),
            }
        });
        folders
    }

    /// The Documents folders that an EVE client may use, there or not.
    fn documents_folders(&self, files: &dyn LogFiles) -> Vec<PathBuf> {
        match self.os {
            Os::MacOs => Vec::new(),
            Os::Windows => Vec::from_iter(self.documents.clone()),
            Os::Linux => {
                let prefixes = self.home.iter().flat_map(|home| wine_prefixes(home, files));
                let mut folders: Vec<_> = prefixes
                    .flat_map(|prefix| documents_in(&prefix, files))
                    .collect();
                folders.extend(self.documents.clone());
                folders
            }
        }
    }
}

/// EVE's `logs` folder in the Documents folder `documents`.
fn logs_in(documents: &Path) -> PathBuf {
    documents.join("EVE").join("logs")
}

/// Why a folder that the user picked can't be used (F7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotEveLogs {
    /// There is no folder of chat logs where one would be.
    NoChatLogs,
    /// There is one, but listing it failed or didn't return.
    CantRead,
}

/// EVE's `logs` folder, given the folder that the user picked: `EVE`, `logs`
/// or `Chatlogs` (F7). Nothing outside `picked` is looked at, as a Mac would
/// ask the user for permission. Reads files, so it can take a while, but not
/// for ever.
pub fn eve_logs_picked(picked: &Path, files: Arc<dyn LogFiles>) -> Result<PathBuf, NotEveLogs> {
    let picked = picked.to_owned();
    let mut worker = Worker::default();
    worker.start(move || Ok(logs_folder(&picked, &*files)));
    match worker.take() {
        Some(Ok(found)) => found,
        // Too late, or it panicked.
        None | Some(Err(_)) => Err(NotEveLogs::CantRead),
    }
}

fn logs_folder(picked: &Path, files: &dyn LogFiles) -> Result<PathBuf, NotEveLogs> {
    let is_chatlogs =
        (picked.file_name()).is_some_and(|name| name.eq_ignore_ascii_case("Chatlogs"));
    let parent = picked.parent().filter(|_| is_chatlogs);
    let folders = [Some(picked.to_owned()), Some(picked.join("logs"))];
    let folders = folders.into_iter().chain([parent.map(Path::to_owned)]);
    for logs in folders.flatten() {
        match files.list(&logs.join("Chatlogs")) {
            Ok(_) => return Ok(logs),
            Err(error) if is_missing(&error) => {}
            Err(_) => return Err(NotEveLogs::CantRead),
        }
    }
    Err(NotEveLogs::NoChatLogs)
}

/// Whether `error` says that there is nothing at a path.
pub(super) fn is_missing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// The Wine prefixes under `home` that EVE may run in: Steam's for EVE in
/// each of its libraries, Lutris's and Wine's own.
fn wine_prefixes(home: &Path, files: &dyn LogFiles) -> Vec<PathBuf> {
    let mut prefixes = Vec::new();
    for steam in [
        ".local/share/Steam",
        // A link to Steam's folder, wherever that is.
        ".steam/steam",
        // Flatpak and Snap.
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        "snap/steam/common/.local/share/Steam",
    ] {
        let steam = home.join(steam);
        let list = steam.join("steamapps/libraryfolders.vdf");
        let list = files.read(&list, 0, LIBRARY_LIST_BYTES).unwrap_or_default();
        let libraries = library_paths(&String::from_utf8_lossy(&list));
        prefixes.extend(
            ([steam].into_iter().chain(libraries))
                // EVE's app ID.
                .map(|library| library.join("steamapps/compatdata/8500/pfx")),
        );
    }
    prefixes.push(home.join("Games/eve-online"));
    prefixes.push(home.join(".wine"));
    prefixes
}

/// The libraries that Steam's `libraryfolders.vdf` lists, on lines such as
/// `"path"  "/mnt/games/SteamLibrary"`.
fn library_paths(list: &str) -> Vec<PathBuf> {
    (list.lines())
        .filter_map(|line| {
            let value = line.trim().strip_prefix("\"path\"")?.trim();
            let path = value.strip_prefix('"')?.strip_suffix('"')?;
            Some(path.replace("\\\\", "\\").into())
        })
        .collect()
}

/// The Documents folder of every user in the Wine prefix `prefix`.
fn documents_in(prefix: &Path, files: &dyn LogFiles) -> Vec<PathBuf> {
    let mut users = files
        .list(&prefix.join("drive_c/users"))
        .unwrap_or_default();
    users.sort();
    users.iter().map(|user| user.join("Documents")).collect()
}
