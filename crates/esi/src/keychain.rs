//! Where refresh tokens live: the OS keychain, and nowhere else (spec #35,
//! security invariant 3).

use std::fmt;

use crate::token::RefreshToken;

/// A store of one refresh token per character. Calls may block (the OS
/// keychain talks to a daemon), so async callers run them on a blocking
/// thread.
pub trait Keychain: Send + Sync + 'static {
    /// The character's refresh token, or `None` if there is none.
    fn load(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError>;
    /// Stores the character's refresh token, replacing any earlier one.
    fn save(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError>;
    /// Removes the character's refresh token. Removing none is fine.
    fn delete(&self, character_id: u64) -> Result<(), KeychainError>;
}

/// The keychain couldn't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeychainError(pub String);

impl fmt::Display for KeychainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the OS keychain failed: {}", self.0)
    }
}

impl std::error::Error for KeychainError {}

/// The OS keychain: Keychain Services on macOS, Credential Manager on
/// Windows, the Secret Service (GNOME Keyring, KWallet) elsewhere.
///
/// Entries are under the service `io.github.arrglarks.polarized`, one per
/// character, with the user name `character-<id>`.
#[derive(Debug, Clone)]
pub struct OsKeychain {
    service: String,
}

impl Default for OsKeychain {
    fn default() -> Self {
        Self {
            service: "io.github.arrglarks.polarized".into(),
        }
    }
}

impl OsKeychain {
    fn entry(&self, character_id: u64) -> Result<keyring::Entry, KeychainError> {
        keyring::Entry::new(&self.service, &format!("character-{character_id}")).map_err(error)
    }
}

impl Keychain for OsKeychain {
    fn load(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        match self.entry(character_id)?.get_password() {
            Ok(secret) => Ok(Some(RefreshToken::new(secret))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(error(e)),
        }
    }

    fn save(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        self.entry(character_id)?
            .set_password(token.secret())
            .map_err(error)
    }

    fn delete(&self, character_id: u64) -> Result<(), KeychainError> {
        match self.entry(character_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(error(e)),
        }
    }
}

fn error(e: keyring::Error) -> KeychainError {
    KeychainError(e.to_string())
}
