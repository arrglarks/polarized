//! What the log reader asks of the file system.

use std::fmt;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The files the log reader reads. [`Disk`] has the real ones; a test can
/// stand in one that fails or never answers. Any call can take forever.
pub trait LogFiles: fmt::Debug + Send + Sync {
    /// The paths of what is in `folder`. Opens none of it.
    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>>;

    /// What the file itself says about it, without opening it for reading.
    fn status(&self, path: &Path) -> io::Result<FileStatus>;

    /// Where `path` leads once every link in it is followed. Fails if nothing
    /// is there.
    fn resolve(&self, path: &Path) -> io::Result<PathBuf>;

    /// The bytes from `offset` on, at most `limit` of them.
    fn read(&self, path: &Path, offset: u64, limit: u64) -> io::Result<Vec<u8>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStatus {
    /// The size in bytes.
    pub size: u64,
    /// Whether its content isn't on this computer, as OneDrive does with
    /// files not used for a while. Opening it would download it.
    pub is_online_only: bool,
}

/// The computer's own file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct Disk;

impl LogFiles for Disk {
    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        fs::read_dir(folder)?.map(|file| Ok(file?.path())).collect()
    }

    fn status(&self, path: &Path) -> io::Result<FileStatus> {
        // Not from the folder's listing: on Windows that is out of date
        // while the client has the file open (R2).
        let metadata = fs::metadata(path)?;
        Ok(FileStatus {
            size: metadata.len(),
            is_online_only: is_online_only(&metadata),
        })
    }

    fn resolve(&self, path: &Path) -> io::Result<PathBuf> {
        fs::canonicalize(path)
    }

    fn read(&self, path: &Path, offset: u64, limit: u64) -> io::Result<Vec<u8>> {
        // On Windows too, this doesn't keep others from writing to it.
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = Vec::new();
        file.take(limit).read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

#[cfg(windows)]
fn is_online_only(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;

    const OFFLINE: u32 = 0x0000_1000;
    const RECALL_ON_OPEN: u32 = 0x0004_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    metadata.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

/// iCloud and OneDrive on a Mac mark such files alike.
#[cfg(target_os = "macos")]
fn is_online_only(metadata: &Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;

    const SF_DATALESS: u32 = 0x4000_0000;
    metadata.st_flags() & SF_DATALESS != 0
}

/// No service is known to do it on Linux.
#[cfg(not(any(windows, target_os = "macos")))]
fn is_online_only(_: &Metadata) -> bool {
    false
}
