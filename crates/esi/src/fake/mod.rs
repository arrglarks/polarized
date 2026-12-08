//! Test doubles for EVE SSO (feature `fake`): signed access tokens and a JWKS
//! for them, a fake SSO server with fake browsers, and an in-memory keychain.
//!
//! The keys in this directory are test fixtures made for this crate. They
//! sign nothing outside tests.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::Serialize;

use crate::{Keychain, KeychainError, RefreshToken};

mod esi;
mod server;

pub use esi::{EsiRequest, FakeCharacter};
pub use server::{FakeBrowser, FakeSso, HttpBrowser, esi_config_at, sso_config_at};

/// A browser that refuses to open anything, for tests that never log in.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoBrowser;

impl crate::Browser for NoBrowser {
    fn open(&self, _url: &url::Url) -> Result<(), String> {
        Err("tests don't open a browser".into())
    }
}

/// A refresh token store in memory, standing in for the OS keychain.
#[derive(Debug, Default)]
pub struct MemoryKeychain {
    tokens: Mutex<BTreeMap<u64, RefreshToken>>,
}

impl Keychain for MemoryKeychain {
    fn load(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        Ok(self.lock().get(&character_id).cloned())
    }

    fn save(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        self.lock().insert(character_id, token.clone());
        Ok(())
    }

    fn delete(&self, character_id: u64) -> Result<(), KeychainError> {
        self.lock().remove(&character_id);
        Ok(())
    }
}

impl MemoryKeychain {
    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<u64, RefreshToken>> {
        self.tokens.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A JWKS holding the public half of the key [`Claims::sign`] uses.
pub const JWKS: &str = include_str!("jwks.json");

const SIGNING_KEY: &[u8] = include_bytes!("signing_key.pem");
const OTHER_KEY: &[u8] = include_bytes!("other_key.pem");

/// The key ID [`JWKS`] holds.
pub const KEY_ID: &str = "JWT-Signature-Key";

/// The current time in Unix seconds.
pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is after 1970")
        .as_secs() as i64
}

/// The claims of an EVE SSO access token, shaped like CCP's. Fields are
/// public so tests can spoil one.
#[derive(Debug, Clone, Serialize)]
pub struct Claims {
    #[serde(skip)]
    pub kid: String,
    pub scp: Vec<String>,
    pub jti: String,
    pub sub: String,
    pub azp: String,
    pub tenant: String,
    pub tier: String,
    pub region: String,
    pub aud: Vec<String>,
    pub name: String,
    pub owner: String,
    pub exp: i64,
    pub iat: i64,
    pub iss: String,
}

impl Claims {
    /// A valid token's claims for `character_id`, issued to `client_id` and
    /// expiring in 20 minutes.
    pub fn new(client_id: &str, character_id: u64, name: &str) -> Self {
        let now = now_secs();
        Self {
            kid: KEY_ID.into(),
            scp: crate::SCOPES.iter().map(|s| s.to_string()).collect(),
            jti: format!("jti-{character_id}-{now}"),
            sub: format!("CHARACTER:EVE:{character_id}"),
            azp: client_id.into(),
            tenant: "tranquility".into(),
            tier: "live".into(),
            region: "world".into(),
            aud: vec![client_id.into(), crate::jwt::EVE_AUDIENCE.into()],
            name: name.into(),
            owner: format!("owner-{character_id}"),
            exp: now + 20 * 60,
            iat: now,
            iss: crate::jwt::ISSUERS[0].into(),
        }
    }

    /// The token, signed with the key in [`JWKS`].
    pub fn sign(&self) -> String {
        self.sign_with(SIGNING_KEY)
    }

    /// The token, signed with a key that isn't in [`JWKS`] but under the same
    /// key ID.
    pub fn sign_with_other_key(&self) -> String {
        self.sign_with(OTHER_KEY)
    }

    fn sign_with(&self, pem: &[u8]) -> String {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(self.kid.clone());
        let key = EncodingKey::from_rsa_pem(pem).expect("fixture key parses");
        jsonwebtoken::encode(&header, self, &key).expect("fixture claims sign")
    }
}
