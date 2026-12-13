//! The runtime's [`GateServices`] over ESI and EVE SSO: what a gated map's
//! handshake needs (ADR 0014, spec #185 §4).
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

use polarized_esi::{Characters, GateSession, GateTokenError, GateVerifier, Poller};
use polarized_runtime::{
    AffiliationLookup, BoxFuture, GateServices, GateTokenCheck, TokenRejected,
};

use crate::affiliation::EsiAffiliations;

/// The app's gate services. See the module docs.
pub(crate) struct AppGate {
    pub characters: Arc<OnceLock<Arc<Characters>>>,
    pub verifier: GateVerifier,
    pub affiliations: EsiAffiliations<Arc<Poller>>,
}

impl GateServices for AppGate {
    fn own_token(&self, character_id: u64) -> BoxFuture<'_, Option<String>> {
        Box::pin(async move {
            let characters = self.characters.get()?;
            // No gate login, or it can't be refreshed now: no token.
            let token = characters.gate_token(character_id).await.ok()?;
            Some(token.secret().to_owned())
        })
    }

    fn token_checker(&self) -> Box<dyn GateTokenCheck> {
        Box::new(SessionCheck(self.verifier.session()))
    }

    fn affiliations(&self) -> &dyn AffiliationLookup {
        &self.affiliations
    }
}

/// One peer session's token check.
struct SessionCheck(GateSession);

impl GateTokenCheck for SessionCheck {
    fn check<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Result<u64, TokenRejected>> {
        Box::pin(async move {
            match self.0.check(token).await {
                Ok(identity) => Ok(identity.character_id),
                Err(GateTokenError::BadToken(_)) => Err(TokenRejected::Bad),
                Err(GateTokenError::Unreachable(_)) => Err(TokenRejected::Unreachable),
            }
        })
    }
}
