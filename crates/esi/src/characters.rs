//! The installation's characters: logging in and out, and each one's status.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{broadcast, mpsc, oneshot, watch};

use crate::keychain::{Keychain, KeychainError};
use crate::sso::{Browser, DEFAULT_RETRY, LoginError, RefreshError, Session, Sso, SsoConfig};
use crate::token::{AccessToken, RefreshToken};

/// How a character is doing, as the `characters` topic shows it (ADR 0008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterStatus {
    Ok,
    /// The refresh token is missing, expired or revoked: log in again.
    TokenExpired,
    /// ESI or SSO failed; the next try is at `retry_at`. `since` is the first
    /// failure after ESI last answered or the character logged in, and stays
    /// over further tries that fail. Both are Unix milliseconds.
    EsiError {
        since: i64,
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
    logins: Logins,
    browser: Arc<dyn Browser>,
    /// Held for the whole of a login, so only one listens on the callback
    /// port at a time.
    login: tokio::sync::Mutex<()>,
    /// The newest login, which the phase is about.
    current: Mutex<Current>,
    phase: watch::Sender<Option<LoginPhase>>,
}

/// The characters' logins, and what it takes to get access tokens from them.
/// Clones share them, so that a refresh can run in a task of its own (see
/// [`to_the_end`]).
#[derive(Clone)]
struct Logins {
    sso: Arc<Sso>,
    keychain: Arc<dyn Keychain>,
    known: Arc<Mutex<BTreeMap<u64, Known>>>,
    /// Held while writing to the keychain, so a refresh that finishes after
    /// a logout can't put the token back.
    writes: Arc<tokio::sync::Mutex<()>>,
    /// Tells of each character that may or may not be proven to peers any
    /// more: see [`Characters::watch_proof`].
    proof_changed: broadcast::Sender<u64>,
}

/// The newest login: its number (counting from 1), and how to cancel it
/// while it runs.
#[derive(Default)]
struct Current {
    number: u64,
    cancel: Option<oneshot::Sender<()>>,
}

/// Requests for a character that failed, with no answer from ESI and no new
/// login in between.
#[derive(Clone, Copy)]
struct Outage {
    /// When the first one did, in Unix milliseconds.
    since: i64,
    /// One of those came since, or nothing failed yet: the next failure
    /// starts another outage.
    over: bool,
}

struct Known {
    name: String,
    status: CharacterStatus,
    /// The latest one. Kept apart from the status, which is `Ok` for a moment
    /// when SSO refreshes the login while ESI is still down.
    outage: Outage,
    access: Option<(AccessToken, i64)>,
    /// The last access token for showing to peers, from the gate login or
    /// narrowed from the tracking login. It was checked before it was put
    /// here, and is never used for tracking, nor `access` for peers.
    gate_access: Option<(AccessToken, i64)>,
    /// Whether the tracking login can be narrowed for showing to peers: it
    /// works, and has `publicData`. `None` until EVE SSO has said.
    can_narrow: Option<bool>,
    /// Held while a login is refreshed. A tracking login's refresh token may
    /// change on every use, so a second refresh at the same time would send
    /// a spent one and make a working login look revoked (#217).
    turn: Arc<tokio::sync::Mutex<()>>,
}

impl Known {
    fn new(name: String) -> Self {
        Self {
            name,
            status: CharacterStatus::Ok,
            outage: Outage {
                since: 0,
                over: true,
            },
            access: None,
            gate_access: None,
            can_narrow: None,
            turn: Arc::default(),
        }
    }

    fn set_status(&mut self, status: CharacterStatus) {
        self.status = status;
        if status != CharacterStatus::Ok {
            self.access = None;
        }
    }

    /// Notes a request that failed at `now`.
    fn fail(&mut self, now: i64) {
        if self.outage.over {
            self.outage = Outage {
                since: now,
                over: false,
            };
        }
    }

    /// The status while a request that [failed](Self::fail) waits until
    /// `retry_at`.
    fn failing(&self, retry_at: i64) -> CharacterStatus {
        CharacterStatus::EsiError {
            since: self.outage.since,
            retry_at,
        }
    }

    /// SSO failed: no access token until it is asked again after `wait`.
    fn fail_refresh(&mut self, wait: Duration) {
        let now = now_millis();
        self.fail(now);
        self.set_status(self.failing(now + wait.as_millis() as i64));
    }

    /// The tracking login is gone or revoked: only another one helps.
    fn expire(&mut self) {
        self.set_status(CharacterStatus::TokenExpired);
        self.can_narrow = Some(false);
    }
}

/// `token`, unless it is missing or about to expire.
fn fresh(token: &Option<(AccessToken, i64)>) -> Option<(AccessToken, i64)> {
    let is_fresh = |(_, expires_at): &&(_, i64)| expires_at - EXPIRY_MARGIN > now_secs();
    token.as_ref().filter(is_fresh).cloned()
}

/// Which of a character's two logins a keychain call is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Tracking,
    Gate,
}

impl Kind {
    fn load(self, keychain: &dyn Keychain, id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        match self {
            Self::Tracking => keychain.load(id),
            Self::Gate => keychain.load_gate(id),
        }
    }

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
            .map(|(id, name)| (id, Known::new(name)))
            .collect();
        Self {
            logins: Logins {
                sso: Arc::new(Sso::new(config)),
                keychain,
                known: Arc::new(Mutex::new(known)),
                writes: Arc::default(),
                proof_changed: broadcast::Sender::new(16),
            },
            browser,
            login: tokio::sync::Mutex::new(()),
            current: Mutex::default(),
            phase: watch::Sender::new(None),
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
        let (session, _writes) = self.run_login(None).await?;
        let mut known = self.lock();
        let entry = known
            .entry(session.character_id)
            .or_insert_with(|| Known::new(session.name.clone()));
        entry.name.clone_from(&session.name);
        entry.status = CharacterStatus::Ok;
        entry.outage.over = true;
        entry.access = Some((session.access_token, session.expires_at));
        entry.can_narrow = Some(session.has_public_data);
        Ok(CharacterState {
            id: session.character_id,
            name: session.name,
            status: CharacterStatus::Ok,
        })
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
        let (session, _writes) = self.run_login(Some(pasted)).await?;
        let mut known = self.lock();
        let entry = known
            .entry(session.character_id)
            .or_insert_with(|| Known::new(session.name.clone()));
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
            .or_insert_with(|| Known::new(name));
    }

    /// Runs a login through EVE SSO and stores its refresh token, holding
    /// the keychain writes until the caller has listed the result: a gate
    /// login that may also be `pasted`, or else a tracking login.
    async fn run_login(
        &self,
        mut pasted: Option<mpsc::Receiver<String>>,
    ) -> Result<(Session, tokio::sync::OwnedMutexGuard<()>), LoginError> {
        let kind = match pasted {
            Some(_) => Kind::Gate,
            None => Kind::Tracking,
        };
        let Logins { sso, writes, .. } = &self.logins;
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
                match pasted.as_mut() {
                    None => sso.login(browser).await,
                    Some(pasted) => sso.login_gate_or_pasted(browser, pasted).await,
                }
            } => session?,
        };
        self.set_phase(number, LoginPhase::SavingToKeychain);
        let writes = tokio::select! {
            biased;
            _ = &mut cancel_rx => return Err(LoginError::Cancelled),
            writes = writes.clone().lock_owned() => writes,
        };
        let id = session.character_id;
        let keychain = self.logins.keychain.clone();
        let token = session.refresh_token.clone();
        let mut save =
            tokio::task::spawn_blocking(move || kind.save(keychain.as_ref(), id, &token));
        let saved = tokio::select! {
            saved = &mut save => saved.expect("the keychain panicked"),
            _ = &mut cancel_rx => {
                tokio::spawn(abandon_save(
                    save,
                    writes,
                    self.logins.clone(),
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
        let _writes = self.logins.writes.lock().await;
        let keychain = self.logins.keychain.clone();
        tokio::task::spawn_blocking(move || {
            keychain.delete(character_id)?;
            keychain.delete_gate(character_id)
        })
        .await
        .expect("the keychain panicked")?;
        Ok(self.lock().remove(&character_id).is_some())
    }

    /// Whether `character_id` has a gate login in the keychain. One without
    /// may still be proven to peers by its tracking login: see
    /// [`can_prove`](Self::can_prove).
    pub async fn has_gate_login(&self, character_id: u64) -> Result<bool, KeychainError> {
        let gate_login = self.logins.load(Kind::Gate, character_id).await?;
        Ok(gate_login.is_some())
    }

    /// Whether `character_id` has a login that can prove it to peers
    /// ([`gate_token`](Self::gate_token)): a gate login, or a tracking login
    /// with `publicData`. If not, [`login`](Self::login) again gives it one.
    ///
    /// Whether the tracking login has it is known from its first access
    /// token, so EVE SSO may be asked for one. If it can't be reached, this is
    /// `true`: asking for another login wouldn't help, and the first gate
    /// token asked for settles it (see
    /// [`watch_proof`](Self::watch_proof)). A keychain that can't be read is an
    /// error, not a `false`.
    pub async fn can_prove(&self, character_id: u64) -> Result<bool, KeychainError> {
        if self.has_gate_login(character_id).await? {
            return Ok(true);
        }
        let known = match self.lock().get(&character_id) {
            None => return Ok(false),
            Some(known) => known.can_narrow,
        };
        if let Some(can_narrow) = known {
            return Ok(can_narrow);
        }
        let logins = self.logins.clone();
        let asked = to_the_end(async move {
            let _turn = logins.turn(character_id).await?;
            logins.ask_can_narrow(character_id).await
        });
        match asked.await {
            Ok(can_narrow) => Ok(can_narrow),
            Err(TokenErrorOrKeychain::Token(TokenError::Failed(_))) => Ok(true),
            Err(TokenErrorOrKeychain::Token(_)) => Ok(false),
            Err(TokenErrorOrKeychain::Keychain(e)) => Err(e),
        }
    }

    /// An access token that proves `character_id` to peers and grants
    /// nothing (ADR 0014). It is refreshed first if it's missing or about to
    /// expire, with no browser: from the character's gate login if it has
    /// one, or else narrowed from its tracking login.
    ///
    /// [`TokenError::Expired`] means that neither can give one: log in again
    /// ([`login`](Self::login)). A gate login found revoked is deleted from
    /// the keychain. A tracking login found revoked makes the character's
    /// status `TokenExpired`. Until it is known whether the tracking login has
    /// `publicData`, this first refreshes it as
    /// [`access_token`](Self::access_token) does, which sets the status.
    /// Otherwise neither the status nor the token that hands out changes.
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
        let cached = match self.lock().get(&character_id) {
            None => return Err(TokenError::UnknownCharacter),
            Some(known) => fresh(&known.gate_access),
        };
        if let Some(token) = cached {
            return Ok(token);
        }
        let logins = self.logins.clone();
        let token = to_the_end(async move {
            let token = logins.gate_token(character_id).await;
            if let Err(TokenErrorOrKeychain::Token(TokenError::Expired)) = token {
                let _ = logins.proof_changed.send(character_id);
            }
            token
        });
        Ok(token.await?)
    }

    /// Hears the ID of each character for which
    /// [`can_prove`](Self::can_prove) may have another answer now, other than
    /// by a [`login`](Self::login) that succeeded: a gate token was asked for
    /// and no login gave one, EVE SSO has said what the tracking login has, or
    /// a cancelled login was saved after all. Its status may have changed too.
    /// A receiver that falls behind is told how many it missed.
    pub fn watch_proof(&self) -> broadcast::Receiver<u64> {
        self.logins.proof_changed.subscribe()
    }

    /// Checks every character's refresh token with EVE SSO and updates its
    /// status. Returns keychain failures, which statuses can't show.
    pub async fn check_all(&self) -> Vec<(u64, KeychainError)> {
        let ids: Vec<u64> = self.lock().keys().copied().collect();
        let mut problems = Vec::new();
        for id in ids {
            let logins = self.logins.clone();
            let checked = to_the_end(async move {
                let _turn = logins.turn(id).await?;
                logins.refresh(id).await
            });
            if let Err(TokenErrorOrKeychain::Keychain(e)) = checked.await {
                problems.push((id, e));
            }
        }
        problems
    }

    /// An access token for `character_id`, refreshed first if it's missing
    /// or about to expire. Updates the character's status.
    pub async fn access_token(&self, character_id: u64) -> Result<AccessToken, TokenError> {
        let cached = match self.lock().get(&character_id) {
            None => return Err(TokenError::UnknownCharacter),
            Some(known) => fresh(&known.access),
        };
        if let Some((token, _)) = cached {
            return Ok(token);
        }
        let logins = self.logins.clone();
        let token = to_the_end(async move {
            let _turn = logins.turn(character_id).await?;
            // Another refresh may have just had one.
            let had = logins.with(character_id, |k| fresh(&k.access))?;
            match had {
                Some((token, _)) => Ok(token),
                None => logins.refresh(character_id).await,
            }
        });
        Ok(token.await?)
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

    /// The same for a request that [failed](Self::esi_failed), and is made
    /// again at `retry_at`.
    pub(crate) fn set_polled_failure(&self, id: u64, retry_at: i64) -> bool {
        let failing = self.logins.with(id, |k| k.failing(retry_at));
        failing.is_ok_and(|status| self.set_polled_status(id, status))
    }

    /// Notes that ESI failed to answer a request for `id` at `now`, in Unix
    /// milliseconds.
    pub(crate) fn esi_failed(&self, id: u64, now: i64) {
        let _ = self.logins.with(id, |k| k.fail(now));
    }

    /// Notes that ESI answered a request for `id`.
    pub(crate) fn esi_answered(&self, id: u64) {
        let _ = self.logins.with(id, |k| k.outage.over = true);
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<u64, Known>> {
        self.logins.lock()
    }

    fn lock_current(&self) -> MutexGuard<'_, Current> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Logins {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<u64, Known>> {
        self.known.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Reads or changes what is known of the character, with `act`.
    fn with<T>(&self, id: u64, act: impl FnOnce(&mut Known) -> T) -> Result<T, TokenError> {
        let mut known = self.lock();
        let entry = known.get_mut(&id).ok_or(TokenError::UnknownCharacter)?;
        Ok(act(entry))
    }

    /// Waits until no other refresh of the character's logins runs, and
    /// keeps others waiting until the guard is dropped.
    async fn turn(&self, id: u64) -> Result<tokio::sync::OwnedMutexGuard<()>, TokenError> {
        let turn = self.with(id, |k| k.turn.clone())?;
        Ok(turn.lock_owned().await)
    }

    async fn load(&self, kind: Kind, id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        let keychain = self.keychain.clone();
        tokio::task::spawn_blocking(move || kind.load(keychain.as_ref(), id))
            .await
            .expect("the keychain panicked")
    }

    /// An access token with all of the tracking login's scopes, which are
    /// noted. Updates the character's status. The caller holds the
    /// [`turn`](Self::turn).
    async fn refresh(&self, id: u64) -> Result<AccessToken, TokenErrorOrKeychain> {
        let stored = match self.load(Kind::Tracking, id).await {
            Ok(Some(token)) => token,
            Ok(None) => {
                self.with(id, Known::expire)?;
                return Err(TokenError::Expired.into());
            }
            Err(e) => {
                // The login may be fine: once the keychain can be read, the
                // next gate token asked for finds out.
                self.with(id, |k| {
                    k.set_status(CharacterStatus::TokenExpired);
                    k.can_narrow = None;
                })?;
                return Err(TokenErrorOrKeychain::Keychain(e));
            }
        };
        let answer = self.sso.refresh(&stored).await;
        match answer {
            Ok(session) if session.character_id == id => {
                let access = session.access_token.clone();
                let is_current = self
                    .settle(
                        Kind::Tracking,
                        id,
                        stored,
                        Some(session.refresh_token),
                        |k| {
                            k.status = CharacterStatus::Ok;
                            k.access = Some((session.access_token, session.expires_at));
                            k.can_narrow = Some(session.has_public_data);
                        },
                    )
                    .await?;
                if is_current {
                    Ok(access)
                } else {
                    self.newer_access(id)
                }
            }
            Ok(_) => {
                self.with(id, Known::expire)?;
                Err(another_character().into())
            }
            Err(RefreshError::Revoked) => {
                if self.expire(id, stored).await? {
                    Err(TokenError::Expired.into())
                } else {
                    self.newer_access(id)
                }
            }
            Err(RefreshError::Unusable {
                reason,
                refresh_token,
            }) => {
                self.settle(Kind::Tracking, id, stored, Some(refresh_token), |k| {
                    k.fail_refresh(DEFAULT_RETRY)
                })
                .await?;
                Err(TokenError::Failed(reason.to_string()).into())
            }
            Err(RefreshError::Failed {
                reason,
                retry_after,
            }) => {
                self.with(id, |k| k.fail_refresh(retry_after))?;
                Err(TokenError::Failed(reason).into())
            }
        }
    }

    /// The access token of the login that took the place of the one being
    /// refreshed.
    fn newer_access(&self, id: u64) -> Result<AccessToken, TokenErrorOrKeychain> {
        let newer = self.with(id, |k| fresh(&k.access))?;
        Ok(newer.ok_or_else(logged_in_meanwhile)?.0)
    }

    /// See [`Characters::gate_token`].
    async fn gate_token(&self, id: u64) -> Result<(AccessToken, i64), TokenErrorOrKeychain> {
        let _turn = self.turn(id).await?;
        // Another refresh may have just had one.
        if let Some(token) = self.with(id, |k| fresh(&k.gate_access))? {
            return Ok(token);
        }
        if let Some(stored) = self.load(Kind::Gate, id).await? {
            match self.sso.refresh_gate(&stored).await {
                Err(RefreshError::Revoked) => self.forget_gate_login(id, stored).await?,
                answer => return self.gate_answer(Kind::Gate, id, stored, answer).await,
            }
        }
        if !self.ask_can_narrow(id).await? {
            return Err(TokenError::Expired.into());
        }
        let Some(stored) = self.load(Kind::Tracking, id).await? else {
            return Err(TokenError::Expired.into());
        };
        match self.sso.narrow(&stored).await {
            Err(RefreshError::Revoked) => {
                if self.expire(id, stored).await? {
                    return Err(TokenError::Expired.into());
                }
                Err(logged_in_meanwhile().into())
            }
            answer => self.gate_answer(Kind::Tracking, id, stored, answer).await,
        }
    }

    /// Settles EVE SSO's `answer` to asking the character's login of `kind`,
    /// whose refresh token was `stored`, for a token to show to peers. The
    /// answer was checked: it is a token only if peers may see it.
    async fn gate_answer(
        &self,
        kind: Kind,
        id: u64,
        stored: RefreshToken,
        answer: Result<Session, RefreshError>,
    ) -> Result<(AccessToken, i64), TokenErrorOrKeychain> {
        match answer {
            Ok(session) if session.character_id == id => {
                let token = (session.access_token, session.expires_at);
                let kept = token.clone();
                self.settle(kind, id, stored, Some(session.refresh_token), |k| {
                    k.gate_access = Some(kept);
                })
                .await?;
                Ok(token)
            }
            Ok(_) => Err(another_character().into()),
            Err(RefreshError::Unusable {
                reason,
                refresh_token,
            }) => {
                self.settle(kind, id, stored, Some(refresh_token), |_| {})
                    .await?;
                Err(TokenError::Failed(reason.to_string()).into())
            }
            Err(e) => Err(TokenError::Failed(e.to_string()).into()),
        }
    }

    /// [`Known::can_narrow`], asking EVE SSO for an access token if none has
    /// said yet. The caller holds the [`turn`](Self::turn).
    async fn ask_can_narrow(&self, id: u64) -> Result<bool, TokenErrorOrKeychain> {
        if let Some(can_narrow) = self.with(id, |k| k.can_narrow)? {
            return Ok(can_narrow);
        }
        // On an always-on member there is no tracking login, and nothing
        // wrong with the character for that.
        if self.load(Kind::Tracking, id).await?.is_none() {
            return Ok(false);
        }
        let refreshed = self.refresh(id).await;
        let can_narrow = self.with(id, |k| k.can_narrow)?;
        if can_narrow.is_some() {
            let _ = self.proof_changed.send(id);
        }
        refreshed?;
        Ok(can_narrow == Some(true))
    }

    /// Notes that EVE SSO called the tracking login with refresh token
    /// `stored` revoked. `false` if another login took its place meanwhile.
    async fn expire(&self, id: u64, stored: RefreshToken) -> Result<bool, TokenErrorOrKeychain> {
        self.settle(Kind::Tracking, id, stored, None, Known::expire)
            .await
    }

    /// Settles EVE SSO's answer to a refresh with the refresh token `stored`:
    /// saves the `new` one it gave, if it is another, and lets `update` note
    /// the rest. Does neither, and returns `false`, if the character logged in
    /// again meanwhile: that login stays as it is.
    async fn settle(
        &self,
        kind: Kind,
        id: u64,
        stored: RefreshToken,
        new: Option<RefreshToken>,
        update: impl FnOnce(&mut Known),
    ) -> Result<bool, TokenErrorOrKeychain> {
        let _writes = self.writes.lock().await;
        // It may have been logged out meanwhile.
        self.with(id, |_| ())?;
        let keychain = self.keychain.clone();
        let is_current = tokio::task::spawn_blocking(move || {
            if kind.load(keychain.as_ref(), id)?.as_ref() != Some(&stored) {
                return Ok(false);
            }
            if let Some(new) = new.filter(|new| *new != stored) {
                kind.save(keychain.as_ref(), id, &new)?;
            }
            Ok(true)
        })
        .await
        .expect("the keychain panicked")
        .map_err(TokenErrorOrKeychain::Keychain)?;
        if is_current {
            self.with(id, update)?;
        }
        Ok(is_current)
    }

    /// Deletes the character's gate login, which EVE SSO said is revoked, as
    /// logging out does. A gate login stored meanwhile (logged in again) is
    /// another one, and stays.
    async fn forget_gate_login(
        &self,
        id: u64,
        revoked: RefreshToken,
    ) -> Result<(), TokenErrorOrKeychain> {
        let _writes = self.writes.lock().await;
        let keychain = self.keychain.clone();
        tokio::task::spawn_blocking(move || {
            if keychain.load_gate(id)? == Some(revoked) {
                keychain.delete_gate(id)?;
            }
            Ok(())
        })
        .await
        .expect("the keychain panicked")
        .map_err(TokenErrorOrKeychain::Keychain)
    }
}

fn another_character() -> TokenError {
    TokenError::Failed("EVE SSO answered for another character".into())
}

fn logged_in_meanwhile() -> TokenError {
    TokenError::Failed("the character logged in again meanwhile".into())
}

/// Runs `refresh` in a task of its own, so that it ends even if the caller
/// stops waiting, as the runtime does for a gate token that takes too long.
/// EVE SSO may have replaced the refresh token by then, and a login whose new
/// one isn't saved is lost.
async fn to_the_end<T: Send + 'static>(
    refresh: impl Future<Output = Result<T, TokenErrorOrKeychain>> + Send + 'static,
) -> Result<T, TokenErrorOrKeychain> {
    match tokio::spawn(refresh).await {
        Ok(result) => result,
        Err(e) if e.is_panic() => std::panic::resume_unwind(e.into_panic()),
        Err(_) => Err(TokenError::Failed("the app is closing".into()).into()),
    }
}

/// Undoes the keychain save of a cancelled login once the keychain lets it
/// finish, holding the keychain writes until then. A character listed by
/// then keeps the token, and what its new login can do is asked anew.
async fn abandon_save(
    save: tokio::task::JoinHandle<Result<(), KeychainError>>,
    _writes: tokio::sync::OwnedMutexGuard<()>,
    logins: Logins,
    kind: Kind,
    id: u64,
) {
    if !matches!(save.await, Ok(Ok(()))) {
        return;
    }
    if logins.with(id, |k| k.can_narrow = None).is_ok() {
        let _ = logins.proof_changed.send(id);
        return;
    }
    let keychain = logins.keychain;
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

impl From<TokenErrorOrKeychain> for TokenError {
    fn from(e: TokenErrorOrKeychain) -> Self {
        match e {
            TokenErrorOrKeychain::Token(e) => e,
            TokenErrorOrKeychain::Keychain(e) => Self::Failed(e.to_string()),
        }
    }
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
