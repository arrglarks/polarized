//! Polarized ESI: logging EVE characters in through EVE SSO, and polling
//! their location, online status and ship. Free of Tauri, so tests drive it
//! directly.
//!
//! # Use
//!
//! [`Characters`] is the installation's set of characters. Build it with an
//! [`SsoConfig`], a [`Keychain`] ([`OsKeychain`] in the app) and a [`Browser`]
//! ([`SystemBrowser`] in the app), plus the characters listed in installation
//! data. Then:
//!
//! - [`Characters::login`] opens EVE SSO in the browser, waits for the
//!   redirect to `http://localhost:52746/callback`, and stores the refresh
//!   token in the keychain. The caller adds the character (ID and name) to
//!   installation data. [`Characters::login_phase`] says whether it is
//!   waiting for the browser or for the keychain (which may be showing a
//!   prompt), and [`Characters::cancel_login`] abandons it.
//! - [`Characters::gate_token`] hands out access tokens for showing to
//!   peers, which grant nothing: the tracking login's, narrowed to
//!   `publicData`, refreshed without the browser. [`Characters::can_prove`]
//!   says whether a character has a login that gives them, and
//!   [`GateVerifier`] checks the ones peers show (ADR 0014).
//! - [`Characters::add_gate_login`] logs in a **gate login**, for whichever
//!   character the user picks, on a box with no browser (the always-on
//!   member, ADR 0001): the same flow with `scope` left out, stored in its
//!   own keychain entry. The browser only shows the URL, and the login
//!   completes from the loopback listener or from the redirect URL pasted
//!   back, whichever comes first. A character that has a gate login, also
//!   one made in an earlier version of the app, gets its gate tokens from it.
//! - [`Characters::logout`] deletes the keychain entries, the gate login's
//!   too.
//! - [`Characters::check_all`] refreshes every character's token at start-up,
//!   which sets each status: `Ok`, or `TokenExpired` when the token is gone,
//!   expired or revoked, or `EsiError { since, retry_at }` when SSO can't be
//!   reached.
//! - [`Characters::access_token`] hands out a verified access token, refreshed
//!   when needed, for ESI calls.
//! - [`Poller::poll`] asks ESI what is due for every character, reports the
//!   [`Jump`]s it saw, and sets `Offline` or `EsiError { since, retry_at }`.
//!   See the [`Poller`] docs for the rate limits, cache times and intervals.
//! - [`Poller::affiliations`], [`Poller::names`] and [`Poller::resolve_name`]
//!   ask ESI's public routes (no token) for characters' corporations and
//!   alliances and for corporation and alliance names, with the same user
//!   agent, compatibility date and error-limit pause as polling.
//!
//! # SSO
//!
//! EVE SSO v2, authorization code with PKCE (`S256`) and no client secret, in
//! the system browser (never a webview). The loopback listener binds port
//! [`CALLBACK_PORT`] on localhost; CCP allows one callback URL, so there's no
//! fallback port, and a busy port is [`LoginError::PortInUse`]. Access tokens
//! are JWTs verified against CCP's JWKS: signature, issuer, audience (our
//! client ID and `"EVE Online"`) and expiry.
//!
//! # Client ID
//!
//! The client ID comes from [`SsoConfig::from_env`]: the
//! `POLARIZED_SSO_CLIENT_ID` environment variable when the app runs, else the
//! same variable when it was built, else [`REGISTERED_CLIENT_ID`]. A different
//! client ID must be registered with the callback
//! `http://localhost:52746/callback` and the scopes in [`SCOPES`]: the three
//! location scopes and `publicData`.
//!
//! # Secrets
//!
//! Tracking logins' refresh tokens are kept in the OS keychain and only
//! there (spec #35, security invariant 3). On an always-on member (ADR
//! 0001), which has no tracking logins, gate logins' refresh tokens are
//! kept in a file with mode 0600 instead ([`FileKeychain`]).
//! [`RefreshToken`] and [`AccessToken`] have no `Display` or `Serialize`,
//! and their `Debug` hides the secret.

mod callback;
mod characters;
#[cfg(unix)]
mod file_keychain;
mod gate;
mod http;
pub mod jwt;
mod keychain;
pub mod pkce;
mod poll;
mod sso;
mod token;

#[cfg(feature = "fake")]
pub mod fake;

pub use characters::{CharacterState, CharacterStatus, Characters, LoginPhase, TokenError};
#[cfg(unix)]
pub use file_keychain::FileKeychain;
pub use gate::{GateSession, GateTokenError, GateVerifier};
pub use keychain::{Keychain, KeychainError, OsKeychain};
pub use poll::{
    Affiliation, Affiliations, COMPATIBILITY_DATE, DEFAULT_RETRY, DOCKED_LOCATION_INTERVAL,
    ERROR_LIMIT_FLOOR, Entity, EntityKind, EsiConfig, Jump, LOCATION_INTERVAL, LocationAnswer,
    MAX_AFFILIATION_IDS, ONLINE_INTERVAL, Polled, Poller, Presence, PublicEsiError, SHIP_INTERVAL,
    ShipAnswer,
};
pub use sso::{
    Browser, CALLBACK_PORT, CLIENT_ID_ENV, LOGIN_TIMEOUT, LoginError, REGISTERED_CLIENT_ID,
    RefreshError, Session, Sso, SsoConfig, SystemBrowser,
};
pub use token::{AccessToken, RefreshToken};

/// The scopes a tracking login asks for: where a character is, in what ship,
/// and whether it's online, and `publicData`, which grants nothing. Its
/// tokens can be narrowed to that one, for showing to peers (ADR 0014).
/// Logins made before `publicData` was asked for don't have it. They need
/// not be made again to be tracked, only for gated maps.
pub const SCOPES: [&str; 4] = [
    "esi-location.read_location.v1",
    "esi-location.read_ship_type.v1",
    "esi-location.read_online.v1",
    jwt::PUBLIC_DATA,
];

/// An HTTP client with Polarized's [`USER_AGENT`] that gives up on a request
/// after `timeout`: the setup every request to CCP uses, and EVE-Scout's
/// and zKillboard's feeds too (`polarized-eve-scout`,
/// `polarized-zkillboard`).
pub fn http_client(timeout: std::time::Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(timeout)
        .build()
        .expect("the HTTP client builds")
}

/// Sent with every request to CCP. It names the project, never the user.
pub const USER_AGENT: &str = concat!(
    "Polarized/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/arrglarks/polarized)"
);
