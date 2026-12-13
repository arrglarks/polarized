//! `maps/<map_id>/affiliations.json`: the map's affiliation cache, each
//! character's corporation and alliance as ESI last reported them (spec #185
//! §3). Local to this member, never shared.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::fsutil::{self, Access};
use crate::{StoreError, write_json};

const AFFILIATIONS_FILE: &str = "affiliations.json";

/// One character's cached corporation and alliance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffiliationRecord {
    pub corporation_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alliance_id: Option<u32>,
    /// When ESI last answered for the character, in Unix milliseconds.
    pub checked_at: u64,
    /// Until when the answer is fresh, in Unix milliseconds.
    pub fresh_until: u64,
}

#[derive(Deserialize)]
struct AffiliationsFile {
    #[serde(default)]
    characters: BTreeMap<u64, AffiliationRecord>,
}

#[derive(Serialize)]
struct AffiliationsFileRef<'a> {
    characters: &'a BTreeMap<u64, AffiliationRecord>,
}

/// The affiliation cache kept in `map_dir` (a [`MapFiles::dir`]), by
/// character ID. Empty if there is none yet.
///
/// [`MapFiles::dir`]: crate::MapFiles::dir
pub fn read_affiliations(map_dir: &Path) -> Result<BTreeMap<u64, AffiliationRecord>, StoreError> {
    let path = map_dir.join(AFFILIATIONS_FILE);
    let Some(bytes) = fsutil::read_optional(&path).map_err(|e| StoreError::io(&path, e))? else {
        return Ok(BTreeMap::new());
    };
    let file: AffiliationsFile =
        serde_json::from_slice(&bytes).map_err(|e| StoreError::corrupt(&path, e))?;
    Ok(file.characters)
}

/// Replaces the affiliation cache kept in `map_dir`, atomically.
pub fn write_affiliations(
    map_dir: &Path,
    characters: &BTreeMap<u64, AffiliationRecord>,
) -> Result<(), StoreError> {
    let file = AffiliationsFileRef { characters };
    write_json(&map_dir.join(AFFILIATIONS_FILE), &file, Access::Normal)
}
