//! Test doubles for EVE SSO (feature `fake`): signed access tokens and a JWKS
//! for them, a fake SSO server with fake browsers, and in-memory keychains.
//!
//! The keys in this directory are test fixtures made for this crate. They
//! sign nothing outside tests.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::Serialize;

use crate::{Keychain, KeychainError, RefreshToken};

mod esi;
mod public;
mod server;

pub use esi::{EsiRequest, FakeCharacter};
pub use public::{AFFILIATION_CACHE, FakeCategory, PublicRequest};
pub use server::{
    CallbackResponse, FakeBrowser, FakeSso, HttpBrowser, esi_config_at, sso_config_at,
};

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
    /// Keyed by character, and whether it's the gate login's.
    tokens: Mutex<BTreeMap<(u64, bool), RefreshToken>>,
    locked: AtomicBool,
}

impl Keychain for MemoryKeychain {
    fn load(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        self.check()?;
        Ok(self.lock().get(&(character_id, false)).cloned())
    }

    fn save(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        self.lock().insert((character_id, false), token.clone());
        Ok(())
    }

    fn delete(&self, character_id: u64) -> Result<(), KeychainError> {
        self.lock().remove(&(character_id, false));
        Ok(())
    }

    fn load_gate(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        self.check()?;
        Ok(self.lock().get(&(character_id, true)).cloned())
    }

    fn save_gate(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        self.lock().insert((character_id, true), token.clone());
        Ok(())
    }

    fn delete_gate(&self, character_id: u64) -> Result<(), KeychainError> {
        self.lock().remove(&(character_id, true));
        Ok(())
    }
}

impl MemoryKeychain {
    /// While locked, loading fails.
    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    fn check(&self) -> Result<(), KeychainError> {
        if self.locked.load(Ordering::SeqCst) {
            return Err(KeychainError::Locked("a test locked it".into()));
        }
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<(u64, bool), RefreshToken>> {
        self.tokens.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// An in-memory keychain whose `save` blocks, like the OS keychain showing an
/// unlock prompt, until [`answer`](Self::answer) is called. Loads and
/// deletes don't block.
#[derive(Debug, Default)]
pub struct PromptingKeychain {
    tokens: MemoryKeychain,
    prompt: Mutex<Prompt>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct Prompt {
    answered: bool,
    waiting: usize,
    saves: usize,
}

impl PromptingKeychain {
    /// Answers the prompt: blocked saves go ahead, and later ones don't
    /// block.
    pub fn answer(&self) {
        self.lock().answered = true;
        self.changed.notify_all();
    }

    /// Later saves block again, until the next answer.
    pub fn prompt_again(&self) {
        self.lock().answered = false;
    }

    /// How many saves are blocked on the prompt.
    pub fn waiting(&self) -> usize {
        self.lock().waiting
    }

    /// How many saves have finished.
    pub fn saves(&self) -> usize {
        self.lock().saves
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Prompt> {
        self.prompt.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Keychain for PromptingKeychain {
    fn load(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        self.tokens.load(character_id)
    }

    fn save(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        let mut prompt = self.lock();
        prompt.waiting += 1;
        while !prompt.answered {
            prompt = self.changed.wait(prompt).unwrap_or_else(|e| e.into_inner());
        }
        prompt.waiting -= 1;
        let saved = self.tokens.save(character_id, token);
        prompt.saves += 1;
        saved
    }

    fn delete(&self, character_id: u64) -> Result<(), KeychainError> {
        self.tokens.delete(character_id)
    }

    fn load_gate(&self, character_id: u64) -> Result<Option<RefreshToken>, KeychainError> {
        self.tokens.load_gate(character_id)
    }

    /// Doesn't block: only tracking-login saves wait on the prompt.
    fn save_gate(&self, character_id: u64, token: &RefreshToken) -> Result<(), KeychainError> {
        self.tokens.save_gate(character_id, token)
    }

    fn delete_gate(&self, character_id: u64) -> Result<(), KeychainError> {
        self.tokens.delete_gate(character_id)
    }
}

/// The scopes a tracking login asked for before `publicData`: a login made
/// then has no others.
pub const SCOPES_BEFORE_PUBLIC_DATA: [&str; 3] = [
    "esi-location.read_location.v1",
    "esi-location.read_ship_type.v1",
    "esi-location.read_online.v1",
];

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
    /// The scopes: a list, a string for a single one, or left out of a gate
    /// login's token.
    /// Tests may set any JSON here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scp: Option<serde_json::Value>,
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

/// How long a fake access token lives, as EVE SSO's do: 20 minutes.
pub const ACCESS_TOKEN_LIFETIME: u32 = 20 * 60;

impl Claims {
    /// A valid token's claims for `character_id`, issued to `client_id` and
    /// expiring in [`ACCESS_TOKEN_LIFETIME`].
    pub fn new(client_id: &str, character_id: u64, name: &str) -> Self {
        let now = now_secs();
        Self {
            kid: KEY_ID.into(),
            scp: Some(crate::SCOPES.as_slice().into()),
            jti: format!("jti-{character_id}-{now}"),
            sub: format!("CHARACTER:EVE:{character_id}"),
            azp: client_id.into(),
            tenant: "tranquility".into(),
            tier: "live".into(),
            region: "world".into(),
            aud: vec![client_id.into(), crate::jwt::EVE_AUDIENCE.into()],
            name: name.into(),
            owner: format!("owner-{character_id}"),
            exp: now + i64::from(ACCESS_TOKEN_LIFETIME),
            iat: now,
            iss: crate::jwt::ISSUERS[0].into(),
        }
    }

    /// A valid gate token's claims: as [`new`](Self::new), with no `scp`.
    pub fn gate(client_id: &str, character_id: u64, name: &str) -> Self {
        Self {
            scp: None,
            ..Self::new(client_id, character_id, name)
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
