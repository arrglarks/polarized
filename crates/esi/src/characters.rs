//! The installation's characters: logging in and out, and each one's status.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{broadcast, mpsc, oneshot, watch};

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

/// How far the login in progress has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginPhase {
    /// EVE SSO is open in the browser, and the redirect hasn't come back.
    WaitingForBrowser,
    /// The browser is done, and the refresh token is being stored. The OS
    /// keychain may be showing an unlock or allow-access prompt meanwhile.
    SavingToKeychain,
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
    known: Arc<Mutex<BTreeMap<u64, Known>>>,
    /// Held for the whole of a login, so only one listens on the callback
    /// port at a time.
    login: tokio::sync::Mutex<()>,
    /// The newest login, which the phase is about.
    current: Mutex<Current>,
    phase: watch::Sender<Option<LoginPhase>>,
    /// Held while writing to the keychain, so a refresh that finishes after
    /// a logout can't put the token back.
    writes: Arc<tokio::sync::Mutex<()>>,
    /// Tells of each gate login found revoked and deleted.
    gate_revoked: broadcast::Sender<u64>,
}

/// The newest login: its number (counting from 1), and how to cancel it
/// while it runs.
#[derive(Default)]
struct Current {
    number: u64,
    cancel: Option<oneshot::Sender<()>>,
}

struct Known {
    name: String,
    status: CharacterStatus,
    access: Option<(AccessToken, i64)>,
    /// The gate login's access token, once one has been had.
    gate_access: Option<(AccessToken, i64)>,
}

/// Which of a character's two logins a keychain call is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Tracking,
    Gate,
}

impl Kind {
    fn save(
        self,
        keychain: &dyn Keychain,
        id: u64,
        token: &RefreshToken,
    ) -> Result<(), KeychainError> {
        match self {
            Self::Tracking => keychain.save(id, token),
            Self::Gate => keychain.save_gate(id, token),
        }
    }

    fn delete(self, keychain: &dyn Keychain, id: u64) -> Result<(), KeychainError> {
        match self {
            Self::Tracking => keychain.delete(id),
            Self::Gate => keychain.delete_gate(id),
        }
    }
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
                        gate_access: None,
                    },
                )
            })
            .collect();
        Self {
            sso: Sso::new(config),
            keychain,
            browser,
            known: Arc::new(Mutex::new(known)),
            login: tokio::sync::Mutex::new(()),
            current: Mutex::default(),
            phase: watch::Sender::new(None),
            writes: Arc::default(),
            gate_revoked: broadcast::Sender::new(16),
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
    /// replaces its token and makes it `Ok`. Starting a login cancels the
    /// one in progress, as [`cancel_login`](Self::cancel_login) does.
    ///
    /// [`login_phase`](Self::login_phase) says how far it has got meanwhile.
    pub async fn login(&self) -> Result<CharacterState, LoginError> {
        let (session, _writes) = self.run_login(Kind::Tracking, None, None).await?;
        let state = CharacterState {
            id: session.character_id,
            name: session.name.clone(),
            status: CharacterStatus::Ok,
        };
        let mut known = self.lock();
        let gate_access = known
            .remove(&session.character_id)
            .and_then(|k| k.gate_access);
        known.insert(
            session.character_id,
            Known {
                name: session.name,
                status: CharacterStatus::Ok,
                access: Some((session.access_token, session.expires_at)),
                gate_access,
            },
        );
        Ok(state)
    }

    /// Logs in the gate login of `character_id`, which must be logged in:
    /// a second EVE SSO login with no scopes, whose refresh token is kept
    /// in the keychain apart from the tracking login's (ADR 0014). It
    /// shares the callback port, [`login_phase`](Self::login_phase) and
    /// [`cancel_login`](Self::cancel_login) with [`login`](Self::login).
    /// Logging it in again replaces it.
    pub async fn gate_login(&self, character_id: u64) -> Result<(), LoginError> {
        if !self.lock().contains_key(&character_id) {
            return Err(LoginError::UnknownCharacter);
        }
        let (session, _writes) = self.run_login(Kind::Gate, Some(character_id), None).await?;
        if let Some(known) = self.lock().get_mut(&character_id) {
            known.gate_access = Some((session.access_token, session.expires_at));
            return Ok(());
        }
        // Logged out while the browser was open: take the token out again.
        let keychain = self.keychain.clone();
        let _ = tokio::task::spawn_blocking(move || keychain.delete_gate(character_id)).await;
        Err(LoginError::UnknownCharacter)
    }

    /// Logs in a gate login, with no tracking login, for whichever character
    /// the user picks, on a box with no browser of its own (the always-on
    /// member, ADR 0001); see [`Sso::login_gate_or_pasted`]. The browser
    /// only shows the URL; the login completes from the loopback listener
    /// or from a redirect URL read from `pasted`. The character becomes
    /// known (the caller adds it to installation data), and logging it in
    /// again replaces its gate login. It shares the callback port and
    /// [`cancel_login`](Self::cancel_login) with [`login`](Self::login).
    pub async fn add_gate_login(
        &self,
        pasted: mpsc::Receiver<String>,
    ) -> Result<CharacterState, LoginError> {
        let (session, _writes) = self.run_login(Kind::Gate, None, Some(pasted)).await?;
        let mut known = self.lock();
        let entry = known.entry(session.character_id).or_insert_with(|| Known {
            name: session.name.clone(),
            status: CharacterStatus::Ok,
            access: None,
            gate_access: None,
        });
        entry.name.clone_from(&session.name);
        entry.gate_access = Some((session.access_token, session.expires_at));
        Ok(CharacterState {
            id: session.character_id,
            name: session.name,
            status: entry.status,
        })
    }

    /// Makes `character_id` known, as logged in by another process sharing
    /// the keychain (the always-on member's `login`, while `run` runs), so
    /// its gate login is used. One already known takes the new name, and
    /// drops the access token it cached from its old gate login, so its
    /// next one comes from the new gate login.
    pub fn add_known(&self, character_id: u64, name: String) {
        self.lock()
            .entry(character_id)
            .and_modify(|k| {
                k.name.clone_from(&name);
                k.gate_access = None;
            })
            .or_insert_with(|| Known {
                name,
                status: CharacterStatus::Ok,
                access: None,
                gate_access: None,
            });
    }

    /// Runs a login through EVE SSO and stores its refresh token, holding
    /// the keychain writes until the caller has listed the result. When
    /// `expect` is given, a login as any other character is refused before
    /// anything is stored.
    async fn run_login(
        &self,
        kind: Kind,
        expect: Option<u64>,
        mut pasted: Option<mpsc::Receiver<String>>,
    ) -> Result<(Session, tokio::sync::OwnedMutexGuard<()>), LoginError> {
        let (cancel_tx, mut cancel_rx) = oneshot::channel();
        let number = {
            let mut current = self.lock_current();
            if let Some(previous) = current.cancel.replace(cancel_tx) {
                let _ = previous.send(());
            }
            current.number += 1;
            self.phase.send_replace(Some(LoginPhase::WaitingForBrowser));
            current.number
        };
        let _phase = PhaseGuard {
            characters: self,
            number,
        };
        let _login = self.login.lock().await;
        let browser = self.browser.as_ref();
        let session = tokio::select! {
            biased;
            _ = &mut cancel_rx => return Err(LoginError::Cancelled),
            session = async {
                match (kind, pasted.as_mut()) {
                    (Kind::Tracking, _) => self.sso.login(browser).await,
                    (Kind::Gate, None) => self.sso.login_gate(browser).await,
                    (Kind::Gate, Some(pasted)) => {
                        self.sso.login_gate_or_pasted(browser, pasted).await
                    }
                }
            } => session?,
        };
        if let Some(expected) = expect
            && session.character_id != expected
        {
            return Err(LoginError::WrongCharacter {
                expected,
                got: session.character_id,
            });
        }
        self.set_phase(number, LoginPhase::SavingToKeychain);
        let writes = tokio::select! {
            biased;
            _ = &mut cancel_rx => return Err(LoginError::Cancelled),
            writes = self.writes.clone().lock_owned() => writes,
        };
        let id = session.character_id;
        let keychain = self.keychain.clone();
        let token = session.refresh_token.clone();
        let mut save =
            tokio::task::spawn_blocking(move || kind.save(keychain.as_ref(), id, &token));
        let saved = tokio::select! {
            saved = &mut save => saved.expect("the keychain panicked"),
            _ = &mut cancel_rx => {
                tokio::spawn(abandon_save(
                    save,
                    writes,
                    self.keychain.clone(),
                    self.known.clone(),
                    kind,
                    id,
                ));
                return Err(LoginError::Cancelled);
            }
        };
        saved.map_err(LoginError::Keychain)?;
        Ok((session, writes))
    }

    /// How far the login in progress has got, or `None` when no login is
    /// running.
    pub fn login_phase(&self) -> Option<LoginPhase> {
        *self.phase.borrow()
    }

    /// Cancels the login in progress: it ends with
    /// [`LoginError::Cancelled`], stores no refresh token and lists no
    /// character. `false` if no login was running.
    ///
    /// A keychain save the login started can't be stopped: once the keychain
    /// lets it finish, the token is deleted again, unless the character was
    /// already listed (then the new token is as good as its old one).
    pub fn cancel_login(&self) -> bool {
        self.lock_current()
            .cancel
            .take()
            .is_some_and(|cancel| cancel.send(()).is_ok())
    }

    /// Watches [`login_phase`](Self::login_phase).
    pub fn watch_login_phase(&self) -> watch::Receiver<Option<LoginPhase>> {
        self.phase.subscribe()
    }

    /// Sets the phase if login `number` is still the newest.
    fn set_phase(&self, number: u64, phase: LoginPhase) {
        let current = self.lock_current();
        if current.number == number {
            self.phase.send_replace(Some(phase));
        }
    }

    /// Logs `character_id` out and removes its refresh tokens, its gate
    /// login's too, from the keychain. `false` if it wasn't logged in.
    pub async fn logout(&self, character_id: u64) -> Result<bool, KeychainError> {
        let _writes = self.writes.lock().await;
        let keychain = self.keychain.clone();
        tokio::task::spawn_blocking(move || {
            keychain.delete(character_id)?;
            keychain.delete_gate(character_id)
        })
        .await
        .expect("the keychain panicked")?;
        Ok(self.lock().remove(&character_id).is_some())
    }

    /// Whether `character_id` has a gate login in the keychain.
    pub async fn has_gate_login(&self, character_id: u64) -> Result<bool, KeychainError> {
        let keychain = self.keychain.clone();
        tokio::task::spawn_blocking(move || keychain.load_gate(character_id))
            .await
            .expect("the keychain panicked")
            .map(|token| token.is_some())
    }

    /// An access token from `character_id`'s gate login, for showing to
    /// peers. It is refreshed first if it's missing or about to expire,
    /// with no browser. [`TokenError::Expired`] means there is no gate login
    /// or it was revoked: run [`gate_login`](Self::gate_login) again. A
    /// revoked one is deleted from the keychain, so
    /// [`has_gate_login`](Self::has_gate_login) is `false` from then on. The
    /// character's status is about its tracking login and isn't changed.
    pub async fn gate_token(&self, character_id: u64) -> Result<AccessToken, TokenError> {
        Ok(self.gate_token_expiring(character_id).await?.0)
    }

    /// [`gate_token`](Self::gate_token), with its `exp` in Unix seconds, so
    /// a fresh one can be shown to peers before it expires. A token handed
    /// out has over a minute left; one asked for later than that is a new
    /// one.
    pub async fn gate_token_expiring(
        &self,
        character_id: u64,
    ) -> Result<(AccessToken, i64), TokenError> {
        if let Some((token, expires_at)) = self
            .lock()
            .get(&character_id)
            .ok_or(TokenError::UnknownCharacter)?
            .gate_access
            .clone()
            && expires_at - EXPIRY_MARGIN > now_secs()
        {
            return Ok((token, expires_at));
        }
        let keychain = self.keychain.clone();
        let stored = tokio::task::spawn_blocking(move || keychain.load_gate(character_id))
            .await
            .expect("the keychain panicked")
            .map_err(|e| TokenError::Failed(e.to_string()))?
            .ok_or(TokenError::Expired)?;
        let session = match self.sso.refresh_gate(&stored).await {
            Ok(session) if session.character_id == character_id => session,
            Ok(_) => {
                return Err(TokenError::Failed(
                    "EVE SSO answered for another character".into(),
                ));
            }
            Err(RefreshError::Revoked) => {
                self.forget_gate_login(character_id, stored).await;
                return Err(TokenError::Expired);
            }
            Err(RefreshError::Failed { reason, .. }) => return Err(TokenError::Failed(reason)),
        };
        let _writes = self.writes.lock().await;
        if !self.lock().contains_key(&character_id) {
            // Logged out meanwhile.
            return Err(TokenError::UnknownCharacter);
        }
        if session.refresh_token != stored {
            let keychain = self.keychain.clone();
            let token = session.refresh_token.clone();
            tokio::task::spawn_blocking(move || keychain.save_gate(character_id, &token))
                .await
                .expect("the keychain panicked")
                .map_err(|e| TokenError::Failed(e.to_string()))?;
        }
        let mut known = self.lock();
        let entry = known
            .get_mut(&character_id)
            .ok_or(TokenError::UnknownCharacter)?;
        entry.gate_access = Some((session.access_token.clone(), session.expires_at));
        Ok((session.access_token, session.expires_at))
    }

    /// Deletes `character_id`'s gate login, which EVE SSO said is revoked,
    /// as logging out does, and tells
    /// [`watch_gate_logins_revoked`](Self::watch_gate_logins_revoked). A
    /// gate login stored meanwhile (logged in again) is another one, and
    /// stays. If the keychain fails, the gate login is kept.
    async fn forget_gate_login(&self, character_id: u64, revoked: RefreshToken) {
        let _writes = self.writes.lock().await;
        let keychain = self.keychain.clone();
        let deleted = tokio::task::spawn_blocking(move || {
            if keychain.load_gate(character_id)? != Some(revoked) {
                return Ok(false);
            }
            keychain.delete_gate(character_id).map(|()| true)
        })
        .await
        .expect("the keychain panicked");
        if !matches!(deleted, Ok(true)) {
            return;
        }
        if let Some(known) = self.lock().get_mut(&character_id) {
            known.gate_access = None;
        }
        let _ = self.gate_revoked.send(character_id);
    }

    /// Hears the ID of each character whose gate login was found revoked
    /// and deleted, whenever a gate token was asked for. It has no gate
    /// login from then on, until [`gate_login`](Self::gate_login) runs
    /// again. A receiver that falls behind is told how many it missed.
    pub fn watch_gate_logins_revoked(&self) -> broadcast::Receiver<u64> {
        self.gate_revoked.subscribe()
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
    ///
    /// Callers must not refresh one character twice at once, whether
    /// through this or [`check_all`](Self::check_all). A tracking login's
    /// refresh token changes on every use, so the second refresh would send
    /// a spent token and mark a working login `TokenExpired` (#217). Today
    /// the app calls `check_all` once at start-up, before polling starts,
    /// and the poller refreshes one character at a time.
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

    fn lock_current(&self) -> MutexGuard<'_, Current> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Undoes the keychain save of a cancelled login once the keychain lets it
/// finish, holding the keychain writes until then. A character listed by
/// then keeps the token.
async fn abandon_save(
    save: tokio::task::JoinHandle<Result<(), KeychainError>>,
    _writes: tokio::sync::OwnedMutexGuard<()>,
    keychain: Arc<dyn Keychain>,
    known: Arc<Mutex<BTreeMap<u64, Known>>>,
    kind: Kind,
    id: u64,
) {
    if !matches!(save.await, Ok(Ok(()))) {
        return;
    }
    if known
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(&id)
    {
        return;
    }
    let _ = tokio::task::spawn_blocking(move || kind.delete(keychain.as_ref(), id)).await;
}

/// Ends a login's phase, and forgets how to cancel it, however the login
/// ends, unless a newer one has started.
struct PhaseGuard<'a> {
    characters: &'a Characters,
    number: u64,
}

impl Drop for PhaseGuard<'_> {
    fn drop(&mut self) {
        let mut current = self.characters.lock_current();
        if current.number == self.number {
            current.cancel = None;
            self.characters.phase.send_replace(None);
        }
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
