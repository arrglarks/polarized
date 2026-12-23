//! What every part of the always-on member needs to know: where its
//! installation's data is, where EVE SSO and ESI are, and how often its
//! gated maps re-check their characters and their peers'.

use std::path::{Path, PathBuf};

use polarized_runtime::RecheckTiming;

use crate::gate::Eve;

/// The installation's data directory, where EVE SSO and ESI are for its
/// gate characters, and how often its gated maps re-check.
#[derive(Debug, Clone)]
pub struct Config {
    pub data_dir: PathBuf,
    pub eve: Eve,
    /// [`RecheckTiming::Standard`] unless a test sets it otherwise.
    pub recheck: RecheckTiming,
}

impl Config {
    pub fn new(data_dir: impl Into<PathBuf>, eve: Eve) -> Self {
        Self {
            data_dir: data_dir.into(),
            eve,
            recheck: RecheckTiming::Standard,
        }
    }

    /// The installation's data directory.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}
