//! Polarized local storage: plain files under a data directory (ADR 0005).
//!
//! The caller passes in the data directory. Everything in it is a plain file:
//!
//! ```text
//! <data_dir>/
//!   installation.json        format_version, characters, settings
//!   LOCK                     one process per data directory
//!   tor/                     Arti state (M2, not written here yet)
//!   maps/<map_id>/
//!     map.json               map ID, current epoch, onion nickname, actor ID,
//!                            map secret, switches, known peers; for a gated
//!                            map its policy, dropped peers, and its owner
//!                            key, this member's signing key and the signed
//!                            snapshots (ACL, ADR 0018) (0600 on Unix)
//!     affiliations.json      the affiliation cache: each character's corp,
//!                            alliance and when ESI last said so
//!     web.json               the UI's last picture of the map in the web
//!                            layout, kept as it came
//!     epochs/<seq>-<id>/
//!       snapshot.am          a saved MapDocument
//!       changes/             one file per change since the snapshot
//!       sync/<peer>.bin      per-peer sync state, by onion address
//! ```
//!
//! # Use
//!
//! [`DataDir::open`] takes the `LOCK` and reads (or creates)
//! `installation.json`. It refuses a data directory another [`DataDir`] holds
//! ([`OpenError::Locked`]) or one written by a newer version
//! ([`OpenError::NewerFormat`]).
//!
//! Each map is a [`MapFiles`], from [`DataDir::create_map`] or
//! [`DataDir::maps`]. Its owner appends each change with
//! [`MapFiles::append_change`] before reporting the edit as done, and folds the
//! changes into a new snapshot with [`MapFiles::compact`] once
//! [`MapFiles::needs_compaction`] says so, and on clean shutdown.
//! [`MapFiles::load`] returns the snapshot plus every change file still there,
//! which the caller applies in order; applying a change twice is harmless.
//!
//! Every write goes to a temp file, is fsynced and is then renamed into place.
//! The lock is held until the [`DataDir`] and every [`MapFiles`] taken from it
//! are dropped.
//!
//! This crate stores bytes and records; it never interprets a map document.

// Without fsync, a crash of the machine can lose or cut short what was written
// (ADR 0005). Runtime's `fixtures` feature turns this one on (#707).
#[cfg(all(feature = "no-fsync", not(debug_assertions)))]
compile_error!("the `no-fsync` feature is for tests of debug builds only");

use std::collections::BTreeSet;
use std::fmt;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use polarized_core::{EolStage, MapId, MassState, Preference, RouteSettings, Size, SystemId};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

mod affiliations;
mod fsutil;
mod map;
mod web_picture;

pub use affiliations::{AffiliationRecord, read_affiliations, write_affiliations};
pub use map::{
    DroppedPeerRecord, GateDrops, MapFiles, MapRecord, MapSecret, PresenceShown, RolesRecord,
    SeenOnline, ShipShown, SigningSecret, StoredDocument,
};

use fsutil::Access;

/// The newest `installation.json` format this version reads and writes.
pub const FORMAT_VERSION: u32 = 1;

/// After more than this many change files a map should be compacted.
pub const MAX_CHANGE_FILES: usize = 10;

const INSTALLATION_FILE: &str = "installation.json";
const LOCK_FILE: &str = "LOCK";
const MAPS_DIR: &str = "maps";

/// `installation.json`: what this installation knows outside any map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallationRecord {
    pub format_version: u32,
    #[serde(default)]
    pub characters: Vec<Character>,
    #[serde(default)]
    pub settings: Settings,
}

impl Default for InstallationRecord {
    fn default() -> Self {
        Self {
            format_version: FORMAT_VERSION,
            characters: Vec::new(),
            settings: Settings::default(),
        }
    }
}

/// A character logged in on this installation (ESI comes in later tickets).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    /// The EVE character ID.
    pub id: u64,
    pub name: String,
}

/// Installation-wide settings. Every field has a default, so settings written
/// by an older version still open, and unknown fields are ignored, so one an
/// older version wrote and this one dropped (`eol_threshold_minutes`) is too.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The map the app shows, if one was chosen. It may name a map that is
    /// gone; the app falls back to another map then.
    #[serde(default)]
    pub active_map: Option<MapId>,
    /// The user has confirmed, once, that a character may be switched on
    /// in more than one map (a shared character, ADR 0003).
    #[serde(default, alias = "linked_maps_warned")]
    pub shared_characters_confirmed: bool,
    /// The user switched off the check for new versions (#474).
    #[serde(default)]
    pub update_check_off: bool,
    /// The newest version whose notice the user dismissed (#474), such as
    /// `0.11.0`: neither it nor an earlier one is announced again.
    #[serde(default)]
    pub dismissed_version: Option<String>,
    /// What the user chose for zKillboard's kills, or `None` if they never
    /// did. A default can then change with a version, so none is ever
    /// written here: [`KillsChoice::default`] is what `None` stands for.
    #[serde(
        default,
        deserialize_with = "known_choice",
        skip_serializing_if = "Option::is_none"
    )]
    pub kills: Option<KillsChoice>,
    /// The warning range the user chose, in jumps, or `None` if they never
    /// did, as with `kills`. Read it with [`Settings::warning_range`].
    #[serde(
        default,
        deserialize_with = "known_choice",
        skip_serializing_if = "Option::is_none"
    )]
    pub kill_warning_range: Option<u32>,
    /// The user switched off the sound of a kill warning (spec #382 §9.3).
    #[serde(default)]
    pub kill_sound_off: bool,
    /// The user switched off the desktop notification for a kill warning.
    #[serde(default)]
    pub kill_notification_off: bool,
    /// Which routes the user chose to prefer (spec #614, L13), or `None` if
    /// they never did, as with `kills`. Read it with
    /// [`Settings::route_settings`].
    #[serde(
        default,
        deserialize_with = "known_choice",
        skip_serializing_if = "Option::is_none"
    )]
    pub route_preference: Option<Preference>,
    /// Which connections near their end of life the user chose to have
    /// routes count on, as with `route_preference`.
    #[serde(
        default,
        deserialize_with = "known_choice",
        skip_serializing_if = "Option::is_none"
    )]
    pub route_eol: Option<RouteEol>,
    /// Which connections low on mass the user chose to have routes count on,
    /// as with `route_preference`.
    #[serde(
        default,
        deserialize_with = "known_choice",
        skip_serializing_if = "Option::is_none"
    )]
    pub route_mass: Option<RouteMass>,
    /// The smallest hole the user chose for routes, as with
    /// `route_preference`.
    #[serde(
        default,
        deserialize_with = "known_choice",
        skip_serializing_if = "Option::is_none"
    )]
    pub route_smallest_hole: Option<SmallestHole>,
    /// Whether the user chose to have jumps mapped from EVE's logs (#541),
    /// or `None` if they never did, as with `kills`. The default depends on
    /// the operating system, so it is for the app to say.
    #[serde(
        default,
        deserialize_with = "known_choice",
        skip_serializing_if = "Option::is_none"
    )]
    pub read_eve_logs: Option<bool>,
    /// The path of EVE's `logs` folder that the user chose, or `None` to
    /// look in the default ones (#541).
    #[serde(
        default,
        deserialize_with = "known_choice",
        skip_serializing_if = "Option::is_none"
    )]
    pub eve_logs_folder: Option<String>,
    /// The user was told that the chosen folder can't be read, and it hasn't
    /// worked since (#541).
    #[serde(default)]
    pub log_folder_trouble_told: bool,
    /// The user dismissed the hint for a Mac that jumps can be mapped from
    /// EVE's logs (#541).
    #[serde(default)]
    pub mac_log_hint_dismissed: bool,
    /// The private destinations (spec #614, D7): systems on this
    /// installation's Destinations list, whichever map is shown. One may be
    /// a system this version doesn't know.
    #[serde(default)]
    pub private_destinations: BTreeSet<SystemId>,
}

/// The widest warning range there is, in jumps.
pub const MAX_WARNING_RANGE: u32 = 10;

/// The warning range until the user chooses one, in jumps.
const DEFAULT_WARNING_RANGE: u32 = 3;

impl Settings {
    /// The most jumps away from a character a kill can be and still give a
    /// kill warning, at most [`MAX_WARNING_RANGE`].
    pub fn warning_range(&self) -> u32 {
        self.kill_warning_range
            .unwrap_or(DEFAULT_WARNING_RANGE)
            .min(MAX_WARNING_RANGE)
    }

    /// By which settings routes are chosen: the user's choices, and the
    /// default for each they never made.
    pub fn route_settings(&self) -> RouteSettings {
        RouteSettings {
            preference: self.route_preference.unwrap_or_default(),
            eol: self.route_eol.unwrap_or_default().into(),
            mass: self.route_mass.unwrap_or_default().into(),
            smallest_hole: self.route_smallest_hole.unwrap_or_default().into(),
        }
    }
}

/// What this installation does with zKillboard's kills (spec #382 §9).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KillsChoice {
    /// It never contacts zKillboard and shows none.
    Off,
    /// It shows them, and never warns.
    Show,
    /// It shows them, and warns of those near a character.
    #[default]
    ShowAndWarn,
}

/// Which connections near their end of life routes count on (spec #614, L13).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteEol {
    None,
    /// Those at EOL 4h.
    #[default]
    Eol4h,
    /// Those at EOL 1h too.
    Eol1h,
}

impl From<RouteEol> for Option<EolStage> {
    fn from(eol: RouteEol) -> Self {
        match eol {
            RouteEol::None => None,
            RouteEol::Eol4h => Some(EolStage::Eol4h),
            RouteEol::Eol1h => Some(EolStage::Eol1h),
        }
    }
}

/// Which connections low on mass routes count on (spec #614, L13).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteMass {
    None,
    /// Those with reduced mass.
    #[default]
    Reduced,
    /// Those with critical mass too.
    Critical,
}

impl From<RouteMass> for Option<MassState> {
    fn from(mass: RouteMass) -> Self {
        match mass {
            RouteMass::None => None,
            RouteMass::Reduced => Some(MassState::Reduced),
            RouteMass::Critical => Some(MassState::Critical),
        }
    }
}

/// The smallest hole a route may go through (spec #614, L13).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SmallestHole {
    /// Size plays no part, known or not.
    #[default]
    Any,
    M,
    L,
    Xl,
}

impl From<SmallestHole> for Option<Size> {
    fn from(smallest: SmallestHole) -> Self {
        match smallest {
            SmallestHole::Any => None,
            SmallestHole::M => Some(Size::M),
            SmallestHole::L => Some(Size::L),
            SmallestHole::Xl => Some(Size::Xl),
        }
    }
}

/// Reads a choice between a few values. One this version doesn't know, from
/// a later version, counts as none made, so that the rest still opens.
fn known_choice<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
}

/// An open data directory. Holds its `LOCK` while it, or any [`MapFiles`]
/// taken from it, is alive.
#[derive(Debug)]
pub struct DataDir {
    root: PathBuf,
    lock: Arc<Lock>,
    /// What `installation.json` holds. Only locked for a moment, never while
    /// writing: a write can take seconds on a slow disk.
    installation: Mutex<InstallationRecord>,
    /// Held while `installation.json` is changed and written, so that each
    /// change starts from the one before. Taken before `installation`.
    writing_installation: Mutex<()>,
}

/// The open, exclusively locked `LOCK` file. Dropping it releases the lock.
#[derive(Debug)]
pub(crate) struct Lock(#[allow(dead_code)] File);

impl DataDir {
    /// Opens the data directory at `root`, creating it if needed.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, OpenError> {
        let root = root.into();
        fs::create_dir_all(root.join(MAPS_DIR)).map_err(|e| StoreError::io(&root, e))?;

        let lock_path = root.join(LOCK_FILE);
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|e| StoreError::io(&lock_path, e))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(OpenError::Locked),
            Err(TryLockError::Error(e)) => return Err(StoreError::io(&lock_path, e).into()),
        }

        let installation = read_installation(&root)?;
        Ok(Self {
            root,
            lock: Arc::new(Lock(lock)),
            installation: Mutex::new(installation),
            writing_installation: Mutex::new(()),
        })
    }

    /// The data directory's path.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What `installation.json` holds. While a change to it is being written,
    /// that is still what it held before.
    pub fn installation(&self) -> InstallationRecord {
        self.lock_installation().clone()
    }

    /// Changes `installation.json` with `change`, writes it and gives what
    /// `change` returned. If the write fails, nothing changes, on disk or in
    /// [`DataDir::installation`]. Changes are made one at a time, each once the
    /// one before is written.
    pub fn update_installation<T>(
        &self,
        change: impl FnOnce(&mut InstallationRecord) -> T,
    ) -> Result<T, StoreError> {
        let _writing = (self.writing_installation.lock()).unwrap_or_else(|e| e.into_inner());
        let current = self.installation();
        let mut record = current.clone();
        let changed = change(&mut record);
        record.format_version = FORMAT_VERSION;
        if record != current {
            write_json(&self.root.join(INSTALLATION_FILE), &record, Access::Normal)?;
            *self.lock_installation() = record;
        }
        Ok(changed)
    }

    fn lock_installation(&self) -> std::sync::MutexGuard<'_, InstallationRecord> {
        self.installation.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn maps_dir(&self) -> PathBuf {
        self.root.join(MAPS_DIR)
    }
}

/// What `installation.json` in the data directory at `root` holds, read
/// without taking the lock or writing anything: the default record if
/// there is none yet. Another process may change it right after.
pub fn peek_installation(root: &Path) -> Result<InstallationRecord, OpenError> {
    match read_existing_installation(root)? {
        Some(record) => Ok(record),
        None => Ok(InstallationRecord::default()),
    }
}

/// Whether the data directory at `root` holds the map `map_id`, found out
/// without taking the lock or writing anything. Another process may join or
/// leave it right after.
pub fn peek_map(root: &Path, map_id: MapId) -> Result<bool, StoreError> {
    let map = root.join(MAPS_DIR).join(map_id.to_string());
    let path = map.join(map::MAP_FILE);
    path.try_exists().map_err(|e| StoreError::io(&path, e))
}

fn read_installation(root: &Path) -> Result<InstallationRecord, OpenError> {
    match read_existing_installation(root)? {
        Some(record) => Ok(record),
        None => {
            let record = InstallationRecord::default();
            write_json(&root.join(INSTALLATION_FILE), &record, Access::Normal)?;
            Ok(record)
        }
    }
}

fn read_existing_installation(root: &Path) -> Result<Option<InstallationRecord>, OpenError> {
    #[derive(Deserialize)]
    struct Version {
        format_version: u32,
    }

    let path = root.join(INSTALLATION_FILE);
    let Some(bytes) = fsutil::read_optional(&path).map_err(|e| StoreError::io(&path, e))? else {
        return Ok(None);
    };
    let Version { format_version } =
        serde_json::from_slice(&bytes).map_err(|e| StoreError::corrupt(&path, e))?;
    if format_version > FORMAT_VERSION {
        return Err(OpenError::NewerFormat {
            found: format_version,
            supported: FORMAT_VERSION,
        });
    }
    Ok(Some(
        serde_json::from_slice(&bytes).map_err(|e| StoreError::corrupt(&path, e))?,
    ))
}

pub(crate) fn write_json(
    path: &Path,
    value: &impl Serialize,
    access: Access,
) -> Result<(), StoreError> {
    let mut bytes = serde_json::to_vec_pretty(value).expect("records always serialise");
    bytes.push(b'\n');
    fsutil::write_atomic(path, &bytes, access).map_err(|e| StoreError::io(path, e))
}

pub(crate) fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<T, StoreError> {
    let bytes = fs::read(path).map_err(|e| StoreError::io(path, e))?;
    serde_json::from_slice(&bytes).map_err(|e| StoreError::corrupt(path, e))
}

/// Error returned by [`DataDir::open`].
#[derive(Debug)]
pub enum OpenError {
    /// Another [`DataDir`], in this process or another, holds the `LOCK`.
    Locked,
    /// The data was written by a newer version of Polarized.
    NewerFormat {
        found: u32,
        supported: u32,
    },
    Store(StoreError),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locked => f.write_str("the data directory is in use by another Polarized"),
            Self::NewerFormat { found, supported } => write!(
                f,
                "the data directory has format {found}, newer than the {supported} this version understands"
            ),
            Self::Store(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for OpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Store(e) => Some(e),
            _ => None,
        }
    }
}

impl From<StoreError> for OpenError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

/// Error reading or writing a file in the data directory.
#[derive(Debug)]
pub enum StoreError {
    Io {
        path: PathBuf,
        source: io::Error,
    },
    /// A file exists but can't be understood.
    Corrupt {
        path: PathBuf,
        reason: String,
    },
}

impl StoreError {
    pub(crate) fn io(path: &Path, source: io::Error) -> Self {
        Self::Io {
            path: path.to_owned(),
            source,
        }
    }

    pub(crate) fn corrupt(path: &Path, reason: impl fmt::Display) -> Self {
        Self::Corrupt {
            path: path.to_owned(),
            reason: reason.to_string(),
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Corrupt { path, reason } => write!(f, "{}: unreadable: {reason}", path.display()),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Corrupt { .. } => None,
        }
    }
}
