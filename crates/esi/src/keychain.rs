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
/// without restarting the app. If an open store stops working, for example
/// because its provider quit, it is dropped and the next call opens it again.
#[derive(Clone)]
pub struct OsKeychain {
    service: String,
    open: Arc<OpenStore>,
    store: Arc<Mutex<Option<Arc<CredentialStore>>>>,
}

type OpenStore = dyn Fn() -> Opened + Send + Sync;

type Opened = keyring_core::Result<Arc<CredentialStore>>;

impl Default for OsKeychain {
    fn default() -> Self {
        Self::with_opener(open_os_store)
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
    fn with_opener(open: impl Fn() -> Opened + Send + Sync + 'static) -> Self {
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
            .map_err(|e| self.failed(e))
    }

    /// Turns a store error into a [`KeychainError`]. An error that says the
    /// store itself is broken drops it, so the next call opens it again.
    fn failed(&self, e: keyring_core::Error) -> KeychainError {
        if matches!(
            e,
            keyring_core::Error::PlatformFailure(_) | keyring_core::Error::NoStorageAccess(_)
        ) {
            *self.store.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
        error(e)
    }
}

impl Keychain for OsKeychain {
    fn load(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        match self.entry(character_id)?.get_password() {
            Ok(secret) => Ok(Some(RefreshToken::new(secret))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(self.failed(e)),
        }
    }

    fn save(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        self.entry(character_id)?
            .set_password(token.secret())
            .map_err(|e| self.failed(e))
    }

    fn delete(&self, character_id: u64) -> Result<(), KeychainError> {
        match self.entry(character_id)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(self.failed(e)),
        }
    }
}

fn error(e: keyring_core::Error) -> KeychainError {
    KeychainError(e.to_string())
}

#[cfg(target_os = "macos")]
fn open_os_store() -> Opened {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(target_os = "windows")]
fn open_os_store() -> Opened {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
fn open_os_store() -> Opened {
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
fn open_os_store() -> Opened {
    Err(keyring_core::Error::NotSupportedByStore(
        "this platform has no OS keychain Polarized can use".into(),
    ))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use keyring_core::api::CredentialStoreApi;
    use keyring_core::{Error, mock};

    use super::*;

    #[test]
    fn a_keychain_that_was_unavailable_is_used_once_it_comes_up() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let counted = attempts.clone();
        let keychain = OsKeychain::with_opener(move || {
            if counted.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(Error::NoStorageAccess("no Secret Service on D-Bus".into()))
            } else {
                Ok(mock::Store::new()? as Arc<CredentialStore>)
            }
        });
        let token = RefreshToken::new("refresh-secret".into());

        assert!(keychain.save(7, &token).is_err());
        keychain.save(7, &token).unwrap();

        assert_eq!(keychain.load(7).unwrap(), Some(token));
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            2,
            "a working store is kept"
        );
    }

    #[test]
    fn a_keychain_that_goes_away_is_opened_again_on_the_next_call() {
        let opened = Arc::new(Mutex::new(Vec::<Arc<mock::Store>>::new()));
        let record = opened.clone();
        let keychain = OsKeychain::with_opener(move || {
            let store = mock::Store::new()?;
            record.lock().unwrap().push(store.clone());
            Ok(store)
        });
        let token = RefreshToken::new("refresh-secret".into());
        keychain.save(7, &token).unwrap();

        // The provider quits: the open store's next call fails.
        let first = opened.lock().unwrap()[0].clone();
        let entry = first
            .build("io.github.arrglarks.polarized", "character-7", None)
            .unwrap();
        let cred: &mock::Cred = entry.as_any().downcast_ref().unwrap();
        cred.set_error(Error::PlatformFailure("D-Bus connection closed".into()));
        assert!(keychain.load(7).is_err());

        assert_eq!(keychain.load(7).unwrap(), None, "a fresh store is used");
        assert_eq!(opened.lock().unwrap().len(), 2);
    }
}
