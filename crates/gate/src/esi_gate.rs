//! The runtime's [`GateServices`] over ESI and EVE SSO: what a gated map's
//! handshake needs (ADR 0014).
//!
//! - Own tokens come from each character's gate login
//!   ([`Characters::gate_token`]), refreshed without the browser.
//! - Peers' tokens are checked by a [`GateVerifier`] against CCP's keys, one
//!   [`GateSession`] per peer session so owner hashes stay pinned.
//! - Affiliations come from ESI's `/characters/affiliation` through the
//!   [`Poller`]'s client ([`EsiAffiliations`]), over the clear net.
//!
//! The installation is opened before [`Characters`] can be built (its list
//! comes from installation data), so the characters are handed over once
//! they exist. Until then no character has a token.

use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_esi::{Characters, GateSession, GateTokenError, GateVerifier, Poller};
use polarized_runtime::{
    AffiliationLookup, BoxFuture, GateServices, GateTokenCheck, OwnToken, RecheckTiming,
    TokenRejected, VerifiedToken,
};

use crate::EsiAffiliations;

/// Gate services over ESI and EVE SSO. See the module docs.
pub struct EsiGate {
    /// The installation's characters, set once they can be built.
    pub characters: Arc<OnceLock<Arc<Characters>>>,
    pub verifier: GateVerifier,
    pub affiliations: EsiAffiliations<Arc<Poller>>,
    /// Always [`RecheckTiming::Standard`], except in end-to-end tests.
    pub recheck: RecheckTiming,
}

impl GateServices for EsiGate {
    fn own_token(&self, character_id: u64) -> BoxFuture<'_, Option<OwnToken>> {
        Box::pin(async move {
            let characters = self.characters.get()?;
            // No gate login, or it can't be refreshed now: no token.
            let (token, expires_at) = characters.gate_token_expiring(character_id).await.ok()?;
            Some(OwnToken {
                token: token.secret().to_owned(),
                expires_at: unix(expires_at),
            })
        })
    }

    fn token_checker(&self) -> Box<dyn GateTokenCheck> {
        Box::new(SessionCheck(self.verifier.session()))
    }

    fn affiliations(&self) -> &dyn AffiliationLookup {
        &self.affiliations
    }

    fn recheck_timing(&self) -> RecheckTiming {
        self.recheck
    }
}

/// One peer session's token check.
struct SessionCheck(GateSession);

impl GateTokenCheck for SessionCheck {
    fn check<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<VerifiedToken, TokenRejected>> {
        Box::pin(async move {
            match self.0.check(token).await {
                Ok(identity) => Ok(VerifiedToken {
                    character_id: identity.character_id,
                    expires_at: unix(identity.expires_at),
                }),
                Err(GateTokenError::BadToken(_)) => Err(TokenRejected::Bad),
                Err(GateTokenError::Unreachable(_)) => Err(TokenRejected::Unreachable),
            }
        })
    }
}

/// Unix seconds as a wall-clock time.
fn unix(secs: i64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs.max(0).unsigned_abs())
}
