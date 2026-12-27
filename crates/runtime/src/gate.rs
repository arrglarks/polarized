//! The gate of a gated map (ADR 0014): this member's own gate
//! tokens, and the check of a peer's, at the handshake and during the
//! session.
//!
//! The runtime has no ESI or SSO code. The app hands it both as
//! [`GateServices`]: a gate token for each of this member's characters,
//! whether one has a login that gives them, a [`GateTokenCheck`] per peer
//! session (it remembers each character's owner hash for that session), and
//! the [`AffiliationLookup`].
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
//!
//! This module checks a peer's tokens and looks its characters up; what
//! the results mean for the peer is decided in
//! [`peer_characters`](crate::peer_characters).

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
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
use crate::peer_characters::{Lookup, PeerCharacters, Token, TokenChecked, not_admitted};

/// How long checking a peer's tokens may take before the peer counts as
/// `Unverifiable`, well within the handshake's 30 s.
pub(crate) const GATE_CHECK_TIMEOUT: Duration = Duration::from_secs(15);

/// How many of a peer's gate tokens a session checks at once: for each
/// character, its current token, and an older one from before the peer
/// switched it off and on again, or before it was taken out, whose check
/// still runs (#451, #463).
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
/// get (no login that gives one, or SSO unreachable).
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

/// The characters' logins couldn't be read, such as from a locked keychain. Says
/// why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginsUnreadable(pub String);

impl fmt::Display for LoginsUnreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LoginsUnreadable {}

/// What gated maps need from ESI and SSO, which the runtime can't reach
/// itself. The app implements it; [`Installation::open`](crate::Installation::open)
/// uses one that has no tokens and can't check any.
pub trait GateServices: Send + Sync {
    /// A gate token for one of this member's characters, or `None` if it
    /// has no login that gives one, or one can't be had right now. Asked for again
    /// [`GATE_RENEW_BEFORE`] the last one's `expires_at`, so it must then
    /// hand out a new one.
    fn own_token(&self, character_id: u64) -> BoxFuture<'_, Option<OwnToken>>;

    /// Whether one of this member's characters has a login that gives gate
    /// tokens. While EVE SSO can't be reached, one that may have such a login
    /// counts as having it, though [`own_token`](Self::own_token) gets none.
    fn can_prove(&self, character_id: u64) -> BoxFuture<'_, Result<bool, LoginsUnreadable>>;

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

    fn can_prove(&self, _: u64) -> BoxFuture<'_, Result<bool, LoginsUnreadable>> {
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
            theirs: self.peer_characters(),
            fresh_until: None,
        }
    }

    /// What is known of a new peer's characters: nothing yet.
    fn peer_characters(&self) -> PeerCharacters {
        let map = self.clone();
        PeerCharacters::new(move |id| map.admits(id), self.timing().retry())
    }

    /// When, by tokio's clock, the wall-clock time `at` comes.
    fn instant_of(&self, at: SystemTime) -> Instant {
        let now = Instant::now();
        match at.duration_since(self.services.now()) {
            Ok(ahead) => now + ahead,
            Err(_) => now,
        }
    }

    /// When a peer's `token` lapses.
    fn lapse_of(&self, token: &VerifiedToken) -> Instant {
        self.instant_of(token.expires_at + GATE_TOKEN_SKEW)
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

/// The gate side of one peer session: the handshake's gate step, which
/// then becomes the session's [`TheirTokens`] and [`OwnCharacters`]
/// (#193), with the same token check so owners stay pinned.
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
    /// The peer's characters.
    theirs: PeerCharacters,
    /// When the first of the passing characters' checks goes stale.
    fresh_until: Option<SystemTime>,
}

impl PeerGate {
    /// What is known of the peer's characters.
    pub fn theirs(&self) -> &PeerCharacters {
        &self.theirs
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
    /// the check of the peer's tokens, and this member's characters.
    pub fn into_session(self) -> (TheirTokens, OwnCharacters) {
        let now = Instant::now();
        let own = self
            .own_expiry
            .iter()
            .map(|(&id, expires)| (id, renewal(&self.map, *expires, now)))
            .collect();
        let own = OwnCharacters {
            map: self.map.clone(),
            own,
        };
        let theirs = TheirTokens {
            map: self.map,
            checker: Arc::from(self.checker),
            characters: self.theirs,
        };
        (theirs, own)
    }

    async fn check_tokens(&mut self, tokens: Vec<String>) -> Result<Vec<u64>, GateReason> {
        let mut verified = BTreeMap::new();
        let mut rejected = Vec::new();
        for token in tokens {
            match self.checker.check(&token).await {
                Ok(checked) => {
                    let lapses = self.map.lapse_of(&checked);
                    verified.insert(checked.character_id, Token { token, lapses });
                }
                Err(e) => rejected.push(e),
            }
        }
        // Read after the peer's snapshots were merged (`take_snapshots`).
        // A character off the ACL is never looked up (ADR 0018).
        let listed: Vec<u64> = verified
            .keys()
            .copied()
            .filter(|&id| self.theirs.lookup(id) == Lookup::Needed)
            .collect();
        let looked_up = if listed.is_empty() {
            BTreeMap::new()
        } else {
            self.map
                .check(&listed)
                .await
                .map_err(|_| GateReason::Unverifiable)?
        };
        let passing = self.theirs.handshake(&rejected, verified, &looked_up)?;
        self.fresh_until = passing
            .iter()
            .filter_map(|id| looked_up.get(id)?.affiliation)
            .map(|a| a.fresh_until)
            .min();
        Ok(passing)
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

/// The check of a live session's peer's gate tokens in a gated map
/// (ADR 0014): the handshake's, so owners stay pinned.
pub(crate) struct TheirTokens {
    map: MapGate,
    checker: Arc<dyn GateTokenCheck>,
    /// The characters they are for.
    pub characters: PeerCharacters,
}

impl TheirTokens {
    /// Checks a `GateToken` from the peer, as a future that borrows nothing
    /// from the session, so the session can run it as a task and carry on
    /// meanwhile. Its result goes to
    /// [`token_checked`](PeerCharacters::token_checked); `None` if the
    /// token doesn't verify (the character it was meant to renew lapses in
    /// time), or the check took over [`GATE_CHECK_TIMEOUT`].
    ///
    /// A character not passing already is looked up (at once, not at the
    /// next re-check).
    pub fn check(
        &self,
        token: String,
    ) -> impl std::future::Future<Output = Option<TokenChecked>> + Send + 'static {
        let started = self.characters.check_started();
        let checker = self.checker.clone();
        let map = self.map.clone();
        let characters = self.characters.clone();
        let check = async move {
            let verified = checker.check(&token).await.ok()?;
            let id = verified.character_id;
            let lapses = map.lapse_of(&verified);
            let check = match characters.lookup(id) {
                Lookup::Needed => Some(*map.check(&[id]).await.ok()?.get(&id)?),
                Lookup::Passing => None,
                Lookup::NotAdmitted => Some(not_admitted()),
            };
            Some(TokenChecked {
                id,
                token: Token { token, lapses },
                check,
                started,
            })
        };
        async move {
            tokio::time::timeout(GATE_CHECK_TIMEOUT, check)
                .await
                .ok()
                .flatten()
        }
    }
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
