//! What every part of the always-on member needs to know: where its
//! installation's data is, where EVE SSO and ESI are, and how often its
//! gated maps re-check their characters and their peers', whether it
//! checks for new versions, and whether it reads zKillboard's feed.

use std::path::{Path, PathBuf};

use polarized_releases::ReleasesConfig;
use polarized_runtime::RecheckTiming;
use polarized_zkillboard::ZkillboardConfig;

use crate::gate::Eve;

/// The installation's data directory, where EVE SSO and ESI are for its
/// gate characters, how often its gated maps re-check, and where `run`
/// looks for new versions and reads kills.
#[derive(Debug, Clone)]
pub struct Config {
    pub data_dir: PathBuf,
    pub eve: Eve,
    /// [`RecheckTiming::Standard`] unless a test sets it otherwise.
    pub recheck: RecheckTiming,
    /// Where `run` looks for new versions (#474): nowhere unless set, so
    /// only the real command line asks GitHub.
    pub releases: Option<ReleasesConfig>,
    /// Where `run` reads zKillboard's feed (#505): nowhere unless set, so
    /// only the real command line contacts zKillboard. Without it, `run`
    /// still passes on the kills other members send.
    pub zkillboard: Option<ZkillboardConfig>,
}

impl Config {
    pub fn new(data_dir: impl Into<PathBuf>, eve: Eve) -> Self {
        Self {
            data_dir: data_dir.into(),
            eve,
            recheck: RecheckTiming::Standard,
            releases: None,
            zkillboard: None,
        }
    }

    /// The installation's data directory.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}
