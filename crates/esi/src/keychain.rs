//! Where refresh tokens live: the OS keychain (spec #35, security invariant
//! 3). Only an always-on member's gate logins live elsewhere, in a file only
//! its user can read ([`FileKeychain`](crate::FileKeychain), ADR 0001).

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
    /// The refresh token of the character's gate login, a separate entry
    /// from its tracking login's; `None` if there is none.
    fn load_gate(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError>;
    /// Stores the gate login's refresh token, replacing any earlier one.
    fn save_gate(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError>;
    /// Removes the gate login's refresh token. Removing none is fine.
    fn delete_gate(&self, character_id: u64) -> Result<(), KeychainError>;
}

/// The keychain couldn't be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeychainError {
    /// No keychain service is available, such as no Secret Service provider
    /// running on Linux. Holds the platform's own words, which the
    /// [`Display`](fmt::Display) text leaves out in favour of the fix.
    Unavailable(String),
    /// The keychain is locked, or the user dismissed its unlock prompt.
    /// Holds the platform's own words, like [`Unavailable`](Self::Unavailable).
    Locked(String),
    /// The keychain is there but the call failed. Holds why.
    Failed(String),
    /// The always-on member's token file ([`FileKeychain`](crate::FileKeychain))
    /// can't be used. Holds the whole message, naming the file.
    File(String),
}

impl fmt::Display for KeychainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable(_) => f.write_str(NO_KEYCHAIN),
            Self::Locked(_) => f.write_str(
                "the OS keychain is locked, or its unlock prompt was dismissed; unlock it, \
                 or accept its prompt when it shows",
            ),
            Self::Failed(why) => write!(f, "the OS keychain failed: {why}"),
            Self::File(why) => f.write_str(why),
        }
    }
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
const NO_KEYCHAIN: &str = "no keychain service is running; Polarized keeps logins in a \
    Secret Service provider such as GNOME Keyring, KWallet, or KeePassXC with Secret \
    Service integration enabled, so start one and unlock it";

#[cfg(not(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
)))]
const NO_KEYCHAIN: &str = "no keychain service is available";

impl std::error::Error for KeychainError {}

/// The OS keychain: Keychain Services on macOS, Credential Manager on
/// Windows, the Secret Service (GNOME Keyring, KWallet, KeePassXC) elsewhere.
///
/// Entries are under the service `io.github.arrglarks.polarized`, one per
/// character, with the user name `character-<id>`, and one per gate login,
/// with the user name `gate-character-<id>`.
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

    fn entry(&self, account: &str) -> Result<Entry, KeychainError> {
        let store = {
            let mut store = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            match &*store {
                Some(opened) => opened.clone(),
                None => store.insert((self.open)().map_err(error)?).clone(),
            }
        };
        store
            .build(&self.service, account, None)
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

impl OsKeychain {
    fn load_account(&self, account: &str) -> Result<Option<RefreshToken>, KeychainError> {
        match self.entry(account)?.get_password() {
            Ok(secret) => Ok(Some(RefreshToken::new(secret))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(self.failed(e)),
        }
    }

    fn save_account(&self, account: &str, token: &RefreshToken) -> Result<(), KeychainError> {
        self.entry(account)?
            .set_password(token.secret())
            .map_err(|e| self.failed(e))
    }

    fn delete_account(&self, account: &str) -> Result<(), KeychainError> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(self.failed(e)),
        }
    }
}

fn tracking_account(character_id: u64) -> String {
    format!("character-{character_id}")
}

fn gate_account(character_id: u64) -> String {
    format!("gate-character-{character_id}")
}

impl Keychain for OsKeychain {
    fn load(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        self.load_account(&tracking_account(character_id))
    }

    fn save(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        self.save_account(&tracking_account(character_id), token)
    }

    fn delete(&self, character_id: u64) -> Result<(), KeychainError> {
        self.delete_account(&tracking_account(character_id))
    }

    fn load_gate(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        self.load_account(&gate_account(character_id))
    }

    fn save_gate(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        self.save_account(&gate_account(character_id), token)
    }

    fn delete_gate(&self, character_id: u64) -> Result<(), KeychainError> {
        self.delete_account(&gate_account(character_id))
    }
}

fn error(e: keyring_core::Error) -> KeychainError {
    let platform_error = match &e {
        keyring_core::Error::PlatformFailure(p) | keyring_core::Error::NoStorageAccess(p) => {
            Some(p.as_ref())
        }
        _ => None,
    };
    match platform_error {
        Some(p) if no_keychain_service(p) => KeychainError::Unavailable(e.to_string()),
        Some(p) if keychain_locked(p) => KeychainError::Locked(e.to_string()),
        _ => KeychainError::Failed(e.to_string()),
    }
}

/// Whether a platform error says the keychain is locked, or that its unlock
/// prompt was dismissed.
#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
fn keychain_locked(e: &(dyn std::error::Error + 'static)) -> bool {
    matches!(
        e.downcast_ref::<secret_service::Error>(),
        Some(secret_service::Error::Locked | secret_service::Error::Prompt)
    )
}

#[cfg(not(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
)))]
fn keychain_locked(_: &(dyn std::error::Error + 'static)) -> bool {
    false
}

/// Whether a platform error says there is no keychain service to talk to:
/// no D-Bus session, nothing on it providing `org.freedesktop.secrets`, or a
/// provider D-Bus couldn't start.
#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
fn no_keychain_service(e: &(dyn std::error::Error + 'static)) -> bool {
    use zbus::DBusError;

    fn no_provider(name: &str) -> bool {
        name == "org.freedesktop.DBus.Error.ServiceUnknown"
            || name == "org.freedesktop.DBus.Error.NameHasNoOwner"
            || name.starts_with("org.freedesktop.DBus.Error.Spawn.")
    }
    fn no_provider_reply(e: &zbus::Error) -> bool {
        match e {
            zbus::Error::MethodError(name, _, _) => no_provider(name.as_str()),
            zbus::Error::FDO(e) => no_provider(e.name().as_str()),
            _ => false,
        }
    }

    match e.downcast_ref::<secret_service::Error>() {
        Some(secret_service::Error::Unavailable) => true,
        Some(secret_service::Error::Zbus(e)) => no_provider_reply(e),
        Some(secret_service::Error::ZbusFdo(e)) => no_provider(e.name().as_str()),
        _ => false,
    }
}

#[cfg(not(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
)))]
fn no_keychain_service(_: &(dyn std::error::Error + 'static)) -> bool {
    false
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

    fn failing_with(e: fn() -> Error) -> OsKeychain {
        OsKeychain::with_opener(move || Err(e()))
    }

    fn saving(keychain: &OsKeychain) -> KeychainError {
        keychain
            .save(7, &RefreshToken::new("refresh-secret".into()))
            .unwrap_err()
    }

    #[test]
    fn other_failures_are_not_a_missing_keychain() {
        let keychain = failing_with(|| Error::PlatformFailure("disk full".into()));

        assert_eq!(
            saving(&keychain),
            KeychainError::Failed("Platform failure: disk full".into())
        );
    }

    #[cfg(all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ))]
    #[test]
    fn no_secret_service_provider_is_a_missing_keychain() {
        let no_session =
            failing_with(|| Error::PlatformFailure(Box::new(secret_service::Error::Unavailable)));
        let no_provider = failing_with(|| {
            Error::PlatformFailure(Box::new(secret_service::Error::Zbus(
                zbus::fdo::Error::ServiceUnknown(
                    "The name org.freedesktop.secrets was not provided by any .service files"
                        .into(),
                )
                .into(),
            )))
        });

        let failed_to_start = failing_with(|| {
            Error::PlatformFailure(Box::new(secret_service::Error::Zbus(
                zbus::fdo::Error::SpawnChildExited("gnome-keyring-daemon exited".into()).into(),
            )))
        });

        assert!(matches!(saving(&no_session), KeychainError::Unavailable(_)));
        assert!(matches!(
            saving(&failed_to_start),
            KeychainError::Unavailable(_)
        ));
        assert!(matches!(
            saving(&no_provider),
            KeychainError::Unavailable(_)
        ));
    }

    #[cfg(all(
        unix,
        not(any(target_os = "macos", target_os = "ios", target_os = "android"))
    ))]
    #[test]
    fn a_locked_keychain_or_a_dismissed_unlock_prompt_is_a_locked_keychain() {
        let locked =
            failing_with(|| Error::NoStorageAccess(Box::new(secret_service::Error::Locked)));
        let dismissed =
            failing_with(|| Error::NoStorageAccess(Box::new(secret_service::Error::Prompt)));

        assert!(matches!(saving(&locked), KeychainError::Locked(_)));
        // Saving a new login creates an item, whose dismissed prompt comes
        // back as a platform failure rather than missing access.
        let dismissed_on_create =
            failing_with(|| Error::PlatformFailure(Box::new(secret_service::Error::Prompt)));

        assert!(matches!(saving(&dismissed), KeychainError::Locked(_)));
        assert!(matches!(
            saving(&dismissed_on_create),
            KeychainError::Locked(_)
        ));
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
