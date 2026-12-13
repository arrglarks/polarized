//! The gate step of a gated map's handshake (spec #185 §4): this member's
//! own gate tokens, and the check of a peer's.
//!
//! The runtime has no ESI or SSO code. The app hands it both as
//! [`GateServices`]: a gate token for each of this member's characters,
//! a [`GateTokenCheck`] per peer session (it remembers each character's
//! owner hash for that session), and the [`AffiliationLookup`].
//!
//! A peer passes when at least one of its characters' tokens verifies and
//! that character passes the access policy, through the map's
//! [`AffiliationCache`]. Characters that fail are left out of the session.
//! When none pass, the peer is refused with a [`GateReason`]:
//! - `BadToken` if every token failed verification;
//! - otherwise `Unverifiable` if any character failed only because ESI or
//!   CCP's keys couldn't be reached and no grace applied;
//! - otherwise `NotAllowed`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::affiliation::{
    AffiliationCache, AffiliationLookup, Checked, LookedUp, LookupUnreachable, SharedCache, Verdict,
};
use polarized_core::AccessPolicy;
use polarized_net::{BoxFuture, GateReason, GateStep};

/// How long checking a peer's tokens may take before the peer counts as
/// `Unverifiable`, well within the handshake's 30 s.
pub const GATE_CHECK_TIMEOUT: Duration = Duration::from_secs(15);

/// How long getting this member's own gate tokens may take.
pub const GATE_TOKENS_TIMEOUT: Duration = Duration::from_secs(10);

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
    /// The character ID of a token that verifies.
    fn check<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<u64, TokenRejected>>;
}

/// What gated maps need from ESI and SSO, which the runtime can't reach
/// itself. The app implements it; [`Installation::open`](crate::Installation::open)
/// uses one that has no tokens and can't check any.
pub trait GateServices: Send + Sync {
    /// A gate token for one of this member's characters, or `None` if it
    /// has no gate login (or one can't be had right now).
    fn own_token(&self, character_id: u64) -> BoxFuture<'_, Option<String>>;

    /// A token check for one peer session.
    fn token_checker(&self) -> Box<dyn GateTokenCheck>;

    /// ESI's `/characters/affiliation`.
    fn affiliations(&self) -> &dyn AffiliationLookup;

    /// The wall-clock time, for the affiliation cache.
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}

/// Gate services for an installation with no ESI: no tokens, and every
/// check fails as unreachable.
pub(crate) struct NoGateServices;

struct Unreachable;

impl GateTokenCheck for Unreachable {
    fn check<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<u64, TokenRejected>> {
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
    fn own_token(&self, _: u64) -> BoxFuture<'_, Option<String>> {
        Box::pin(async { None })
    }

    fn token_checker(&self) -> Box<dyn GateTokenCheck> {
        Box::new(Unreachable)
    }

    fn affiliations(&self) -> &dyn AffiliationLookup {
        &Unreachable
    }
}

/// What a gated map's network side needs for every handshake.
#[derive(Clone)]
pub(crate) struct MapGate {
    pub services: Arc<dyn GateServices>,
    pub policy: AccessPolicy,
    map_dir: Arc<PathBuf>,
    /// The map's affiliation cache, opened on first use (and again after a
    /// failed open), shared with its member.
    cache: SharedCache,
}

impl MapGate {
    pub fn new(
        services: Arc<dyn GateServices>,
        policy: AccessPolicy,
        map_dir: PathBuf,
        cache: SharedCache,
    ) -> Self {
        Self {
            services,
            policy,
            map_dir: Arc::new(map_dir),
            cache,
        }
    }

    /// The gate step for one handshake, showing `characters` (this
    /// member's switched-on characters).
    pub fn peer(&self, characters: Vec<u64>) -> PeerGate {
        PeerGate {
            map: self.clone(),
            checker: self.services.token_checker(),
            characters,
            passing: Vec::new(),
        }
    }
}

/// The gate side of one peer session: the handshake's gate step, and later
/// (#193, #194) the session's renewals and re-checks, with the same token
/// check so owners stay pinned.
pub(crate) struct PeerGate {
    map: MapGate,
    checker: Box<dyn GateTokenCheck>,
    characters: Vec<u64>,
    /// The peer's characters that passed the last check.
    passing: Vec<u64>,
}

impl PeerGate {
    async fn own_tokens(&self) -> Vec<String> {
        let mut tokens = Vec::new();
        for &id in &self.characters {
            if let Some(token) = self.map.services.own_token(id).await {
                tokens.push(token);
            }
        }
        tokens
    }

    async fn check_tokens(&mut self, tokens: Vec<String>) -> Result<Vec<u64>, GateReason> {
        let mut verified = Vec::new();
        let mut rejected = Vec::new();
        for token in &tokens {
            match self.checker.check(token).await {
                Ok(id) => verified.push(id),
                Err(e) => rejected.push(e),
            }
        }
        let checked = if verified.is_empty() {
            BTreeMap::new()
        } else {
            let now = self.map.services.now();
            let mut slot = self.map.cache.lock().await;
            if slot.is_none() {
                let cache = AffiliationCache::open(&self.map.map_dir)
                    .map_err(|_| GateReason::Unverifiable)?;
                *slot = Some(cache);
            }
            let cache = slot.as_mut().expect("opened above");
            cache
                .check(
                    self.map.services.affiliations(),
                    &self.map.policy,
                    &verified,
                    now,
                )
                .await
                .map_err(|_| GateReason::Unverifiable)?
        };
        let verdict = decide(&rejected, &checked);
        if let Ok(passing) = &verdict {
            self.passing.clone_from(passing);
        }
        verdict
    }
}

/// The peer's passing characters, or why none passed (spec #185 §4.2).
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
    } else {
        Err(GateReason::NotAllowed)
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
}
