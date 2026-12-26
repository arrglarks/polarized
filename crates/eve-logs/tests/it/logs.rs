//! What the log reader is given and tells, for the tests of it and of the
//! replay.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_core::SystemId;
use polarized_eve_logs::{
    Arrival, Disk, LineKind, LogFiles, LogFolders, LogNews, LogReader, Place,
};

/// 2026-08-27 19:25:20 UTC, and `secs` later.
pub fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_787_858_720 + secs)
}

/// The news of an arrival in `system`.
pub fn arrived(secs: u64, system: SystemId, kind: LineKind) -> LogNews {
    LogNews::Arrived(Arrival {
        place: Place::System(system),
        at: at(secs),
        kind,
    })
}

/// A reader of the logs in `folder`, on the real file system.
pub fn reader_of(folder: impl Into<PathBuf>) -> LogReader {
    reader_in(vec![folder.into()], Arc::new(Disk))
}

/// A reader of the logs in `folders`, which gets at them through `files`.
pub fn reader_in(folders: Vec<PathBuf>, files: Arc<dyn LogFiles>) -> LogReader {
    let mut reader = LogReader::new(files);
    reader.look_in(LogFolders::Given(folders));
    reader
}
