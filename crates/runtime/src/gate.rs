//! The gate of a gated map (ADR 0014): this member's own gate
//! tokens, and the check of a peer's, at the handshake and during the
//! session.
//!
//! The runtime has no ESI or SSO code. The app hands it both as
//! [`GateServices`]: a gate token for each of this member's characters,
//! whether one has a gate login at all, a [`GateTokenCheck`] per peer session (it remembers each character's
//! owner hash for that session), and the [`AffiliationLookup`].
//!
//! A peer passes when at least one of its characters' tokens verifies and
//! that character passes the access policy, through the map's
//! [`AffiliationCache`]. Characters that fail are left out of the session.
//! When the map's ACL is on (ADR 0018), a character must also be on it;
//! one that isn't is never looked up, and fails as `NotAdmitted`.
//! When none pass, the peer is refused with a [`GateReason`]:
//! - `BadToken` if every token failed verification;
//! - otherwise `Unverifiable` if any character failed only because ESI or
//!   CCP's keys couldn't be reached and no grace applied;
//! - otherwise `NotAdmitted` if every character that verified is off the
//!   ACL;
//! - otherwise `NotAllowed`: a character on the ACL (or with the ACL off)
//!   is outside the access policy, so the ACL never widens access.
//!
//! During the session, each side sends a fresh token for
//! each of its gate characters [`GATE_RENEW_BEFORE`] its `exp`, sends a
//! character just switched on (`GateToken`) or off (`GateForget`), and
//! drops a peer's character whose token lapsed (past `exp` and
//! [`GATE_TOKEN_SKEW`]) with no replacement.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::{Duration, SystemTime};

use polarized_core::{AccessPolicy, RoleSnapshots};
use polarized_net::{BoxFuture, GateReason, GateStep, MAX_GATE_CHARACTERS, MAX_GATE_TOKEN_BYTES};
use polarized_store::StoreError;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::affiliation::{
    self, AFFILIATION_FRESH_FOR, AffiliationLookup, Checked, LookedUp, LookupUnreachable,
    SharedCache, Verdict,
};

/// How long checking a peer's tokens may take before the peer counts as
/// `Unverifiable`, well within the handshake's 30 s.
pub(crate) const GATE_CHECK_TIMEOUT: Duration = Duration::from_secs(15);

/// How many of a peer's gate tokens a session checks at once: for each
/// character, its current token, and an older one from before the peer
/// switched it off and on again, whose check still runs (#451).
pub(crate) const MAX_GATE_CHECKS: usize = 2 * MAX_GATE_CHARACTERS;

/// How long getting this member's own gate tokens may take.
pub(crate) const GATE_TOKENS_TIMEOUT: Duration = Duration::from_secs(10);

/// How long before its own token's `exp` a member sends a fresh one. The
/// app's token cache hands out a new token once the old one has under a
/// minute left, so this must be less than that.
pub const GATE_RENEW_BEFORE: Duration = Duration::from_secs(30);

/// How long past its `exp` a peer's token still counts, as when it is
/// verified (ADR 0014). Past that, with no replacement, its character
/// is dropped.
pub(crate) const GATE_TOKEN_SKEW: Duration = Duration::from_secs(60);

/// How long a member waits before asking again for a token it couldn't
/// get (no gate login, or SSO unreachable).
const GATE_TOKEN_RETRY: Duration = Duration::from_secs(60);

/// One of this member's gate tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnToken {
    pub token: String,
    /// Its `exp`.
    pub expires_at: SystemTime,
}

/// A peer's gate token that verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerifiedToken {
    /// From its `sub`.
    pub character_id: u64,
    /// Its `exp`.
    pub expires_at: SystemTime,
}

/// Why a gate token was turned down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenRejected {
    /// It failed verification: signature, issuer, audience, expiry, scopes,
    /// or a changed owner.
    Bad,
    /// CCP's keys couldn't be fetched, so it couldn't be verified.
    Unreachable,
}

/// Checks peers' gate tokens for one peer session
/// (`polarized_esi::GateSession` in the app).
pub trait GateTokenCheck: Send + Sync {
    /// The character and expiry of a token that verifies.
    fn check<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<VerifiedToken, TokenRejected>>;
}

/// The gate logins couldn't be read, such as from a locked keychain. Says
/// why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateLoginsUnreadable(pub String);

impl fmt::Display for GateLoginsUnreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GateLoginsUnreadable {}

/// What gated maps need from ESI and SSO, which the runtime can't reach
/// itself. The app implements it; [`Installation::open`](crate::Installation::open)
/// uses one that has no tokens and can't check any.
pub trait GateServices: Send + Sync {
    /// A gate token for one of this member's characters, or `None` if it
    /// has no gate login (or one can't be had right now). Asked for again
    /// [`GATE_RENEW_BEFORE`] the last one's `expires_at`, so it must then
    /// hand out a new one.
    fn own_token(&self, character_id: u64) -> BoxFuture<'_, Option<OwnToken>>;

    /// Whether one of this member's characters has a gate login: unlike
    /// [`own_token`](Self::own_token), it doesn't matter whether EVE SSO
    /// can be reached.
    fn has_gate_login(
        &self,
        character_id: u64,
    ) -> BoxFuture<'_, Result<bool, GateLoginsUnreadable>>;

    /// A token check for one peer session.
    fn token_checker(&self) -> Box<dyn GateTokenCheck>;

    /// ESI's `/characters/affiliation`.
    fn affiliations(&self) -> &dyn AffiliationLookup;

    /// The wall-clock time, for the affiliation cache and token expiry.
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    /// How often gated maps re-check their characters and their peers'.
    fn recheck_timing(&self) -> RecheckTiming {
        RecheckTiming::Standard
    }
}

/// Gate services for an installation with no ESI: no tokens, and every
/// check fails as unreachable.
pub(crate) struct NoGateServices;

struct Unreachable;

impl GateTokenCheck for Unreachable {
    fn check<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<VerifiedToken, TokenRejected>> {
        Box::pin(async { Err(TokenRejected::Unreachable) })
    }
}

impl AffiliationLookup for Unreachable {
    fn look_up<'a>(
        &'a self,
        _: &'a [u64],
        _: SystemTime,
    ) -> BoxFuture<'a, Result<LookedUp, LookupUnreachable>> {
        Box::pin(async { Err(LookupUnreachable) })
    }
}

impl GateServices for NoGateServices {
    fn own_token(&self, _: u64) -> BoxFuture<'_, Option<OwnToken>> {
        Box::pin(async { None })
    }

    fn has_gate_login(&self, _: u64) -> BoxFuture<'_, Result<bool, GateLoginsUnreadable>> {
        Box::pin(async { Ok(false) })
    }

    fn token_checker(&self) -> Box<dyn GateTokenCheck> {
        Box::new(Unreachable)
    }

    fn affiliations(&self) -> &dyn AffiliationLookup {
        &Unreachable
    }
}

/// A gated map's gate: what its member needs to check characters, and its
/// network side for every handshake.
#[derive(Clone)]
pub(crate) struct MapGate {
    pub services: Arc<dyn GateServices>,
    pub policy: AccessPolicy,
    map_dir: Arc<PathBuf>,
    /// The map's affiliation cache, opened on first use (and again after a
    /// failed open), shared by every clone.
    cache: SharedCache,
    /// The member's signed snapshots, for the ACL in force (ADR 0018);
    /// `None` without an owner key.
    roles: Option<watch::Receiver<RoleSnapshots>>,
}

impl fmt::Debug for MapGate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MapGate")
            .field("policy", &self.policy)
            .field("map_dir", &self.map_dir)
            .finish_non_exhaustive()
    }
}

impl MapGate {
    pub fn new(
        services: Arc<dyn GateServices>,
        policy: AccessPolicy,
        map_dir: PathBuf,
        roles: Option<watch::Receiver<RoleSnapshots>>,
    ) -> Self {
        Self {
            services,
            policy,
            map_dir: Arc::new(map_dir),
            cache: SharedCache::default(),
            roles,
        }
    }

    /// Whether the map's ACL, as it stands now, admits `character_id`
    /// (see [`Member::admits`](crate::Member::admits)).
    pub fn admits(&self, character_id: u64) -> bool {
        self.roles
            .as_ref()
            .is_none_or(|roles| crate::roles::admits(&roles.borrow(), character_id))
    }

    /// The gate step for one handshake, showing `characters` (this
    /// member's switched-on characters). In a map with an owner key, it
    /// shows `member`'s snapshots and keeps the peer's (ADR 0018).
    pub fn peer(&self, characters: Vec<u64>, member: crate::Member) -> PeerGate {
        PeerGate {
            map: self.clone(),
            member,
            checker: self.services.token_checker(),
            own: characters,
            own_expiry: BTreeMap::new(),
            verified: BTreeMap::new(),
            passing: Passing::default(),
            fresh_until: None,
            last_check: LastCheck::default(),
        }
    }

    /// When, by tokio's clock, the wall-clock time `at` comes.
    fn instant_of(&self, at: SystemTime) -> Instant {
        let now = Instant::now();
        match at.duration_since(self.services.now()) {
            Ok(ahead) => now + ahead,
            Err(_) => now,
        }
    }

    /// Checks `character_ids` against the policy in one batch for the map,
    /// through its cache (ADR 0014). `None` if the cache can't be
    /// opened or saved, or the check took over [`GATE_CHECK_TIMEOUT`].
    pub async fn recheck(&self, character_ids: Vec<u64>) -> Option<Rechecked> {
        let checked = tokio::time::timeout(GATE_CHECK_TIMEOUT, self.check(&character_ids))
            .await
            .ok()?
            .ok()?;
        let next_in = next_recheck_in(&checked, self.services.now(), self.timing());
        Some(Rechecked { checked, next_in })
    }

    /// How often the map re-checks.
    pub fn timing(&self) -> RecheckTiming {
        self.services.recheck_timing()
    }

    /// Checks `character_ids` through the map's cache, without holding it
    /// while ESI is asked.
    pub async fn check(&self, character_ids: &[u64]) -> Result<BTreeMap<u64, Checked>, StoreError> {
        let services = &self.services;
        self.check_with(services.affiliations(), character_ids, services.now())
            .await
    }

    /// [`check`](Self::check), asking `lookup`, at `now`.
    pub async fn check_with(
        &self,
        lookup: &dyn AffiliationLookup,
        character_ids: &[u64],
        now: SystemTime,
    ) -> Result<BTreeMap<u64, Checked>, StoreError> {
        affiliation::check_shared(
            &self.cache,
            &self.map_dir,
            lookup,
            &self.policy,
            character_ids,
            now,
            self.timing(),
        )
        .await
    }

    /// `character_ids`' last checks as the map's cache has them, without
    /// asking ESI; those it has none for are left out.
    pub async fn cached(&self, character_ids: &[u64]) -> BTreeMap<u64, Checked> {
        let mut slot = self.cache.lock().await;
        let Ok(cache) = affiliation::opened(&mut slot, &self.map_dir) else {
            return BTreeMap::new();
        };
        character_ids
            .iter()
            .filter_map(|&id| {
                let affiliation = cache.get(id)?;
                let passes = self
                    .policy
                    .passes(affiliation.corporation_id, affiliation.alliance_id);
                let checked = Checked {
                    verdict: if passes {
                        Verdict::Passes
                    } else {
                        Verdict::NotAllowed
                    },
                    affiliation: Some(affiliation),
                    in_grace: false,
                };
                Some((id, checked))
            })
            .collect()
    }

    /// How long until a check whose entries are fresh until `fresh_until`
    /// is due again.
    pub fn due_in(&self, fresh_until: SystemTime) -> Duration {
        fresh_until
            .duration_since(self.services.now())
            .unwrap_or_default()
            .max(self.timing().at_most_every())
    }
}

/// How soon a re-check runs again when ESI couldn't be reached for one.
pub const RECHECK_RETRY: Duration = Duration::from_secs(5 * 60);

/// The shortest time between two re-checks of a map.
const RECHECK_AT_MOST_EVERY: Duration = Duration::from_secs(60);

/// How long an affiliation answer stays fresh, and so how often a gated
/// map re-checks its characters and its peers' (ADR 0014). The app
/// and the always-on member always use [`Standard`](Self::Standard); only
/// tests ask for [`Every`](Self::Every).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RecheckTiming {
    /// An answer is fresh for [`AFFILIATION_FRESH_FOR`], or until ESI's
    /// `Expires` if later. A re-check that couldn't reach ESI is retried
    /// after [`RECHECK_RETRY`], and re-checks are at least a minute apart.
    #[default]
    Standard,
    /// An answer is fresh for exactly this long, whatever ESI's `Expires`
    /// says, so each re-check asks ESI again; a failed one is retried
    /// after it too.
    Every(Duration),
}

impl RecheckTiming {
    /// How long an answer is fresh when ESI gave no `Expires`, and when a
    /// map's first re-check is due.
    pub(crate) fn fresh_for(self) -> Duration {
        match self {
            Self::Standard => AFFILIATION_FRESH_FOR,
            Self::Every(interval) => interval,
        }
    }

    /// Until when an answer given at `now`, with ESI's `expires`, is fresh.
    pub(crate) fn fresh_until(self, now: SystemTime, expires: Option<SystemTime>) -> SystemTime {
        let fresh_until = now + self.fresh_for();
        match self {
            Self::Standard => expires.map_or(fresh_until, |e| e.max(fresh_until)),
            Self::Every(_) => fresh_until,
        }
    }

    /// How soon a re-check that couldn't reach ESI runs again.
    pub(crate) fn retry(self) -> Duration {
        match self {
            Self::Standard => RECHECK_RETRY,
            Self::Every(interval) => interval,
        }
    }

    /// The shortest time between two re-checks.
    fn at_most_every(self) -> Duration {
        RECHECK_AT_MOST_EVERY.min(self.fresh_for())
    }
}

/// The result of one re-check of a map's characters.
pub(crate) struct Rechecked {
    pub checked: BTreeMap<u64, Checked>,
    /// When the next re-check is due: once the first of these entries goes
    /// stale, or after the retry interval if any couldn't be checked.
    pub next_in: Duration,
}

/// When the next re-check of `checked` (at `now`) is due.
fn next_recheck_in(
    checked: &BTreeMap<u64, Checked>,
    now: SystemTime,
    timing: RecheckTiming,
) -> Duration {
    let unchecked = checked
        .values()
        .any(|c| c.in_grace || c.verdict == Verdict::Unverifiable);
    if unchecked {
        return timing.retry();
    }
    checked
        .values()
        .filter_map(|c| c.affiliation)
        .map(|a| a.fresh_until.duration_since(now).unwrap_or_default())
        .min()
        .unwrap_or(timing.fresh_for())
        .max(timing.at_most_every())
}

/// A peer's gate characters that pass, shared by its session and the
/// map's network task: only their presence is taken (ADR 0014).
pub(crate) type Passing = Arc<std::sync::Mutex<BTreeSet<u64>>>;

/// The gate side of one peer session: the handshake's gate step, which
/// then becomes the session's [`TheirCharacters`] and [`OwnCharacters`]
/// (#193), with the same token check so owners stay pinned. The network
/// task re-checks the passing characters (#194).
pub(crate) struct PeerGate {
    map: MapGate,
    /// Whose signed snapshots it shows, and keeps the peer's.
    member: crate::Member,
    checker: Box<dyn GateTokenCheck>,
    /// This member's characters shown to the peer.
    own: Vec<u64>,
    /// When each of those characters' tokens sent expires (`None`: no
    /// token could be had).
    own_expiry: BTreeMap<u64, Option<SystemTime>>,
    /// The peer's characters whose tokens verified, with their `exp`.
    verified: BTreeMap<u64, SystemTime>,
    /// The peer's characters that pass.
    passing: Passing,
    /// When the first of the passing characters' checks goes stale.
    fresh_until: Option<SystemTime>,
    /// The peer's characters the handshake checked, pass or fail.
    last_check: LastCheck,
}

/// The peer's characters a check looked at, whatever the verdict: what a
/// refused peer is remembered by (ADR 0014).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LastCheck {
    /// Characters whose tokens verified.
    pub characters: Vec<u64>,
    /// Their checks against the policy.
    pub checked: BTreeMap<u64, Checked>,
    /// When the first of their cached checks goes stale, if any was cached.
    pub fresh_until: Option<SystemTime>,
}

impl PeerGate {
    /// The peer's passing characters, shared with the network task.
    pub fn passing(&self) -> Passing {
        self.passing.clone()
    }

    /// The peer's characters the handshake checked.
    pub fn last_check(&self) -> &LastCheck {
        &self.last_check
    }

    /// Tests the peer's passing characters against the ACL in force now,
    /// which may have changed since the handshake checked them (it looks
    /// them up in between): those it no longer admits don't pass, and with
    /// none left the peer is refused, as the handshake would now.
    pub fn retest_acl(&mut self) -> Result<(), GateReason> {
        let mut passing = lock(&self.passing);
        let (listed, unlisted): (BTreeSet<u64>, BTreeSet<u64>) =
            passing.iter().partition(|&&id| self.map.admits(id));
        if unlisted.is_empty() {
            return Ok(());
        }
        let mut checked = std::mem::take(&mut self.last_check.checked);
        checked.extend(unlisted.into_iter().map(|id| (id, not_admitted())));
        self.last_check = LastCheck::of(&checked);
        *passing = listed;
        decide(&[], &checked).map(|_| ())
    }

    /// When the peer's characters are due for a re-check, from the
    /// handshake's check.
    pub fn due_in(&self) -> Duration {
        self.fresh_until
            .map_or(self.map.timing().fresh_for(), |at| self.map.due_in(at))
    }

    async fn own_tokens(&mut self) -> Vec<String> {
        let mut tokens = Vec::new();
        for &id in &self.own {
            let token = sendable(self.map.services.own_token(id).await);
            self.own_expiry
                .insert(id, token.as_ref().map(|t| t.expires_at));
            if let Some(token) = token {
                tokens.push(token.token);
            }
        }
        tokens
    }

    /// The gate side of the session that follows a successful handshake:
    /// the peer's characters, and this member's.
    pub fn into_session(self) -> (TheirCharacters, OwnCharacters) {
        let now = Instant::now();
        let own = self
            .own_expiry
            .iter()
            .map(|(&id, expires)| (id, renewal(&self.map, *expires, now)))
            .collect();
        let lapses = lock(&self.passing)
            .iter()
            .filter_map(|id| {
                let expires = *self.verified.get(id)?;
                Some((*id, self.map.instant_of(expires + GATE_TOKEN_SKEW)))
            })
            .collect();
        let own = OwnCharacters {
            map: self.map.clone(),
            own,
        };
        let theirs = TheirCharacters {
            map: self.map,
            checker: Arc::from(self.checker),
            passing: self.passing,
            lapses,
            retries: BTreeMap::new(),
            forgotten_during_checks: Vec::new(),
        };
        (theirs, own)
    }

    async fn check_tokens(&mut self, tokens: Vec<String>) -> Result<Vec<u64>, GateReason> {
        let mut verified = Vec::new();
        let mut rejected = Vec::new();
        for token in &tokens {
            match self.checker.check(token).await {
                Ok(token) => {
                    self.verified.insert(token.character_id, token.expires_at);
                    verified.push(token.character_id);
                }
                Err(e) => rejected.push(e),
            }
        }
        // Read after the peer's snapshots were merged (`take_snapshots`).
        // A character off the ACL is never looked up (ADR 0018).
        let (listed, unlisted): (Vec<u64>, Vec<u64>) =
            verified.into_iter().partition(|&id| self.map.admits(id));
        let mut checked = if listed.is_empty() {
            BTreeMap::new()
        } else {
            self.map
                .check(&listed)
                .await
                .map_err(|_| GateReason::Unverifiable)?
        };
        checked.extend(unlisted.into_iter().map(|id| (id, not_admitted())));
        self.last_check = LastCheck::of(&checked);
        let verdict = decide(&rejected, &checked);
        if let Ok(passing) = &verdict {
            *lock(&self.passing) = passing.iter().copied().collect();
            self.fresh_until = passing
                .iter()
                .filter_map(|id| checked.get(id)?.affiliation)
                .map(|a| a.fresh_until)
                .min();
        }
        verdict
    }
}

impl LastCheck {
    pub fn of(checked: &BTreeMap<u64, Checked>) -> Self {
        Self {
            characters: checked.keys().copied().collect(),
            checked: checked.clone(),
            fresh_until: checked
                .values()
                .filter_map(|c| c.affiliation)
                .map(|a| a.fresh_until)
                .min(),
        }
    }
}

/// `token`, unless it is too long for a `GateToken` frame
/// ([`MAX_GATE_TOKEN_BYTES`]): then it counts as one that couldn't be had,
/// and is asked for again later. (EVE SSO's tokens are 1–2 KB.)
fn sendable(token: Option<OwnToken>) -> Option<OwnToken> {
    token.filter(|t| t.token.len() <= MAX_GATE_TOKEN_BYTES)
}

/// When to send a fresh token for a character whose last one expires at
/// `expires` (`None`: none could be had).
fn renewal(map: &MapGate, expires: Option<SystemTime>, now: Instant) -> Instant {
    match expires {
        Some(expires) => {
            let renew = map
                .instant_of(expires)
                .checked_sub(GATE_RENEW_BEFORE)
                .unwrap_or(now);
            // A token that is already due again (a clock off, or a cached
            // token handed out twice) isn't asked for in a loop.
            renew.max(now + GATE_RENEW_BEFORE / 2)
        }
        None => now + GATE_TOKEN_RETRY,
    }
}

/// A live session's peer's gate characters in a gated map (ADR 0014),
/// checked with the handshake's token check so owners stay pinned. The
/// passing set is shared with the network task, which re-checks it (#194).
pub(crate) struct TheirCharacters {
    map: MapGate,
    checker: Arc<dyn GateTokenCheck>,
    passing: Passing,
    /// When each passing character's token lapses.
    lapses: BTreeMap<u64, Instant>,
    /// Characters whose first check came out `Unverifiable` (ESI couldn't
    /// be reached), with their last token and when it is checked again.
    retries: BTreeMap<u64, (String, Instant)>,
    /// For each check still running or not applied yet, the characters
    /// switched off since it started.
    forgotten_during_checks: Vec<Weak<ForgottenDuringCheck>>,
}

/// The characters a peer switched off since a check started: the check has
/// no effect on them (#451).
type ForgottenDuringCheck = std::sync::Mutex<BTreeSet<u64>>;

/// What became of a peer's gate characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    /// Which of them pass didn't change.
    None,
    /// Some were added or removed, and some still pass.
    Passing,
    /// The last ones that passed were removed.
    NonePass,
}

impl TheirCharacters {
    /// When a passing character's token next lapses.
    pub fn next_lapse(&self) -> Option<Instant> {
        self.lapses.values().min().copied()
    }

    /// Drops the peer's characters whose tokens lapsed with no
    /// replacement: they fail `BadToken` (ADR 0014).
    /// Returns the lapsed characters too.
    pub fn lapse(&mut self) -> (Change, Vec<u64>) {
        let now = Instant::now();
        let lapsed: Vec<u64> = self
            .lapses
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(id, _)| *id)
            .collect();
        (self.remove(&lapsed), lapsed)
    }

    /// The peer switched `character_id` off. A check of it that has already
    /// started won't have any effect.
    ///
    /// With none passing before either, that is still `NonePass`: a dropped
    /// peer's session needn't wait for its `GateDrop` to be written.
    pub fn forget(&mut self, character_id: u64) -> Change {
        for forgotten in &self.forgotten_during_checks {
            if let Some(forgotten) = forgotten.upgrade() {
                lock(&forgotten).insert(character_id);
            }
        }
        self.retries.remove(&character_id);
        match self.remove(&[character_id]) {
            Change::None if lock(&self.passing).is_empty() => Change::NonePass,
            change => change,
        }
    }

    /// When an `Unverifiable` character is next checked again.
    pub fn next_retry(&self) -> Option<Instant> {
        self.retries.values().map(|(_, at)| *at).min()
    }

    /// The tokens of the `Unverifiable` characters due to be checked again
    /// (through [`check_token`](Self::check_token)).
    pub fn due_retries(&mut self) -> Vec<String> {
        let now = Instant::now();
        let due: Vec<u64> = self
            .retries
            .iter()
            .filter(|(_, (_, at))| *at <= now)
            .map(|(id, _)| *id)
            .collect();
        due.into_iter()
            .filter_map(|id| self.retries.remove(&id))
            .map(|(token, _)| token)
            .collect()
    }

    fn remove(&mut self, characters: &[u64]) -> Change {
        if characters.is_empty() {
            return Change::None;
        }
        let mut passing = lock(&self.passing);
        let mut removed = false;
        for id in characters {
            self.lapses.remove(id);
            removed |= passing.remove(id);
        }
        if !removed {
            // Also if none passed before: the peer was dropped already.
            Change::None
        } else if passing.is_empty() {
            Change::NonePass
        } else {
            Change::Passing
        }
    }

    /// Checks a `GateToken` from the peer, as a future that borrows nothing
    /// from the session, so the session can run it as a task and carry on
    /// meanwhile. Its result goes to [`apply`](Self::apply); `None` if the
    /// token doesn't verify, or the check took over
    /// [`GATE_CHECK_TIMEOUT`].
    ///
    /// A character not passing already is looked up (at once, not at the
    /// next re-check).
    pub fn check_token(
        &mut self,
        token: String,
    ) -> impl std::future::Future<Output = Option<TokenChecked>> + Send + 'static {
        let forgotten = Arc::new(ForgottenDuringCheck::default());
        self.forgotten_during_checks
            .retain(|check| check.strong_count() > 0);
        self.forgotten_during_checks
            .push(Arc::downgrade(&forgotten));
        let checker = self.checker.clone();
        let map = self.map.clone();
        let passing = self.passing.clone();
        let check = async move {
            let verified = checker.check(&token).await.ok()?;
            let id = verified.character_id;
            let lapses = map.instant_of(verified.expires_at + GATE_TOKEN_SKEW);
            let checked = if !map.admits(id) {
                Some(not_admitted())
            } else if lock(&passing).contains(&id) {
                None
            } else {
                Some(*map.check(&[id]).await.ok()?.get(&id)?)
            };
            Some(TokenChecked {
                id,
                token,
                lapses,
                checked,
                forgotten,
            })
        };
        async move {
            tokio::time::timeout(GATE_CHECK_TIMEOUT, check)
                .await
                .ok()
                .flatten()
        }
    }

    /// Applies a checked `GateToken`: renews a passing character's token,
    /// or adds a character just switched on that passes the policy. (A
    /// token that didn't verify changes nothing: the character it was
    /// meant to renew lapses in time.)
    ///
    /// A character whose check is `Unverifiable` is checked again
    /// the retry interval later (see [`due_retries`](Self::due_retries)),
    /// as a re-check would be, not only when its token is renewed.
    ///
    /// The check of a character switched off since it started changes
    /// nothing. Once none of the peer's characters pass, it has been
    /// dropped, so no other passes any more until its session has ended.
    ///
    /// Also returns the check of a character it looked up, to be shown:
    /// pass or fail, but not one that would pass after the drop, or of a
    /// character switched off meanwhile.
    pub fn apply(&mut self, token: TokenChecked) -> (Change, Option<(u64, Checked)>) {
        let TokenChecked {
            id,
            token,
            lapses,
            checked,
            forgotten,
        } = token;
        if lock(&forgotten).contains(&id) {
            return (Change::None, None);
        }
        self.retries.remove(&id);
        let looked_up = checked.map(|c| (id, c));
        if let Some(c) = checked.filter(|c| c.verdict != Verdict::Passes) {
            if c.verdict == Verdict::Unverifiable {
                let at = (Instant::now() + self.map.timing().retry()).min(lapses);
                self.retries.insert(id, (token, at));
            }
            return (Change::None, looked_up);
        }
        let added = {
            let mut passing = lock(&self.passing);
            // A session starts with a passing character: with none left, the
            // peer was dropped.
            if passing.is_empty() {
                return (Change::None, None);
            }
            // The ACL may have changed during the lookup. Tested with
            // `passing` held, so a change after this finds the character
            // there and drops it.
            if !self.map.admits(id) {
                return (Change::None, Some((id, not_admitted())));
            }
            // Still passing, unless a re-check dropped it meanwhile.
            let known = self.lapses.contains_key(&id);
            if known && !passing.contains(&id) {
                return (Change::None, None);
            }
            passing.insert(id)
        };
        self.lapses.insert(id, lapses);
        let change = if added { Change::Passing } else { Change::None };
        (change, looked_up)
    }
}

/// A peer's `GateToken` that verified ([`TheirCharacters::check_token`]).
#[derive(Debug, Clone)]
pub(crate) struct TokenChecked {
    id: u64,
    token: String,
    /// When the token lapses.
    lapses: Instant,
    /// The character's check, if it wasn't passing already.
    checked: Option<Checked>,
    forgotten: Arc<ForgottenDuringCheck>,
}

/// This member's gate characters, as a live session in a gated map shows
/// them to its peer.
pub(crate) struct OwnCharacters {
    map: MapGate,
    /// The characters the peer has been shown, with when each one's token
    /// is next renewed.
    own: BTreeMap<u64, Instant>,
}

/// What this member sends its peer about its own gate characters.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Outgoing {
    /// `GateToken` frames.
    pub tokens: Vec<String>,
    /// `GateForget` frames.
    pub forget: Vec<u64>,
}

impl OwnCharacters {
    /// When this member next renews one of its tokens.
    pub fn next_renewal(&self) -> Option<Instant> {
        self.own.values().min().copied()
    }

    /// Fresh tokens for this member's characters that are due.
    pub async fn renew(&mut self) -> Outgoing {
        let now = Instant::now();
        let due: Vec<u64> = self
            .own
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(id, _)| *id)
            .collect();
        let mut out = Outgoing::default();
        for id in due {
            self.send_token(id, &mut out).await;
        }
        out
    }

    /// This member's gate characters are now `characters`: a token for
    /// each one switched on, and `GateForget` for each one switched off.
    pub async fn switched(&mut self, characters: &[u64]) -> Outgoing {
        let mut out = Outgoing::default();
        let off: Vec<u64> = self
            .own
            .keys()
            .filter(|id| !characters.contains(id))
            .copied()
            .collect();
        for id in off {
            self.own.remove(&id);
            out.forget.push(id);
        }
        for &id in characters {
            if !self.own.contains_key(&id) {
                self.send_token(id, &mut out).await;
            }
        }
        out
    }

    async fn send_token(&mut self, id: u64, out: &mut Outgoing) {
        let services = &self.map.services;
        let token = tokio::time::timeout(GATE_TOKENS_TIMEOUT, services.own_token(id))
            .await
            .ok()
            .flatten();
        let token = sendable(token);
        let expires = token.as_ref().map(|t| t.expires_at);
        self.own
            .insert(id, renewal(&self.map, expires, Instant::now()));
        if let Some(token) = token {
            out.tokens.push(token.token);
        }
    }
}

fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a re-check means for one peer whose passing characters were
/// `passing`: the characters that pass now, or why none do. Characters
/// not in `checked` (switched on since the re-check started) keep passing.
/// With `passing` empty that is `Ok`, and still empty: the peer was dropped
/// or is disconnecting already, so there is nothing to decide.
pub(crate) fn recheck_peer(
    passing: &BTreeSet<u64>,
    checked: &BTreeMap<u64, Checked>,
) -> Result<BTreeSet<u64>, GateReason> {
    let failing: BTreeMap<u64, Checked> = passing
        .iter()
        .filter_map(|id| Some((*id, *checked.get(id)?)))
        .filter(|(_, c)| c.verdict != Verdict::Passes)
        .collect();
    let still: BTreeSet<u64> = passing
        .iter()
        .copied()
        .filter(|id| !failing.contains_key(id))
        .collect();
    if still.is_empty() && !failing.is_empty() {
        Err(decide(&[], &failing).expect_err("none of them pass"))
    } else {
        Ok(still)
    }
}

/// The peer's passing characters, or why none passed (ADR 0014).
/// `rejected` are the tokens that didn't verify; `checked` the verified
/// characters' checks against the policy.
fn decide(
    rejected: &[TokenRejected],
    checked: &BTreeMap<u64, Checked>,
) -> Result<Vec<u64>, GateReason> {
    let passing: Vec<u64> = checked
        .iter()
        .filter(|(_, c)| c.verdict == Verdict::Passes)
        .map(|(id, _)| *id)
        .collect();
    if !passing.is_empty() {
        Ok(passing)
    } else if checked.is_empty() && rejected.iter().all(|r| *r == TokenRejected::Bad) {
        Err(GateReason::BadToken)
    } else if rejected.contains(&TokenRejected::Unreachable)
        || checked.values().any(|c| c.verdict == Verdict::Unverifiable)
    {
        Err(GateReason::Unverifiable)
    } else if checked.values().all(|c| c.verdict == Verdict::NotAdmitted) {
        Err(GateReason::NotAdmitted)
    } else {
        Err(GateReason::NotAllowed)
    }
}

/// The check of a character the map's ACL doesn't admit: it is never
/// looked up (ADR 0018).
pub(crate) fn not_admitted() -> Checked {
    Checked {
        verdict: Verdict::NotAdmitted,
        affiliation: None,
        in_grace: false,
    }
}

impl GateStep for PeerGate {
    fn tokens(&mut self) -> BoxFuture<'_, Vec<String>> {
        Box::pin(async move {
            tokio::time::timeout(GATE_TOKENS_TIMEOUT, self.own_tokens())
                .await
                .unwrap_or_default()
        })
    }

    fn check(&mut self, tokens: Vec<String>) -> BoxFuture<'_, Result<Vec<u64>, GateReason>> {
        Box::pin(async move {
            tokio::time::timeout(GATE_CHECK_TIMEOUT, self.check_tokens(tokens))
                .await
                .unwrap_or(Err(GateReason::Unverifiable))
        })
    }

    fn snapshots(&mut self) -> BoxFuture<'_, Option<RoleSnapshots>> {
        Box::pin(async move { self.member.role_snapshots() })
    }

    /// Before `Accept`, so before the peer is let in; safe, since each
    /// snapshot is checked against the owner key the map was joined with.
    fn take_snapshots(&mut self, theirs: RoleSnapshots) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            // A failed save is put right by the next change.
            let _ = self.member.insert_snapshots(&theirs).await;
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checked(verdict: Verdict) -> Checked {
        Checked {
            verdict,
            affiliation: None,
            in_grace: false,
        }
    }

    #[test]
    fn a_peer_passes_on_any_one_passing_character() {
        let checks = BTreeMap::from([
            (1, checked(Verdict::NotAllowed)),
            (2, checked(Verdict::Passes)),
            (3, checked(Verdict::Unverifiable)),
        ]);
        assert_eq!(decide(&[TokenRejected::Bad], &checks), Ok(vec![2]));
    }

    #[test]
    fn every_token_failing_verification_is_a_bad_token() {
        let none = BTreeMap::new();
        assert_eq!(
            decide(&[TokenRejected::Bad, TokenRejected::Bad], &none),
            Err(GateReason::BadToken)
        );
        // No tokens at all: nothing verified either.
        assert_eq!(decide(&[], &none), Err(GateReason::BadToken));
    }

    #[test]
    fn a_recheck_decides_nothing_for_a_peer_with_no_passing_characters() {
        // Its last one was just switched off, say.
        let none = BTreeSet::new();
        for verdict in [Verdict::Passes, Verdict::NotAllowed] {
            let checks = BTreeMap::from([(1, checked(verdict))]);
            assert_eq!(recheck_peer(&none, &checks), Ok(BTreeSet::new()));
        }
    }

    #[test]
    fn unreachable_esi_or_keys_without_grace_is_unverifiable() {
        let none = BTreeMap::new();
        assert_eq!(
            decide(&[TokenRejected::Bad, TokenRejected::Unreachable], &none),
            Err(GateReason::Unverifiable)
        );
        let checks = BTreeMap::from([
            (1, checked(Verdict::NotAllowed)),
            (2, checked(Verdict::Unverifiable)),
        ]);
        assert_eq!(
            decide(&[TokenRejected::Bad], &checks),
            Err(GateReason::Unverifiable)
        );
    }

    #[test]
    fn characters_that_verify_but_fail_the_policy_are_not_allowed() {
        let checks = BTreeMap::from([(1, checked(Verdict::NotAllowed))]);
        assert_eq!(
            decide(&[TokenRejected::Bad], &checks),
            Err(GateReason::NotAllowed)
        );
    }

    #[test]
    fn characters_all_off_the_acl_are_not_admitted() {
        let checks = BTreeMap::from([(1, not_admitted()), (2, not_admitted())]);
        assert_eq!(decide(&[], &checks), Err(GateReason::NotAdmitted));
    }

    #[test]
    fn a_listed_character_outside_the_policy_is_not_allowed_whatever_else_is_unlisted() {
        let checks = BTreeMap::from([(1, not_admitted()), (2, checked(Verdict::NotAllowed))]);
        assert_eq!(decide(&[], &checks), Err(GateReason::NotAllowed));
    }
}
