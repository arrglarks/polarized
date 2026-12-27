//! EVE SSO v2: authorization code with PKCE, no client secret.

use std::fmt;
use std::io;
use std::time::Duration;

use serde::Deserialize;
use url::Url;

use crate::callback;
use crate::jwt::{self, Jwks, JwtError, PUBLIC_DATA, VerifiedToken};
use crate::pkce::{self, Pkce};
use crate::token::{AccessToken, RefreshToken};
use crate::{KeychainError, SCOPES};

/// The client ID Polarized is registered under with CCP (issue #37).
pub const REGISTERED_CLIENT_ID: &str = "85db2b584978459c83dfb49367eb72cc";

/// The registered callback is `http://localhost:52746/callback`. CCP allows
/// only one callback URL per application, so there's no fallback port.
pub const CALLBACK_PORT: u16 = 52746;

/// The environment variable that overrides the client ID, read at run time
/// first and then at build time.
pub const CLIENT_ID_ENV: &str = "POLARIZED_SSO_CLIENT_ID";

/// How long a login waits for the browser to come back.
pub const LOGIN_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// Where EVE SSO is and who we are to it.
#[derive(Debug, Clone)]
pub struct SsoConfig {
    pub client_id: String,
    /// The loopback port the redirect comes back to. `0` picks a free port,
    /// which only a fake SSO accepts.
    pub callback_port: u16,
    pub authorize_url: Url,
    pub token_url: Url,
    pub jwks_url: Url,
    pub login_timeout: Duration,
}

impl SsoConfig {
    /// The real EVE SSO, for `client_id`.
    pub fn eve(client_id: impl Into<String>) -> Self {
        let url = |s: &str| Url::parse(s).expect("a valid built-in URL");
        Self {
            client_id: client_id.into(),
            callback_port: CALLBACK_PORT,
            authorize_url: url("https://login.eveonline.com/v2/oauth/authorize"),
            token_url: url("https://login.eveonline.com/v2/oauth/token"),
            jwks_url: url("https://login.eveonline.com/oauth/jwks"),
            login_timeout: LOGIN_TIMEOUT,
        }
    }

    /// The real EVE SSO, with the client ID from `POLARIZED_SSO_CLIENT_ID` at
    /// run time, else at build time, else [`REGISTERED_CLIENT_ID`].
    pub fn from_env() -> Self {
        let client_id = std::env::var(CLIENT_ID_ENV)
            .ok()
            .or_else(|| option_env!("POLARIZED_SSO_CLIENT_ID").map(str::to_string))
            .filter(|id| !id.trim().is_empty())
            .unwrap_or_else(|| REGISTERED_CLIENT_ID.to_string());
        Self::eve(client_id.trim())
    }
}

/// Opens a URL in the user's browser.
pub trait Browser: Send + Sync + 'static {
    fn open(&self, url: &Url) -> Result<(), String>;
}

/// The system's default browser. Never a webview.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemBrowser;

impl Browser for SystemBrowser {
    fn open(&self, url: &Url) -> Result<(), String> {
        opener::open_browser(url.as_str()).map_err(|e| e.to_string())
    }
}

/// A successful login or refresh: who, and their fresh tokens.
#[derive(Debug, Clone)]
pub struct Session {
    pub character_id: u64,
    pub name: String,
    pub access_token: AccessToken,
    /// Unix seconds.
    pub expires_at: i64,
    /// Whether the access token carries [`PUBLIC_DATA`]. A tracking login's
    /// carries every scope of the login, so then the login can be narrowed
    /// ([`Sso::narrow`]).
    pub has_public_data: bool,
    pub refresh_token: RefreshToken,
}

/// Why a login failed.
#[derive(Debug)]
pub enum LoginError {
    /// Another program holds the callback port.
    PortInUse {
        port: u16,
    },
    Listen(io::Error),
    /// The browser couldn't be opened.
    Browser(String),
    TimedOut,
    /// The login was cancelled, or a newer one replaced it.
    Cancelled,
    /// The login timed out, and the only callbacks that came were from an
    /// older login (their `state` wasn't the one this login sent).
    StateMismatch,
    /// EVE SSO said no, for example because the user declined.
    Denied(String),
    /// The token request failed.
    Token(String),
    Jwt(JwtError),
    /// The refresh token couldn't be stored, so the character wasn't logged
    /// in.
    Keychain(KeychainError),
    /// The redirect URL pasted back was from another login: its `state`
    /// wasn't the one this login sent.
    PastedStateMismatch,
    /// What was pasted back isn't a redirect URL from EVE SSO.
    NotARedirect,
}

impl fmt::Display for LoginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PortInUse { port } => write!(
                f,
                "port {port} is in use by another program, so the EVE login can't come back to \
                 Polarized; close that program and try again"
            ),
            Self::Listen(e) => write!(f, "the login can't listen for the browser: {e}"),
            Self::Browser(e) => write!(f, "the browser couldn't be opened: {e}"),
            Self::TimedOut => f.write_str("the login timed out waiting for the browser"),
            Self::Cancelled => f.write_str("the login was cancelled"),
            Self::StateMismatch => f.write_str(
                "the login timed out; the browser only came back from an older login, so \
                     close old EVE login tabs and try again",
            ),
            Self::Denied(why) => write!(f, "EVE SSO refused the login: {why}"),
            Self::Token(why) => write!(f, "EVE SSO didn't issue tokens: {why}"),
            Self::Jwt(e) => e.fmt(f),
            Self::PastedStateMismatch => f.write_str(
                "the pasted URL is from another login (its state doesn't match this one's); \
                 log in again and paste the URL this login's tab was sent to",
            ),
            Self::NotARedirect => f.write_str(
                "that isn't the URL EVE SSO sent the browser to; paste the whole address \
                 from the tab that failed to load, starting with http://localhost",
            ),
            Self::Keychain(e) => {
                let next = match e {
                    KeychainError::Unavailable(_) | KeychainError::Locked(_) => {
                        ", then log in again"
                    }
                    KeychainError::Failed(_) | KeychainError::File(_) => {
                        "; fix that, then log in again"
                    }
                };
                write!(
                    f,
                    "the character wasn't logged in, because its login couldn't be saved: \
                     {e}{next}"
                )
            }
        }
    }
}

impl std::error::Error for LoginError {}

/// Why a refresh failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshError {
    /// The refresh token was revoked or has expired: log in again.
    Revoked,
    /// Anything else, such as SSO being down. Try again after `retry_after`.
    Failed {
        reason: String,
        retry_after: Duration,
    },
    /// EVE SSO answered, but with an access token that can't be used, so it
    /// is dropped. The refresh token from the same answer replaces the old
    /// one, which may no longer work.
    Unusable {
        reason: JwtError,
        refresh_token: RefreshToken,
    },
}

impl fmt::Display for RefreshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Revoked => f.write_str("the login has expired or was revoked"),
            Self::Failed { reason, .. } => write!(f, "EVE SSO refresh failed: {reason}"),
            Self::Unusable { reason, .. } => reason.fmt(f),
        }
    }
}

impl std::error::Error for RefreshError {}

/// How long to wait after a failed refresh that gave no `Retry-After`.
pub(crate) const DEFAULT_RETRY: Duration = Duration::from_secs(60);

/// An EVE SSO client.
#[derive(Debug)]
pub struct Sso {
    config: SsoConfig,
    http: reqwest::Client,
    jwks: JwksCache,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
}

#[derive(Deserialize)]
struct ErrorResponse {
    error: String,
}

enum TokenRequestError {
    Rejected { status: u16, error: Option<String> },
    Failed(String, Option<Duration>),
}

impl Sso {
    pub fn new(config: SsoConfig) -> Self {
        let http = http_client();
        let jwks = JwksCache::new(http.clone(), config.jwks_url.clone());
        Self { config, http, jwks }
    }

    pub fn config(&self) -> &SsoConfig {
        &self.config
    }

    /// Logs a character in: opens `browser` at EVE SSO, waits for the
    /// redirect to the loopback callback, exchanges the code (with the PKCE
    /// verifier) for tokens and verifies the access token.
    pub async fn login(&self, browser: &dyn Browser) -> Result<Session, LoginError> {
        self.login_as(browser, Token::Tracking, None).await
    }

    /// Logs a character's gate login in: as [`login`](Self::login), but with
    /// `scope` left out, so its access tokens grant nothing and carry no
    /// `scp` (ADR 0014). It is for a box with no browser of its
    /// own (the always-on member, ADR 0001). `browser` shows the URL to the
    /// user, who opens it elsewhere. The login completes with whichever
    /// comes first: the redirect reaching the loopback listener (through
    /// `ssh -L 52746:localhost:52746`, say), or the redirect URL from
    /// `pasted`, as the user's browser failed to load it. Both check
    /// `state` and use the PKCE verifier; a pasted URL from another login
    /// is [`LoginError::PastedStateMismatch`].
    pub async fn login_gate_or_pasted(
        &self,
        browser: &dyn Browser,
        pasted: &mut tokio::sync::mpsc::Receiver<String>,
    ) -> Result<Session, LoginError> {
        self.login_as(browser, Token::Gate, Some(pasted)).await
    }

    async fn login_as(
        &self,
        browser: &dyn Browser,
        wanted: Token,
        pasted: Option<&mut tokio::sync::mpsc::Receiver<String>>,
    ) -> Result<Session, LoginError> {
        let listener = callback::Listener::bind(self.config.callback_port).await?;
        let pkce = Pkce::generate();
        let state = pkce::random_token();
        let url = self.authorize_url(&listener.redirect_uri(), &pkce, &state, wanted);
        browser.open(&url).map_err(LoginError::Browser)?;
        let code = listener
            .wait_for_code(&state, self.config.login_timeout, pasted)
            .await?;

        let tokens = self
            .token_request(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("client_id", &self.config.client_id),
                ("code_verifier", pkce.verifier()),
            ])
            .await
            .map_err(|e| match e {
                TokenRequestError::Rejected { status, error } => LoginError::Token(format!(
                    "HTTP {status}{}",
                    error.map(|e| format!(" ({e})")).unwrap_or_default()
                )),
                TokenRequestError::Failed(why, _) => LoginError::Token(why),
            })?;
        let verified = self
            .verify(&tokens.access_token, wanted)
            .await
            .map_err(LoginError::Jwt)?;
        Ok(session(verified, tokens))
    }

    /// Swaps `refresh_token` for new tokens. The response may carry a new
    /// refresh token, which replaces the old one. The access token has every
    /// scope of the login.
    pub async fn refresh(&self, refresh_token: &RefreshToken) -> Result<Session, RefreshError> {
        self.refresh_as(refresh_token, Token::Tracking).await
    }

    /// Swaps a tracking login's `refresh_token` for an access token narrowed
    /// to [`PUBLIC_DATA`], for showing to peers (ADR 0014). One that carries
    /// anything else is [`RefreshError::Unusable`] and is never handed out.
    /// The login keeps its scopes. As with [`refresh`](Self::refresh), a new
    /// refresh token replaces the old one, for both uses.
    ///
    /// Only for a login that [has `publicData`](Session::has_public_data):
    /// what EVE SSO answers for another isn't known.
    pub async fn narrow(&self, refresh_token: &RefreshToken) -> Result<Session, RefreshError> {
        self.refresh_as(refresh_token, Token::Narrowed).await
    }

    /// Swaps a gate login's `refresh_token` for new tokens, as
    /// [`refresh`](Self::refresh) does; the access token must
    /// pass the check peers make ([`jwt::verify_gate`]).
    pub async fn refresh_gate(
        &self,
        refresh_token: &RefreshToken,
    ) -> Result<Session, RefreshError> {
        self.refresh_as(refresh_token, Token::Gate).await
    }

    async fn refresh_as(
        &self,
        refresh_token: &RefreshToken,
        wanted: Token,
    ) -> Result<Session, RefreshError> {
        let mut form = vec![
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token.secret()),
            ("client_id", &self.config.client_id),
        ];
        if wanted == Token::Narrowed {
            form.push(("scope", PUBLIC_DATA));
        }
        let tokens = self.token_request(&form).await.map_err(|e| match e {
            TokenRequestError::Rejected { status, error }
                if status == 401
                    || matches!(error.as_deref(), Some("invalid_grant" | "invalid_token")) =>
            {
                RefreshError::Revoked
            }
            TokenRequestError::Rejected { status, error } => RefreshError::Failed {
                reason: format!(
                    "HTTP {status}{}",
                    error.map(|e| format!(" ({e})")).unwrap_or_default()
                ),
                retry_after: DEFAULT_RETRY,
            },
            TokenRequestError::Failed(reason, retry_after) => RefreshError::Failed {
                reason,
                retry_after: retry_after.unwrap_or(DEFAULT_RETRY),
            },
        })?;
        match self.verify(&tokens.access_token, wanted).await {
            Ok(verified) => Ok(session(verified, tokens)),
            Err(reason) => Err(RefreshError::Unusable {
                reason,
                refresh_token: RefreshToken::new(tokens.refresh_token),
            }),
        }
    }

    fn authorize_url(&self, redirect_uri: &str, pkce: &Pkce, state: &str, wanted: Token) -> Url {
        let mut url = self.config.authorize_url.clone();
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("response_type", "code")
                .append_pair("redirect_uri", redirect_uri)
                .append_pair("client_id", &self.config.client_id);
            if wanted == Token::Tracking {
                query.append_pair("scope", &SCOPES.join(" "));
            }
            query
                .append_pair("code_challenge", pkce.challenge())
                .append_pair("code_challenge_method", "S256")
                .append_pair("state", state);
        }
        url
    }

    async fn token_request(
        &self,
        form: &[(&str, &str)],
    ) -> Result<TokenResponse, TokenRequestError> {
        let failed = |e: reqwest::Error| TokenRequestError::Failed(without_url(e), None);
        let response = self
            .http
            .post(self.config.token_url.clone())
            .form(form)
            .send()
            .await
            .map_err(failed)?;
        let status = response.status();
        if status.is_success() {
            return response.json().await.map_err(failed);
        }
        let retry_after = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok()?.trim().parse().ok())
            .map(Duration::from_secs);
        if status.is_client_error() && status.as_u16() != 429 {
            let error = response.json::<ErrorResponse>().await.ok().map(|e| e.error);
            Err(TokenRequestError::Rejected {
                status: status.as_u16(),
                error,
            })
        } else {
            Err(TokenRequestError::Failed(
                format!("HTTP {}", status.as_u16()),
                retry_after,
            ))
        }
    }

    /// Verifies an access token, fetching the JWKS when it isn't cached or
    /// doesn't have the token's key (CCP may have rotated it).
    async fn verify(&self, token: &str, wanted: Token) -> Result<VerifiedToken, JwtError> {
        let client_id = &self.config.client_id;
        self.jwks
            .check(|jwks| {
                let verified = jwt::verify(token, jwks, client_id)?;
                match wanted {
                    Token::Tracking => {}
                    Token::Gate => drop(jwt::verify_gate(token, jwks, client_id)?),
                    Token::Narrowed => jwt::verify_narrowed(token, jwks, client_id)?,
                }
                Ok(verified)
            })
            .await
            .map_err(|e| match e {
                JwksError::Jwt(e) => e,
                JwksError::Fetch(why) => JwtError::Malformed(format!("JWKS fetch: {why}")),
            })
    }
}

/// What an access token is wanted for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    /// Tracking: from a login that asked for [`SCOPES`], with all it has.
    Tracking,
    /// Showing to peers, from a gate login: no scopes.
    Gate,
    /// Showing to peers, from a tracking login: only [`PUBLIC_DATA`].
    Narrowed,
}

/// The HTTP client for EVE SSO.
pub(crate) fn http_client() -> reqwest::Client {
    crate::http_client(Duration::from_secs(30))
}

/// CCP's JWKS, fetched when first needed and again when a token names a key
/// it doesn't have (CCP may have rotated it).
#[derive(Debug)]
pub(crate) struct JwksCache {
    http: reqwest::Client,
    url: Url,
    cached: tokio::sync::Mutex<Option<Jwks>>,
}

/// Why [`JwksCache::check`] failed.
pub(crate) enum JwksError {
    Jwt(JwtError),
    /// The JWKS couldn't be fetched.
    Fetch(String),
}

impl JwksCache {
    pub(crate) fn new(http: reqwest::Client, url: Url) -> Self {
        Self {
            http,
            url,
            cached: tokio::sync::Mutex::new(None),
        }
    }

    /// Runs `check` against the cached JWKS, fetching it first if there is
    /// none, or again if `check` says the key is unknown.
    pub(crate) async fn check<T>(
        &self,
        check: impl Fn(&Jwks) -> Result<T, JwtError>,
    ) -> Result<T, JwksError> {
        let mut cached = self.cached.lock().await;
        if let Some(jwks) = cached.as_ref() {
            match check(jwks) {
                Err(JwtError::UnknownKey) => {}
                result => return result.map_err(JwksError::Jwt),
            }
        }
        let jwks = self.fetch().await?;
        let result = check(&jwks);
        *cached = Some(jwks);
        result.map_err(JwksError::Jwt)
    }

    async fn fetch(&self) -> Result<Jwks, JwksError> {
        let failed = |e: reqwest::Error| JwksError::Fetch(without_url(e));
        let body = self
            .http
            .get(self.url.clone())
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(failed)?
            .text()
            .await
            .map_err(failed)?;
        Jwks::parse(&body).map_err(|e| JwksError::Fetch(e.to_string()))
    }
}

fn session(verified: VerifiedToken, tokens: TokenResponse) -> Session {
    Session {
        character_id: verified.character_id,
        has_public_data: verified.scopes.iter().any(|s| s == PUBLIC_DATA),
        name: verified.name,
        access_token: AccessToken::new(tokens.access_token),
        expires_at: verified.expires_at,
        refresh_token: RefreshToken::new(tokens.refresh_token),
    }
}

/// A request error's text. Token requests carry secrets only in the body,
/// never the URL, but strip the URL anyway so nothing secret reaches a log.
fn without_url(e: reqwest::Error) -> String {
    e.without_url().to_string()
}
