//! One map's files: `maps/<map_id>/`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use polarized_core::{ActorId, Epoch, MapId};
use serde::{Deserialize, Serialize};

use crate::fsutil::{self, Access};
use crate::{DataDir, Lock, MAX_CHANGE_FILES, StoreError, read_json, write_json};

const MAP_FILE: &str = "map.json";
const EPOCHS_DIR: &str = "epochs";
const SNAPSHOT_FILE: &str = "snapshot.am";
const CHANGES_DIR: &str = "changes";
const CHANGE_EXT: &str = "am";

/// `map.json`: what this member keeps about one map outside its document.
///
/// The map's name is shared, so it lives in the document, not here. Fields
/// added later (known peers in M2) are optional, so older files still load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapRecord {
    pub map_id: MapId,
    /// The epoch this member's document is in.
    pub epoch: Epoch,
    /// The Arti nickname of this member's onion service for the map. Random,
    /// so it can't link one installation's maps (ADR 0003).
    pub onion_nickname: String,
    /// This member's Automerge actor ID in the map (ADR 0004).
    pub actor_id: ActorId,
    pub secret: MapSecret,
    /// Which characters are switched on for this map, by EVE character ID.
    /// A character not listed has [`switch_default`](Self::switch_default).
    #[serde(default)]
    pub switches: BTreeMap<u64, bool>,
    /// Whether a character not in [`switches`](Self::switches) is switched
    /// on. New maps write `false` and list who is on; files written before
    /// this field existed default to `true`, as maps created then did.
    #[serde(default = "switched_on")]
    pub switch_default: bool,
}

impl MapRecord {
    /// Whether `character_id` is switched on for this map.
    pub fn is_switched_on(&self, character_id: u64) -> bool {
        self.switches
            .get(&character_id)
            .copied()
            .unwrap_or(self.switch_default)
    }
}

fn switched_on() -> bool {
    true
}

/// The map secret: whoever holds it can join the map (ADR 0006).
///
/// Its `Debug` output never shows the bytes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MapSecret(pub [u8; 32]);

impl fmt::Debug for MapSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("MapSecret(..)")
    }
}

/// A map document as stored: the last snapshot plus the changes written
/// since, oldest first. Apply the changes on top of the snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDocument {
    pub snapshot: Vec<u8>,
    pub changes: Vec<Vec<u8>>,
}

/// One map's files, owned by whoever runs the map (the map's actor).
///
/// Holds the data directory's lock while alive.
#[derive(Debug)]
pub struct MapFiles {
    dir: PathBuf,
    epoch_dir: PathBuf,
    changes_dir: PathBuf,
    record: MapRecord,
    /// Sequence number of the next change file.
    next_change: u64,
    change_files: usize,
    _lock: Arc<Lock>,
}

impl DataDir {
    /// Writes a new map's directory: its `map.json` and its first snapshot.
    ///
    /// The directory is built under a temp name and renamed into place, so a
    /// crash leaves either the whole map or nothing.
    pub fn create_map(&self, record: &MapRecord, snapshot: &[u8]) -> Result<MapFiles, StoreError> {
        let dir = self.maps_dir().join(record.map_id.to_string());
        if dir.exists() {
            return Err(StoreError::io(
                &dir,
                std::io::Error::from(std::io::ErrorKind::AlreadyExists),
            ));
        }
        let staging = fsutil::tmp_path(&dir);
        remove_dir_if_exists(&staging)?;

        let epoch_dir = staging.join(EPOCHS_DIR).join(epoch_dir_name(record.epoch));
        let changes_dir = epoch_dir.join(CHANGES_DIR);
        fs::create_dir_all(&changes_dir).map_err(|e| StoreError::io(&changes_dir, e))?;
        write_json(&staging.join(MAP_FILE), record, Access::Private)?;
        let snapshot_path = epoch_dir.join(SNAPSHOT_FILE);
        fsutil::write_atomic(&snapshot_path, snapshot, Access::Normal)
            .map_err(|e| StoreError::io(&snapshot_path, e))?;
        for d in [&epoch_dir, &staging.join(EPOCHS_DIR)] {
            fsutil::sync_dir(d).map_err(|e| StoreError::io(d, e))?;
        }

        fs::rename(&staging, &dir).map_err(|e| StoreError::io(&dir, e))?;
        let maps_dir = self.maps_dir();
        fsutil::sync_dir(&maps_dir).map_err(|e| StoreError::io(&maps_dir, e))?;
        MapFiles::open(dir, record.clone(), self.lock.clone())
    }

    /// Every map in the data directory.
    ///
    /// Removes what a crash left half-made: map directories that were never
    /// renamed into place, and change files that were never renamed into
    /// place.
    pub fn maps(&self) -> Result<Vec<MapFiles>, StoreError> {
        let maps_dir = self.maps_dir();
        let entries = fs::read_dir(&maps_dir).map_err(|e| StoreError::io(&maps_dir, e))?;
        let mut maps = Vec::new();
        for entry in entries {
            let path = entry.map_err(|e| StoreError::io(&maps_dir, e))?.path();
            if !path.is_dir() {
                continue;
            }
            if fsutil::is_tmp(&path) {
                remove_dir_if_exists(&path)?;
                continue;
            }
            let record: MapRecord = read_json(&path.join(MAP_FILE))?;
            maps.push(MapFiles::open(path, record, self.lock.clone())?);
        }
        Ok(maps)
    }
}

impl MapFiles {
    fn open(dir: PathBuf, record: MapRecord, lock: Arc<Lock>) -> Result<Self, StoreError> {
        let epoch_dir = dir.join(EPOCHS_DIR).join(epoch_dir_name(record.epoch));
        let changes_dir = epoch_dir.join(CHANGES_DIR);
        let mut this = Self {
            dir,
            epoch_dir,
            changes_dir,
            record,
            next_change: 0,
            change_files: 0,
            _lock: lock,
        };
        let changes = this.list_changes()?;
        this.change_files = changes.len();
        this.next_change = changes.last().map_or(0, |(seq, _)| seq + 1);
        Ok(this)
    }

    /// What `map.json` holds.
    pub fn record(&self) -> &MapRecord {
        &self.record
    }

    /// Changes `map.json` with `change` and writes it atomically. If the
    /// write fails, the record is unchanged.
    pub fn update_record(&mut self, change: impl FnOnce(&mut MapRecord)) -> Result<(), StoreError> {
        let mut record = self.record.clone();
        change(&mut record);
        if record == self.record {
            return Ok(());
        }
        write_json(&self.dir.join(MAP_FILE), &record, Access::Private)?;
        self.record = record;
        Ok(())
    }

    /// The map's directory, `maps/<map_id>/`.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The current epoch's change directory.
    pub fn changes_dir(&self) -> &Path {
        &self.changes_dir
    }

    /// How many change files are waiting to be compacted.
    pub fn change_files(&self) -> usize {
        self.change_files
    }

    /// Whether there are more than [`MAX_CHANGE_FILES`] change files, so the
    /// owner should call [`MapFiles::compact`].
    pub fn needs_compaction(&self) -> bool {
        self.change_files > MAX_CHANGE_FILES
    }

    /// Reads the snapshot and every change file, oldest first.
    pub fn load(&self) -> Result<StoredDocument, StoreError> {
        let snapshot_path = self.epoch_dir.join(SNAPSHOT_FILE);
        let snapshot = fs::read(&snapshot_path).map_err(|e| StoreError::io(&snapshot_path, e))?;
        let changes = self
            .list_changes()?
            .into_iter()
            .map(|(_, path)| fs::read(&path).map_err(|e| StoreError::io(&path, e)))
            .collect::<Result<_, _>>()?;
        Ok(StoredDocument { snapshot, changes })
    }

    /// Writes one change to its own file. It is durable when this returns.
    pub fn append_change(&mut self, bytes: &[u8]) -> Result<(), StoreError> {
        let path = self
            .changes_dir
            .join(format!("{:020}.{CHANGE_EXT}", self.next_change));
        fsutil::write_atomic(&path, bytes, Access::Normal).map_err(|e| StoreError::io(&path, e))?;
        self.next_change += 1;
        self.change_files += 1;
        Ok(())
    }

    /// Replaces the snapshot with `snapshot`, which must include every change
    /// appended so far, then removes the change files.
    ///
    /// A crash in between leaves the new snapshot plus change files it already
    /// includes; applying those again on load is harmless.
    pub fn compact(&mut self, snapshot: &[u8]) -> Result<(), StoreError> {
        let snapshot_path = self.epoch_dir.join(SNAPSHOT_FILE);
        fsutil::write_atomic(&snapshot_path, snapshot, Access::Normal)
            .map_err(|e| StoreError::io(&snapshot_path, e))?;
        for (_, path) in self.list_changes()? {
            fs::remove_file(&path).map_err(|e| StoreError::io(&path, e))?;
        }
        fsutil::sync_dir(&self.changes_dir).map_err(|e| StoreError::io(&self.changes_dir, e))?;
        self.change_files = 0;
        Ok(())
    }

    /// The change files, oldest first. Removes leftover temp files.
    fn list_changes(&self) -> Result<Vec<(u64, PathBuf)>, StoreError> {
        let dir = &self.changes_dir;
        let entries = fs::read_dir(dir).map_err(|e| StoreError::io(dir, e))?;
        let mut changes = Vec::new();
        for entry in entries {
            let path = entry.map_err(|e| StoreError::io(dir, e))?.path();
            if fsutil::is_tmp(&path) {
                fsutil::remove_if_exists(&path).map_err(|e| StoreError::io(&path, e))?;
                continue;
            }
            let seq = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(CHANGE_EXT)?.strip_suffix('.'))
                .and_then(|n| n.parse::<u64>().ok())
                .ok_or_else(|| StoreError::corrupt(&path, "not a change file"))?;
            changes.push((seq, path));
        }
        changes.sort();
        Ok(changes)
    }
}

fn epoch_dir_name(epoch: Epoch) -> String {
    let id: String = epoch.id.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{id}", epoch.seq)
}

fn remove_dir_if_exists(path: &Path) -> Result<(), StoreError> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(StoreError::io(path, e)),
        _ => Ok(()),
    }
}
