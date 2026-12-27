//! The runtime's [`GateServices`] over ESI and EVE SSO: what a gated map's
//! handshake needs (ADR 0014).
//!
//! - Own tokens come from each character's login ([`Characters::gate_token`]:
//!   its tracking login, or its gate login if it has one), refreshed without
//!   the browser.
//! - Peers' tokens are checked by a [`GateVerifier`] against CCP's keys, one
//!   [`GateSession`] per peer session so owner hashes stay pinned.
//! - Affiliations come from ESI's `/characters/affiliation` through the
//!   [`Poller`]'s client ([`EsiAffiliations`]), over the clear net.
//!
//! The installation is opened before [`Characters`] can be built (its list
//! comes from installation data), so the characters are handed over once
//! they exist. A token asked for before then waits for them (the runtime
//! bounds how long), since a member's network starts as the installation
//! opens and may reach a peer first.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_esi::{
    Browser, Characters, GateSession, GateTokenError, GateVerifier, Keychain, Poller, SsoConfig,
};
use polarized_runtime::{
    AffiliationLookup, BoxFuture, GateLoginsUnreadable, GateServices, GateTokenCheck, Installation,
    OwnToken, RecheckTiming, TokenRejected, VerifiedToken,
};

use tokio::sync::watch;

use crate::EsiAffiliations;

/// Gate services over ESI and EVE SSO. See the module docs.
pub struct EsiGate {
    /// The installation's characters, set once they can be built.
    characters: watch::Receiver<Option<Arc<Characters>>>,
    verifier: GateVerifier,
    affiliations: EsiAffiliations<Arc<Poller>>,
    recheck: RecheckTiming,
}

impl EsiGate {
    /// Gate services checking peers' tokens against `sso`'s keys and
    /// looking affiliations up through `poller`, re-checking as `recheck`
    /// says (always [`RecheckTiming::Standard`], except in tests); and the
    /// slot the installation's characters go in once it is
    /// open with them ([`CharactersSlot::fill`]).
    pub fn new(
        sso: &SsoConfig,
        poller: Arc<Poller>,
        recheck: RecheckTiming,
    ) -> (Self, CharactersSlot) {
        let (slot, characters) = watch::channel(None);
        let gate = Self {
            characters,
            verifier: GateVerifier::new(sso),
            affiliations: EsiAffiliations(poller),
            recheck,
        };
        (gate, CharactersSlot(slot))
    }
}

/// Where an [`EsiGate`]'s characters go, once the installation it was
/// opened with can list them.
pub struct CharactersSlot(watch::Sender<Option<Arc<Characters>>>);

impl CharactersSlot {
    /// Hands `characters`, built without an installation, to the gate
    /// services: for checks made before one is opened.
    pub fn fill_with(self, characters: Arc<Characters>) {
        self.0.send_replace(Some(characters));
    }

    /// Builds the characters `installation` lists, their logins in
    /// `keychain` and logging in through `browser`, and hands them to the
    /// gate services. Returns them, for the caller to log in, out and list.
    pub fn fill(
        self,
        sso: SsoConfig,
        keychain: Arc<dyn Keychain>,
        browser: Arc<dyn Browser>,
        installation: &Installation,
    ) -> Arc<Characters> {
        let characters = Arc::new(Characters::new(
            sso,
            keychain,
            browser,
            installation
                .characters()
                .into_iter()
                .map(|c| (c.id, c.name)),
        ));
        self.fill_with(characters.clone());
        characters
    }
}

impl EsiGate {
    /// The characters, once they are handed over; `None` if the slot was
    /// dropped, so they never are.
    async fn characters(&self) -> Option<Arc<Characters>> {
        let mut slot = self.characters.clone();
        let characters = slot.wait_for(Option::is_some).await.ok()?;
        characters.clone()
    }
}

impl GateServices for EsiGate {
    fn own_token(&self, character_id: u64) -> BoxFuture<'_, Option<OwnToken>> {
        Box::pin(async move {
            let characters = self.characters().await?;
            // No login that gives one, or it can't be refreshed now: no token.
            let (token, expires_at) = characters.gate_token_expiring(character_id).await.ok()?;
            Some(OwnToken {
                token: token.secret().to_owned(),
                expires_at: unix(expires_at),
            })
        })
    }

    fn can_prove(&self, character_id: u64) -> BoxFuture<'_, Result<bool, GateLoginsUnreadable>> {
        Box::pin(async move {
            let Some(characters) = self.characters().await else {
                return Ok(false);
            };
            characters
                .can_prove(character_id)
                .await
                .map_err(|e| GateLoginsUnreadable(e.to_string()))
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
