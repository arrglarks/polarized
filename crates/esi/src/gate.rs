//! Checking the gate tokens peers show: the access tokens of their
//! characters' scopeless gate logins (spec #185 §2.3, ADR 0014).

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex};

use crate::jwt::{self, GateIdentity, JwtError};
use crate::sso::{self, JwksCache, JwksError, SsoConfig};

/// Checks gate tokens against CCP's JWKS for our client ID. The JWKS is
/// fetched once and kept, and fetched again when a token names a key it
/// doesn't have. Cheap to clone: clones share the JWKS.
#[derive(Debug, Clone)]
pub struct GateVerifier {
    client_id: String,
    jwks: Arc<JwksCache>,
}

impl GateVerifier {
    /// A verifier for the SSO in `config`: its client ID and JWKS URL.
    pub fn new(config: &SsoConfig) -> Self {
        Self {
            client_id: config.client_id.clone(),
            jwks: Arc::new(JwksCache::new(
                sso::http_client(),
                config.jwks_url.clone(),
            )),
        }
    }

    /// A new session's checker, which has seen no owners yet.
    pub fn session(&self) -> GateSession {
        GateSession {
            verifier: self.clone(),
            owners: Mutex::default(),
        }
    }
}

/// Checks the gate tokens of one session with a peer. It remembers each
/// character's `owner` hash from its first token that passed, and refuses a
/// later token with another one: the character changed hands.
#[derive(Debug)]
pub struct GateSession {
    verifier: GateVerifier,
    owners: Mutex<BTreeMap<u64, String>>,
}

/// Why a gate token didn't pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateTokenError {
    /// The token failed a check: `Refuse(Gate(BadToken))`.
    BadToken(JwtError),
    /// CCP's JWKS couldn't be fetched, so the token couldn't be checked. The
    /// handshake counts this as `Unverifiable`, not `BadToken` (spec §4.2).
    Unreachable(String),
}

impl fmt::Display for GateTokenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadToken(e) => write!(f, "bad gate token: {e}"),
            Self::Unreachable(why) => write!(f, "EVE SSO's keys couldn't be fetched: {why}"),
        }
    }
}

impl std::error::Error for GateTokenError {}

impl GateSession {
    /// Checks a gate token: its signature against CCP's JWKS, issuer,
    /// audience (our client ID and `"EVE Online"`), expiry (60 s of skew),
    /// no scopes, and the owner this session saw before for its character.
    pub async fn check(&self, token: &str) -> Result<GateIdentity, GateTokenError> {
        let verifier = &self.verifier;
        let identity = verifier
            .jwks
            .check(|jwks| jwt::verify_gate(token, jwks, &verifier.client_id))
            .await
            .map_err(|e| match e {
                JwksError::Jwt(e) => GateTokenError::BadToken(e),
                JwksError::Fetch(why) => GateTokenError::Unreachable(why),
            })?;
        let mut owners = self.owners.lock().unwrap_or_else(|e| e.into_inner());
        let owner = owners
            .entry(identity.character_id)
            .or_insert_with(|| identity.owner.clone());
        if *owner != identity.owner {
            return Err(GateTokenError::BadToken(JwtError::OwnerChanged));
        }
        Ok(identity)
    }
}
