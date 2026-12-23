//! The always-on member's token store (ADR 0001): gate logins' refresh
//! tokens in a file only its user can read. Tracking logins are never kept
//! here; they stay in the OS keychain, on members with a UI.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::keychain::{Keychain, KeychainError};
use crate::token::RefreshToken;

/// Gate logins' refresh tokens in one file, such as
/// `<data dir>/gate-logins.json`, written with mode 0600.
///
/// - A file another user owns, or that any other user can read or write
///   to (any group or other read or write bit set), is refused, read or
///   write, with [`KeychainError::File`] saying what is wrong and how to
///   fix it.
/// - Saving a tracking login is refused; loading one finds none, and
///   deleting one is a no-op, so logging a character out works.
/// - Each write replaces the file whole (a temporary file renamed over
///   it), under a lock on `<file>.lock`, so another process (a `login`
///   while `run` refreshes tokens) can't lose an update or read half of
///   one.
#[derive(Debug, Clone)]
pub struct FileKeychain {
    path: PathBuf,
}

/// The file's contents.
#[derive(Default, Serialize, Deserialize)]
struct Stored {
    /// Refresh tokens by character ID.
    gate_logins: BTreeMap<u64, String>,
}

impl FileKeychain {
    /// The store in `path`, which needn't exist yet; its directory must.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The file the tokens are kept in.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read(&self) -> Result<Stored, KeychainError> {
        let file = match File::open(&self.path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Stored::default()),
            Err(e) => return Err(self.failed("can't be read", &e)),
        };
        let metadata = file
            .metadata()
            .map_err(|e| self.failed("can't be read", &e))?;
        self.check_private(&metadata)?;
        serde_json::from_reader(io::BufReader::new(file)).map_err(|e| {
            KeychainError::File(format!(
                "{} isn't a gate login file this version can read: {e}",
                self.path.display()
            ))
        })
    }

    /// Reads the file, applies `change` and writes it back, under the lock.
    fn update(&self, change: impl FnOnce(&mut Stored)) -> Result<(), KeychainError> {
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(self.sibling("lock"))
            .map_err(|e| self.failed("can't be locked", &e))?;
        lock.lock()
            .map_err(|e| self.failed("can't be locked", &e))?;
        let mut stored = self.read()?;
        change(&mut stored);
        let temporary = self.sibling("tmp");
        let write = || {
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&temporary)?;
            // In case a crashed write left it with other permissions.
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            file.write_all(&serde_json::to_vec_pretty(&stored).map_err(io::Error::other)?)?;
            file.sync_all()?;
            std::fs::rename(&temporary, &self.path)
        };
        write().map_err(|e| self.failed("can't be written", &e))
    }

    /// Refuses a file another user owns, or that other users can read or
    /// write to.
    fn check_private(&self, metadata: &std::fs::Metadata) -> Result<(), KeychainError> {
        let path = self.path.display();
        // SAFETY: geteuid has no preconditions and can't fail.
        if metadata.uid() != unsafe { libc::geteuid() } {
            return Err(KeychainError::File(format!(
                "{path} holds gate logins, and another user owns it; make it this user's \
                 (chown) and readable by its owner only (chmod 600 {path}), and try again"
            )));
        }
        let mode = metadata.permissions().mode();
        let what = match (mode & 0o044 != 0, mode & 0o022 != 0) {
            (false, false) => return Ok(()),
            (true, false) => "other users can read it",
            (false, true) => "other users can write to it",
            (true, true) => "other users can read it and write to it",
        };
        Err(KeychainError::File(format!(
            "{path} holds gate logins, and {what}; make it readable and writable by its owner \
             only (chmod 600 {path}) and try again"
        )))
    }

    /// `<file>.<extension>`, next to the file.
    fn sibling(&self, extension: &str) -> PathBuf {
        let mut name = self.path.file_name().unwrap_or_default().to_owned();
        name.push(".");
        name.push(extension);
        self.path.with_file_name(name)
    }

    fn failed(&self, what: &str, e: &io::Error) -> KeychainError {
        KeychainError::File(format!("{} {what}: {e}", self.path.display()))
    }
}

/// What saving a tracking login says.
const NO_TRACKING: &str = "an always-on member keeps gate logins only, never a tracking login";

impl Keychain for FileKeychain {
    fn load(&self, _character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        Ok(None)
    }

    fn save(&self, _character_id: u64, _token: &RefreshToken) -> Result<(), KeychainError> {
        Err(KeychainError::File(NO_TRACKING.to_owned()))
    }

    fn delete(&self, _character_id: u64) -> Result<(), KeychainError> {
        Ok(())
    }

    fn load_gate(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        let stored = self.read()?;
        Ok(stored
            .gate_logins
            .get(&character_id)
            .map(|t| RefreshToken::new(t.clone())))
    }

    fn save_gate(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        let token = token.secret().to_owned();
        self.update(|stored| {
            stored.gate_logins.insert(character_id, token);
        })
    }

    fn delete_gate(&self, character_id: u64) -> Result<(), KeychainError> {
        if !self.path.exists() {
            return Ok(());
        }
        self.update(|stored| {
            stored.gate_logins.remove(&character_id);
        })
    }
}
