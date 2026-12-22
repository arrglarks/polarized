//! What every part of the always-on member needs to know: where its
//! installation's data is, and where EVE SSO and ESI are.

use std::path::{Path, PathBuf};

use crate::gate::Eve;

/// The installation's data directory, and where EVE SSO and ESI are for
/// its gate characters.
#[derive(Debug, Clone)]
pub struct Config {
    pub data_dir: PathBuf,
    pub eve: Eve,
}

impl Config {
    pub fn new(data_dir: impl Into<PathBuf>, eve: Eve) -> Self {
        Self {
            data_dir: data_dir.into(),
            eve,
        }
    }

    /// The installation's data directory.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}
