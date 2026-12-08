//! The installation's characters: logging in and out, and each one's status.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::oneshot;

use crate::keychain::{Keychain, KeychainError};
use crate::sso::{Browser, LoginError, RefreshError, Session, Sso, SsoConfig};
use crate::token::{AccessToken, RefreshToken};

/// How a character is doing, as the `characters` topic shows it (ADR 0008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterStatus {
    Ok,
    /// The refresh token is missing, expired or revoked: log in again.
    TokenExpired,
    /// ESI or SSO failed; the next try is at `retry_at` (Unix milliseconds).
    EsiError {
        retry_at: i64,
    },
    /// The character isn't logged in to the game (set by [`crate::Poller`]).
    Offline,
}

/// One character and its status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterState {
    pub id: u64,
    pub name: String,
    pub status: CharacterStatus,
}

/// Why no access token could be had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenError {
    UnknownCharacter,
    /// Log in again.
    Expired,
    Failed(String),
}

/// An access token this close to expiry is refreshed before use.
const EXPIRY_MARGIN: i64 = 60;

/// Every character logged in on this installation.
///
/// The names live in installation data, which the caller keeps; refresh
/// tokens live in the [`Keychain`] only. Access tokens are kept in memory.
pub struct Characters {
    sso: Sso,
    keychain: Arc<dyn Keychain>,
    browser: Arc<dyn Browser>,
    known: Mutex<BTreeMap<u64, Known>>,
    /// Held for the whole of a login, so only one listens on the callback
    /// port at a time.
    login: tokio::sync::Mutex<()>,
    /// Cancels the login in progress, if any.
    cancel: Mutex<Option<oneshot::Sender<()>>>,
    /// Held while writing to the keychain, so a refresh that finishes after
    /// a logout can't put the token back.
    writes: tokio::sync::Mutex<()>,
}

struct Known {
    name: String,
    status: CharacterStatus,
    access: Option<(AccessToken, i64)>,
}

impl Characters {
    /// The characters `known` from installation data, each `Ok` until
    /// [`check_all`](Self::check_all) says otherwise.
    pub fn new(
        config: SsoConfig,
        keychain: Arc<dyn Keychain>,
        browser: Arc<dyn Browser>,
        known: impl IntoIterator<Item = (u64, String)>,
    ) -> Self {
        let known = known
            .into_iter()
            .map(|(id, name)| {
                (
                    id,
                    Known {
                        name,
                        status: CharacterStatus::Ok,
                        access: None,
                    },
                )
            })
            .collect();
        Self {
            sso: Sso::new(config),
            keychain,
            browser,
            known: Mutex::new(known),
            login: tokio::sync::Mutex::new(()),
            cancel: Mutex::new(None),
            writes: tokio::sync::Mutex::new(()),
        }
    }

    /// Every character, ordered by name (ignoring case), then ID.
    pub fn list(&self) -> Vec<CharacterState> {
        let mut list: Vec<_> = self
            .lock()
            .iter()
            .map(|(id, k)| CharacterState {
                id: *id,
                name: k.name.clone(),
                status: k.status,
            })
            .collect();
        list.sort_by_key(|c| (c.name.to_lowercase(), c.id));
        list
    }

    /// Logs a character in through EVE SSO in the browser and stores its
    /// refresh token in the keychain. Logging in a known character again
    /// replaces its token and makes it `Ok`. Starting a login cancels one
    /// still waiting for the browser.
    pub async fn login(&self) -> Result<CharacterState, LoginError> {
        let (cancel_tx, cancel_rx) = oneshot::channel();
        if let Some(previous) = self.lock_cancel().replace(cancel_tx) {
            let _ = previous.send(());
        }
        let _login = self.login.lock().await;
        let session = tokio::select! {
            session = self.sso.login(self.browser.as_ref()) => session?,
            _ = cancel_rx => return Err(LoginError::Cancelled),
        };
        let _writes = self.writes.lock().await;
        self.save_token(session.character_id, session.refresh_token.clone())
            .await
            .map_err(|e| LoginError::Keychain(e.0))?;
        let state = CharacterState {
            id: session.character_id,
            name: session.name.clone(),
            status: CharacterStatus::Ok,
        };
        self.lock().insert(
            session.character_id,
            Known {
                name: session.name,
                status: CharacterStatus::Ok,
                access: Some((session.access_token, session.expires_at)),
            },
        );
        Ok(state)
    }

    /// Logs `character_id` out and removes its refresh token from the
    /// keychain. `false` if it wasn't logged in.
    pub async fn logout(&self, character_id: u64) -> Result<bool, KeychainError> {
        let _writes = self.writes.lock().await;
        let keychain = self.keychain.clone();
        tokio::task::spawn_blocking(move || keychain.delete(character_id))
            .await
            .expect("the keychain panicked")?;
        Ok(self.lock().remove(&character_id).is_some())
    }

    /// Checks every character's refresh token with EVE SSO and updates its
    /// status. Returns keychain failures, which statuses can't show.
    pub async fn check_all(&self) -> Vec<(u64, KeychainError)> {
        let ids: Vec<u64> = self.lock().keys().copied().collect();
        let mut problems = Vec::new();
        for id in ids {
            if let Err(TokenErrorOrKeychain::Keychain(e)) = self.refresh(id).await {
                problems.push((id, e));
            }
        }
        problems
    }

    /// An access token for `character_id`, refreshed first if it's missing
    /// or about to expire. Updates the character's status.
    pub async fn access_token(&self, character_id: u64) -> Result<AccessToken, TokenError> {
        if let Some((token, expires_at)) = self
            .lock()
            .get(&character_id)
            .ok_or(TokenError::UnknownCharacter)?
            .access
            .clone()
            && expires_at - EXPIRY_MARGIN > now_secs()
        {
            return Ok(token);
        }
        self.refresh(character_id).await.map_err(|e| match e {
            TokenErrorOrKeychain::Token(e) => e,
            TokenErrorOrKeychain::Keychain(e) => TokenError::Failed(e.to_string()),
        })
    }

    async fn refresh(&self, id: u64) -> Result<AccessToken, TokenErrorOrKeychain> {
        let keychain = self.keychain.clone();
        let stored = tokio::task::spawn_blocking(move || keychain.load(id))
            .await
            .expect("the keychain panicked");
        let stored = match stored {
            Ok(Some(token)) => token,
            Ok(None) => {
                self.set_status(id, CharacterStatus::TokenExpired);
                return Err(TokenError::Expired.into());
            }
            Err(e) => {
                self.set_status(id, CharacterStatus::TokenExpired);
                return Err(TokenErrorOrKeychain::Keychain(e));
            }
        };
        match self.sso.refresh(&stored).await {
            Ok(session) if session.character_id == id => self.refreshed(id, &stored, session).await,
            Ok(_) => {
                self.set_status(id, CharacterStatus::TokenExpired);
                Err(TokenError::Failed("EVE SSO answered for another character".into()).into())
            }
            Err(RefreshError::Revoked) => {
                self.set_status(id, CharacterStatus::TokenExpired);
                Err(TokenError::Expired.into())
            }
            Err(RefreshError::Failed {
                reason,
                retry_after,
            }) => {
                let retry_at = now_millis() + retry_after.as_millis() as i64;
                self.set_status(id, CharacterStatus::EsiError { retry_at });
                Err(TokenError::Failed(reason).into())
            }
        }
    }

    async fn refreshed(
        &self,
        id: u64,
        stored: &RefreshToken,
        session: Session,
    ) -> Result<AccessToken, TokenErrorOrKeychain> {
        let _writes = self.writes.lock().await;
        if !self.lock().contains_key(&id) {
            // Logged out meanwhile.
            return Err(TokenError::UnknownCharacter.into());
        }
        if session.refresh_token != *stored {
            self.save_token(id, session.refresh_token).await?;
        }
        let mut known = self.lock();
        let Some(entry) = known.get_mut(&id) else {
            // Logged out meanwhile.
            return Err(TokenError::UnknownCharacter.into());
        };
        entry.status = CharacterStatus::Ok;
        entry.access = Some((session.access_token.clone(), session.expires_at));
        Ok(session.access_token)
    }

    async fn save_token(&self, id: u64, token: RefreshToken) -> Result<(), KeychainError> {
        let keychain = self.keychain.clone();
        tokio::task::spawn_blocking(move || keychain.save(id, &token))
            .await
            .expect("the keychain panicked")
    }

    /// Sets a status found by polling ESI, keeping the access token. A
    /// `TokenExpired` status stays until the character logs in again.
    /// Returns whether the status changed.
    pub(crate) fn set_polled_status(&self, id: u64, status: CharacterStatus) -> bool {
        match self.lock().get_mut(&id) {
            Some(entry)
                if entry.status != status && entry.status != CharacterStatus::TokenExpired =>
            {
                entry.status = status;
                true
            }
            _ => false,
        }
    }

    fn set_status(&self, id: u64, status: CharacterStatus) {
        if let Some(entry) = self.lock().get_mut(&id) {
            entry.status = status;
            if status != CharacterStatus::Ok {
                entry.access = None;
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<u64, Known>> {
        self.known.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_cancel(&self) -> MutexGuard<'_, Option<oneshot::Sender<()>>> {
        self.cancel.lock().unwrap_or_else(|e| e.into_inner())
    }
}

enum TokenErrorOrKeychain {
    Token(TokenError),
    Keychain(KeychainError),
}

impl From<TokenError> for TokenErrorOrKeychain {
    fn from(e: TokenError) -> Self {
        Self::Token(e)
    }
}

impl From<KeychainError> for TokenErrorOrKeychain {
    fn from(e: KeychainError) -> Self {
        Self::Keychain(e)
    }
}

fn now_secs() -> i64 {
    now().as_secs() as i64
}

fn now_millis() -> i64 {
    now().as_millis() as i64
}

fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is after 1970")
}
