//! Crash-safe file writes: temp file, fsync, rename, fsync the directory.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The suffix of a file that is still being written. Such files are never
/// read, and are removed when found on load.
pub(crate) const TMP_SUFFIX: &str = ".tmp";

/// Whether a file may be read by other users.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    Normal,
    /// `0600` on Unix. Elsewhere the OS account's defaults apply.
    Private,
}

/// Writes `bytes` to `path` so that `path` holds either its old contents or
/// all of `bytes`, never a mix, even if the process or machine dies.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], access: Access) -> io::Result<()> {
    let tmp = tmp_path(path);
    // A leftover temp file may have other permissions; start from nothing so
    // the mode below applies.
    remove_if_exists(&tmp)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if access == Access::Private {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = access;
    let mut file = options.open(&tmp)?;
    file.write_all(bytes)?;
    sync(&file)?;
    drop(file);
    fs::rename(&tmp, path)?;
    sync_dir(path.parent().unwrap_or(Path::new(".")))
}

/// Fsyncs `file`, except in tests with the `no-fsync` feature: many
/// installations at once keep the disk so busy that a shutdown takes longer
/// than it may (#707).
fn sync(file: &fs::File) -> io::Result<()> {
    if cfg!(feature = "no-fsync") {
        return Ok(());
    }
    file.sync_all()
}

/// Makes a rename, creation or removal inside `dir` durable.
#[cfg(unix)]
pub(crate) fn sync_dir(dir: &Path) -> io::Result<()> {
    sync(&fs::File::open(dir)?)
}

/// Windows has no way to fsync a directory through `std`; NTFS journals the
/// metadata change itself.
#[cfg(not(unix))]
pub(crate) fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

pub(crate) fn tmp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(TMP_SUFFIX);
    path.with_file_name(name)
}

pub(crate) fn is_tmp(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(TMP_SUFFIX))
}

pub(crate) fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Reads `path`, or `None` if it doesn't exist.
pub(crate) fn read_optional(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}
