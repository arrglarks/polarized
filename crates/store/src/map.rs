//! One map's files: `maps/<map_id>/`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use polarized_core::{AccessPolicy, ActorId, Epoch, MapId};
use serde::{Deserialize, Serialize};

use crate::fsutil::{self, Access};
use crate::{DataDir, Lock, MAX_CHANGE_FILES, StoreError, read_json, write_json};

pub(crate) const MAP_FILE: &str = "map.json";
const EPOCHS_DIR: &str = "epochs";
const SNAPSHOT_FILE: &str = "snapshot.am";
const CHANGES_DIR: &str = "changes";
const CHANGE_EXT: &str = "am";
const SYNC_DIR: &str = "sync";
const SYNC_EXT: &str = "bin";

/// `map.json`: what this member keeps about one map outside its document.
///
/// The map's name is shared, so it lives in the document, not here. Fields
/// added later (such as known peers in M2) are optional, so older files
/// still load.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapRecord {
    pub map_id: MapId,
    /// The epoch this member's document is in. `None` for a map joined from
    /// an invite whose document hasn't arrived yet: the first peer's epoch is
    /// adopted with [`MapFiles::adopt_epoch`].
    #[serde(default)]
    pub epoch: Option<Epoch>,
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
    /// The onion addresses this member tries to reach for the map: those of
    /// its invites, plus every peer that completed a handshake (ADR 0007).
    /// The most recently connected come first, so invites can list them
    /// first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_peers: Vec<String>,
    /// Onion addresses of members this one has only heard of from others
    /// (ADR 0022): it may dial them, but they aren't known peers. The
    /// runtime limits how many are kept, and for how long.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub heard_of: BTreeMap<String, SeenOnline>,
    /// When each of [`known_peers`](Self::known_peers) was online, for those
    /// it is known of.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub known_seen: BTreeMap<String, SeenOnline>,
    /// A gated map's access policy (ADR 0014), set on create or join and
    /// copied into every invite this member makes. It is never written to
    /// the shared document. `None` for an ungated map, as for every record
    /// written before gating existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<AccessPolicy>,
    /// In a gated map, the known peers dropped or refused `NotAllowed`, on
    /// either side (ADR 0014). Kept here so the redial wait and
    /// the 7-day forget clock survive restarts.
    #[serde(default, skip_serializing_if = "GateDrops::is_empty")]
    pub gate_drops: GateDrops,
    /// A gated map's owner key, this member's signing key and the signed
    /// snapshots it holds (ADR 0018). `None` for an ungated map and for a
    /// gated map created before ACLs existed, which has no owner key.
    /// Never written to the shared document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roles: Option<RolesRecord>,
    /// Each character's presence shown in this map (#401), by EVE
    /// character ID. A character not listed shows everything. Kept when
    /// the character is switched off, so switching it on again hides what
    /// it hid before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub presence_shown: BTreeMap<u64, PresenceShown>,
}

/// When a member of the map was online, as far as this one has heard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenOnline {
    /// When it was last heard of, in Unix milliseconds.
    pub last_heard_at: u64,
    /// The UTC hours of the day at which it was: bit 0 for 00:00 to 01:00,
    /// up to bit 23.
    #[serde(default)]
    pub hours: u32,
}

/// Which parts of a character's presence the map's other members see. A
/// setting of this installation: it never reaches the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceShown {
    /// The system it is in.
    pub location: bool,
    pub ship: ShipShown,
}

impl Default for PresenceShown {
    /// Everything, as before presence shown existed.
    fn default() -> Self {
        Self {
            location: true,
            ship: ShipShown::WithName,
        }
    }
}

/// How much of a character's ship the map's other members see. Its name
/// only ever goes with its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShipShown {
    WithName,
    WithoutName,
    Hidden,
}

/// What a member keeps for a gated map with an owner key (ADR 0018). The
/// keys and each snapshot are written as lowercase hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolesRecord {
    /// The founding owner's public signing key: part of the map's identity,
    /// from its invite.
    #[serde(with = "hex_array")]
    pub founding_owner: [u8; 32],
    /// This member's own signing key for the map.
    pub signing_key: SigningSecret,
    /// The signed snapshots this member keeps, each in the byte form
    /// `polarized_core::Snapshot::to_bytes` gives. Stored as they come;
    /// the runtime reads and checks them.
    #[serde(default, with = "hex_list", skip_serializing_if = "Vec::is_empty")]
    pub snapshots: Vec<Vec<u8>>,
}

/// A member's secret signing key for a map. Its `Debug` output never shows
/// the bytes.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SigningSecret(#[serde(with = "hex_array")] pub [u8; 32]);

impl fmt::Debug for SigningSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SigningSecret(..)")
    }
}

use polarized_core::hex::to_hex;

fn from_hex<E: serde::de::Error>(s: &str) -> Result<Vec<u8>, E> {
    polarized_core::hex::from_hex(s).ok_or_else(|| E::custom("not hex"))
}

mod hex_array {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::to_hex(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        let bytes = super::from_hex(&String::deserialize(d)?)?;
        bytes
            .try_into()
            .map_err(|_| serde::de::Error::custom("expected 32 bytes"))
    }
}

mod hex_list {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(list: &[Vec<u8>], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(list.iter().map(|b| super::to_hex(b)))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec<u8>>, D::Error> {
        Vec::<String>::deserialize(d)?
            .iter()
            .map(|s| super::from_hex(s))
            .collect()
    }
}

/// A gated map's known peers that are dropped or refused `NotAllowed`, by
/// onion address. Times are Unix milliseconds of the member's wall clock.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateDrops {
    /// Peers this member dropped or refused because none of their
    /// characters is allowed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dropped: BTreeMap<String, DroppedPeerRecord>,
    /// Peers that dropped or refused this member's characters as not
    /// allowed: when this member dials each again.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dropped_by: BTreeMap<String, u64>,
}

impl GateDrops {
    pub fn is_empty(&self) -> bool {
        self.dropped.is_empty() && self.dropped_by.is_empty()
    }
}

/// One peer this member dropped or refused `NotAllowed`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DroppedPeerRecord {
    /// The peer's gate characters when it was last refused.
    #[serde(default)]
    pub characters: Vec<u64>,
    /// When this member dials it again.
    pub retry_at: u64,
    /// When it was last refused `NotAllowed`.
    pub not_allowed_at: u64,
    /// How long it has been `NotAllowed` without a break, in milliseconds:
    /// the time between two `NotAllowed` refusals counts only if nothing
    /// else (unreachable, `Unverifiable`) came between them.
    #[serde(default)]
    pub not_allowed_for: u64,
    /// Whether the last outcome with the peer was `NotAllowed`, so the
    /// time until the next one counts.
    #[serde(default)]
    pub counting: bool,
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
    /// `None` until the map has a document (see [`MapRecord::epoch`]).
    epoch_dir: Option<PathBuf>,
    record: MapRecord,
    /// Sequence number of the next change file.
    next_change: u64,
    change_files: usize,
    _lock: Arc<Lock>,
}

impl DataDir {
    /// Writes a new map's directory: its `map.json` and its first snapshot.
    ///
    /// `record` must name the epoch `snapshot` is in.
    ///
    /// The directory is built under a temp name and renamed into place, so a
    /// crash leaves either the whole map or nothing.
    pub fn create_map(&self, record: &MapRecord, snapshot: &[u8]) -> Result<MapFiles, StoreError> {
        let epoch = record
            .epoch
            .expect("a created map's record names its snapshot's epoch");
        self.write_new_map(record, Some((epoch, snapshot)))
    }

    /// Writes the directory of a map joined from an invite: only its
    /// `map.json`, with no epoch. The document comes later, with
    /// [`MapFiles::adopt_epoch`].
    pub fn join_map(&self, record: &MapRecord) -> Result<MapFiles, StoreError> {
        let mut record = record.clone();
        record.epoch = None;
        self.write_new_map(&record, None)
    }

    fn write_new_map(
        &self,
        record: &MapRecord,
        document: Option<(Epoch, &[u8])>,
    ) -> Result<MapFiles, StoreError> {
        let dir = self.maps_dir().join(record.map_id.to_string());
        if dir.exists() {
            return Err(StoreError::io(
                &dir,
                std::io::Error::from(std::io::ErrorKind::AlreadyExists),
            ));
        }
        let staging = fsutil::tmp_path(&dir);
        remove_dir_if_exists(&staging)?;

        fs::create_dir_all(&staging).map_err(|e| StoreError::io(&staging, e))?;
        if let Some((epoch, snapshot)) = document {
            write_epoch(&staging, epoch, snapshot)?;
        }
        write_json(&staging.join(MAP_FILE), record, Access::Private)?;

        fs::rename(&staging, &dir).map_err(|e| StoreError::io(&dir, e))?;
        let maps_dir = self.maps_dir();
        fsutil::sync_dir(&maps_dir).map_err(|e| StoreError::io(&maps_dir, e))?;
        MapFiles::open(dir, record.clone(), self.lock.clone())
    }

    /// Every map in the data directory.
    ///
    /// Removes what a crash left half-made: map directories that were never
    /// renamed into place (or were being removed), and change files that were
    /// never renamed into place.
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

/// Writes an epoch's directory inside the map directory `map_dir`, holding
/// `snapshot` and no changes.
fn write_epoch(map_dir: &Path, epoch: Epoch, snapshot: &[u8]) -> Result<(), StoreError> {
    let epochs_dir = map_dir.join(EPOCHS_DIR);
    let epoch_dir = epochs_dir.join(epoch_dir_name(epoch));
    let changes_dir = epoch_dir.join(CHANGES_DIR);
    fs::create_dir_all(&changes_dir).map_err(|e| StoreError::io(&changes_dir, e))?;
    let snapshot_path = epoch_dir.join(SNAPSHOT_FILE);
    fsutil::write_atomic(&snapshot_path, snapshot, Access::Normal)
        .map_err(|e| StoreError::io(&snapshot_path, e))?;
    for d in [&epoch_dir, &epochs_dir, map_dir] {
        fsutil::sync_dir(d).map_err(|e| StoreError::io(d, e))?;
    }
    Ok(())
}

impl MapFiles {
    fn open(dir: PathBuf, record: MapRecord, lock: Arc<Lock>) -> Result<Self, StoreError> {
        let epoch_dir = record
            .epoch
            .map(|epoch| dir.join(EPOCHS_DIR).join(epoch_dir_name(epoch)));
        let mut this = Self {
            dir,
            epoch_dir,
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

    /// The current epoch's change directory, once the map has a document.
    pub fn changes_dir(&self) -> Option<PathBuf> {
        self.epoch_dir.as_ref().map(|d| d.join(CHANGES_DIR))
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

    /// Gives a joined map its first document: the epoch adopted from its
    /// first peer, and `snapshot`, a document in that epoch. The epoch's
    /// directory is complete before `map.json` names it, so a crash leaves
    /// either no epoch or a whole one.
    ///
    /// Fails if the map already has an epoch.
    pub fn adopt_epoch(&mut self, epoch: Epoch, snapshot: &[u8]) -> Result<(), StoreError> {
        if self.record.epoch.is_some() {
            return Err(StoreError::corrupt(
                &self.dir.join(MAP_FILE),
                "the map already has an epoch",
            ));
        }
        let epoch_dir = self.dir.join(EPOCHS_DIR).join(epoch_dir_name(epoch));
        // Left over from a crash between this and the record update below.
        remove_dir_if_exists(&epoch_dir)?;
        write_epoch(&self.dir, epoch, snapshot)?;
        self.update_record(|r| r.epoch = Some(epoch))?;
        self.epoch_dir = Some(epoch_dir);
        self.next_change = 0;
        self.change_files = 0;
        Ok(())
    }

    /// The sync state last saved for `peer` (an onion address) in the
    /// current epoch, if any.
    pub fn read_sync_state(&self, peer: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let path = self.sync_path(peer)?;
        fsutil::read_optional(&path).map_err(|e| StoreError::io(&path, e))
    }

    /// Saves the sync state for `peer` (an onion address) in the current
    /// epoch, replacing what was there.
    pub fn write_sync_state(&mut self, peer: &str, bytes: &[u8]) -> Result<(), StoreError> {
        let path = self.sync_path(peer)?;
        let dir = path.parent().expect("a sync file is in a directory");
        fs::create_dir_all(dir).map_err(|e| StoreError::io(dir, e))?;
        fsutil::write_atomic(&path, bytes, Access::Normal).map_err(|e| StoreError::io(&path, e))
    }

    /// `epochs/<seq>-<id>/sync/<peer>.bin`. `peer` came from the network, so
    /// only an onion address's characters get into the path.
    fn sync_path(&self, peer: &str) -> Result<PathBuf, StoreError> {
        let sync_dir = self.epoch_dir()?.join(SYNC_DIR);
        let host = peer.strip_suffix(".onion").unwrap_or_default();
        let is_onion_host = !host.is_empty()
            && host
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
        if !is_onion_host {
            return Err(StoreError::corrupt(&sync_dir, "not an onion address"));
        }
        Ok(sync_dir.join(format!("{peer}.{SYNC_EXT}")))
    }

    fn epoch_dir(&self) -> Result<&Path, StoreError> {
        self.epoch_dir.as_deref().ok_or_else(|| {
            StoreError::corrupt(&self.dir.join(MAP_FILE), "the map has no document yet")
        })
    }

    /// Deletes the map's whole directory (leaving the map). It is renamed to
    /// a temp name first, so a crash part way leaves something
    /// [`DataDir::maps`] removes, never half a map.
    pub fn remove(self) -> Result<(), StoreError> {
        let staging = fsutil::tmp_path(&self.dir);
        remove_dir_if_exists(&staging)?;
        fs::rename(&self.dir, &staging).map_err(|e| StoreError::io(&self.dir, e))?;
        if let Some(parent) = self.dir.parent() {
            fsutil::sync_dir(parent).map_err(|e| StoreError::io(parent, e))?;
        }
        remove_dir_if_exists(&staging)
    }

    /// Reads the snapshot and every change file, oldest first. `None` if the
    /// map has no document yet (a joined map before its first sync).
    pub fn load(&self) -> Result<Option<StoredDocument>, StoreError> {
        let Some(epoch_dir) = &self.epoch_dir else {
            return Ok(None);
        };
        let snapshot_path = epoch_dir.join(SNAPSHOT_FILE);
        let snapshot = fs::read(&snapshot_path).map_err(|e| StoreError::io(&snapshot_path, e))?;
        let changes = self
            .list_changes()?
            .into_iter()
            .map(|(_, path)| fs::read(&path).map_err(|e| StoreError::io(&path, e)))
            .collect::<Result<_, _>>()?;
        Ok(Some(StoredDocument { snapshot, changes }))
    }

    /// Writes one change to its own file. It is durable when this returns.
    /// Fails if the map has no document yet.
    pub fn append_change(&mut self, bytes: &[u8]) -> Result<(), StoreError> {
        let path = self
            .epoch_dir()?
            .join(CHANGES_DIR)
            .join(format!("{:020}.{CHANGE_EXT}", self.next_change));
        fsutil::write_atomic(&path, bytes, Access::Normal).map_err(|e| StoreError::io(&path, e))?;
        self.next_change += 1;
        self.change_files += 1;
        Ok(())
    }

    /// Replaces the snapshot with `snapshot`, which must include every change
    /// appended so far, then removes the change files. Fails if the map has
    /// no document yet.
    ///
    /// A crash in between leaves the new snapshot plus change files it already
    /// includes; applying those again on load is harmless.
    pub fn compact(&mut self, snapshot: &[u8]) -> Result<(), StoreError> {
        let epoch_dir = self.epoch_dir()?;
        let changes_dir = epoch_dir.join(CHANGES_DIR);
        let snapshot_path = epoch_dir.join(SNAPSHOT_FILE);
        fsutil::write_atomic(&snapshot_path, snapshot, Access::Normal)
            .map_err(|e| StoreError::io(&snapshot_path, e))?;
        for (_, path) in self.list_changes()? {
            fs::remove_file(&path).map_err(|e| StoreError::io(&path, e))?;
        }
        fsutil::sync_dir(&changes_dir).map_err(|e| StoreError::io(&changes_dir, e))?;
        self.change_files = 0;
        Ok(())
    }

    /// The change files, oldest first. Removes leftover temp files.
    fn list_changes(&self) -> Result<Vec<(u64, PathBuf)>, StoreError> {
        let Some(epoch_dir) = &self.epoch_dir else {
            return Ok(Vec::new());
        };
        let dir = &epoch_dir.join(CHANGES_DIR);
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
