//! Where refresh tokens live: the OS keychain, and nowhere else (spec #35,
//! security invariant 3).

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use keyring_core::{CredentialStore, Entry};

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
/// Windows, the Secret Service (GNOME Keyring, KWallet, KeePassXC) elsewhere.
///
/// Entries are under the service `io.github.arrglarks.polarized`, one per
/// character, with the user name `character-<id>`.
///
/// The store is opened on first use and kept once it opens. If it can't be
/// opened, for example because no Secret Service provider is running yet,
/// the next call tries again, so a keychain started later is picked up
/// without restarting the app.
#[derive(Clone)]
pub struct OsKeychain {
    service: String,
    open: Arc<OpenStore>,
    store: Arc<Mutex<Option<Arc<CredentialStore>>>>,
}

type OpenStore = dyn Fn() -> keyring_core::Result<Arc<CredentialStore>> + Send + Sync;

impl Default for OsKeychain {
    fn default() -> Self {
        Self::with_store(open_os_store)
    }
}

impl fmt::Debug for OsKeychain {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OsKeychain")
            .field("service", &self.service)
            .finish_non_exhaustive()
    }
}

impl OsKeychain {
    /// A keychain whose store comes from `open`, called until it succeeds.
    fn with_store(
        open: impl Fn() -> keyring_core::Result<Arc<CredentialStore>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            service: "io.github.arrglarks.polarized".into(),
            open: Arc::new(open),
            store: Arc::new(Mutex::new(None)),
        }
    }

    fn entry(&self, character_id: u64) -> Result<Entry, KeychainError> {
        let store = {
            let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            match &*store {
                Some(opened) => opened.clone(),
                None => store.insert((self.open)().map_err(error)?).clone(),
            }
        };
        store
            .build(&self.service, &format!("character-{character_id}"), None)
            .map_err(error)
    }
}

impl Keychain for OsKeychain {
    fn load(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        match self.entry(character_id)?.get_password() {
            Ok(secret) => Ok(Some(RefreshToken::new(secret))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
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
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(error(e)),
        }
    }
}

fn error(e: keyring_core::Error) -> KeychainError {
    KeychainError(e.to_string())
}

#[cfg(target_os = "macos")]
fn open_os_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(target_os = "windows")]
fn open_os_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
fn open_os_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "windows",
    all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    )
)))]
fn open_os_store() -> keyring_core::Result<Arc<CredentialStore>> {
    Err(keyring_core::Error::NotSupportedByStore(
        "this platform has no OS keychain Polarized can use".into(),
    ))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use keyring_core::{Error, mock};

    use super::*;

    #[test]
    fn a_keychain_that_was_unavailable_is_used_once_it_comes_up() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let counted = attempts.clone();
        let keychain = OsKeychain::with_store(move || {
            if counted.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(Error::NoStorageAccess("no Secret Service on D-Bus".into()))
            } else {
                Ok(mock::Store::new()? as Arc<CredentialStore>)
            }
        });
        let token = RefreshToken::new("refresh-secret".into());

        assert!(keychain.save(7, &token).is_err());
        keychain.save(7, &token).unwrap();

        assert!(keychain.load(7).unwrap() == Some(token));
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            2,
            "a working store is kept"
        );
    }
}
