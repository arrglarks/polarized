//! The fake EVE SSO server and the fake browsers that log in against it.

use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use url::Url;

use super::esi::{self, EsiRequest, EsiState, FakeCharacter, Scripted};
use super::public::{self, FakeCategory, PublicRequest, PublicState};
use super::{ACCESS_TOKEN_LIFETIME, Claims, JWKS};
use crate::http;
use crate::pkce::{self, Pkce};
use crate::{Browser, EsiConfig, RefreshToken, SsoConfig};

/// A fake EVE SSO on a local port: a token endpoint and a JWKS, plus fake
/// browsers that play the user's part of a login. It also serves the ESI
/// routes Polarized polls (location, online, ship) for the characters it
/// logged in; see [`esi_config`](Self::esi_config). Stops when dropped.
pub struct FakeSso {
    port: u16,
    state: Arc<Mutex<FakeState>>,
    /// The characters whose ESI requests hang, and how many do so far.
    hanging: watch::Sender<BTreeMap<u64, usize>>,
    answers: watch::Sender<TokenAnswers>,
    server: JoinHandle<()>,
}

/// Whether the token endpoint's answers go out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenAnswers {
    Flowing,
    HoldNext,
    /// One is held back: it was worked out, so a refresh token it replaced
    /// is spent.
    Holding,
}

/// Who logged in, and what for.
#[derive(Debug, Clone)]
struct FakeLogin {
    character_id: u64,
    name: String,
    /// The scopes the login got: none if it's a gate login.
    scopes: Vec<String>,
}

impl FakeLogin {
    fn is_gate(&self) -> bool {
        self.scopes.is_empty()
    }
}

/// Who logs in next through a fake browser.
struct NextLogin {
    character_id: u64,
    name: String,
    /// The only scopes the login gets of those it asks for; `None` for all.
    granted: Option<Vec<String>>,
}

#[derive(Default)]
struct FakeState {
    next_login: Option<NextLogin>,
    /// Authorization code -> the login and its PKCE challenge.
    codes: BTreeMap<String, (FakeLogin, String)>,
    /// Live refresh token -> its login.
    refresh: BTreeMap<String, FakeLogin>,
    issued: Vec<String>,
    opened: Vec<Url>,
    /// The status and page a fake browser got back from each callback.
    callback_responses: Vec<CallbackResponse>,
    /// Callbacks a browser was sent to but couldn't load.
    unloaded: Vec<Url>,
    down: bool,
    /// Every refresh answers with all of its login's scopes, whichever it
    /// asked for.
    never_narrows: bool,
    /// How long access tokens issued from now live, in seconds, if not
    /// [`ACCESS_TOKEN_LIFETIME`].
    access_lifetime: Option<u32>,
    /// Live access token -> character.
    access: BTreeMap<String, u64>,
    esi: EsiState,
    jwks_fetches: usize,
    public: PublicState,
}

impl FakeSso {
    /// The client ID the fake issues tokens to.
    pub const CLIENT_ID: &str = "fake-client-id";

    pub async fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("the fake SSO binds");
        let port = listener.local_addr().expect("a bound address").port();
        let state = Arc::new(Mutex::new(FakeState::default()));
        let hanging = watch::Sender::new(BTreeMap::new());
        let answers = watch::Sender::new(TokenAnswers::Flowing);
        let server = tokio::spawn({
            let state = state.clone();
            let hanging = hanging.clone();
            let answers = answers.clone();
            async move {
                loop {
                    let Ok((mut stream, _)) = listener.accept().await else {
                        continue;
                    };
                    let state = state.clone();
                    let hanging = hanging.clone();
                    let answers = answers.clone();
                    tokio::spawn(async move {
                        let Ok(request) = http::read_request(&mut stream).await else {
                            return;
                        };
                        if request.path() == "/v2/oauth/authorize" {
                            let (status, headers, body) = authorize_page(&state, &request);
                            let _ = http::respond_with(&mut stream, status, &headers, &body).await;
                            return;
                        }
                        if let Some((character_id, _)) = esi::asked(&request) {
                            hang(&hanging, character_id).await;
                        }
                        let response = {
                            let mut state = lock(&state);
                            let error_limit = state.esi.error_limit;
                            let access = state.access.clone();
                            public::serve(&mut state.public, &request, error_limit).or_else(|| {
                                esi::serve(&mut state.esi, &request, |token| {
                                    access.get(token).copied()
                                })
                            })
                        };
                        if let Some(r) = response {
                            let _ = http::respond_with(&mut stream, r.status, &r.headers, &r.body)
                                .await;
                            return;
                        }
                        let (status, body) = serve(&state, &request);
                        if request.path() == "/v2/oauth/token" {
                            hold(&answers).await;
                        }
                        let _ = http::respond(&mut stream, status, "application/json", &body).await;
                    });
                }
            }
        });
        Self {
            port,
            state,
            hanging,
            answers,
            server,
        }
    }

    /// Where this fake is: `http://127.0.0.1:<port>/`. Another process logs
    /// in against it with [`sso_config_at`], [`esi_config_at`] and
    /// [`HttpBrowser`].
    pub fn url(&self) -> Url {
        Url::parse(&format!("http://127.0.0.1:{}/", self.port)).expect("a valid URL")
    }

    /// A config pointing at this fake, with any free callback port.
    pub fn config(&self) -> SsoConfig {
        sso_config_at(&self.url())
    }

    /// An ESI config pointing at this fake.
    pub fn esi_config(&self) -> EsiConfig {
        esi_config_at(&self.url())
    }

    /// Puts `character_id` where `character` says, as ESI will report it.
    pub fn set_character(&self, character_id: u64, character: FakeCharacter) {
        self.lock().esi.characters.insert(character_id, character);
    }

    /// Changes what ESI reports for `character_id`.
    pub fn update_character(&self, character_id: u64, change: impl FnOnce(&mut FakeCharacter)) {
        let mut state = self.lock();
        let character = state
            .esi
            .characters
            .get_mut(&character_id)
            .expect("set_character first");
        change(character);
    }

    /// The next ESI request for `character_id` is answered with `status`
    /// (and `Retry-After: retry_after` seconds, if given) instead.
    pub fn fail_next(&self, character_id: u64, status: u16, retry_after: Option<u64>) {
        self.fail_next_for(None, character_id, status, retry_after);
    }

    /// The next ESI request for `character_id`'s ship is answered with
    /// `status` instead, and those for its other routes as usual.
    pub fn fail_next_ship(&self, character_id: u64, status: u16) {
        self.fail_next_for(Some("ship"), character_id, status, None);
    }

    /// The same for its location.
    pub fn fail_next_location(&self, character_id: u64, status: u16) {
        self.fail_next_for(Some("location"), character_id, status, None);
    }

    /// From now on exactly these of the routes `location`, `online` and
    /// `ship` answer 503, whoever is asked about.
    pub fn set_routes_down(&self, routes: &[&'static str]) {
        self.lock().esi.down = routes.to_vec();
    }

    /// The next request for `character_id`, or for that `route` of it, is
    /// answered with `status`.
    fn fail_next_for(
        &self,
        route: Option<&'static str>,
        character_id: u64,
        status: u16,
        retry_after: Option<u64>,
    ) {
        self.lock()
            .esi
            .scripted
            .entry(character_id)
            .or_default()
            .push_back(Scripted {
                route,
                status,
                retry_after,
            });
    }

    /// From now on ESI doesn't answer requests for `character_id`, until
    /// [`answer_again`](Self::answer_again).
    pub fn hang(&self, character_id: u64) {
        self.hanging.send_modify(|hanging| {
            hanging.entry(character_id).or_default();
        });
    }

    /// Waits until a request for `character_id` hangs.
    pub async fn wait_until_hanging(&self, character_id: u64) {
        let mut hanging = self.hanging.subscribe();
        let _ = hanging
            .wait_for(|hanging| hanging.get(&character_id).is_some_and(|&n| n > 0))
            .await;
    }

    /// Answers the requests for `character_id` that hang, as things are now,
    /// and those that come.
    pub fn answer_again(&self, character_id: u64) {
        self.hanging.send_modify(|hanging| {
            hanging.remove(&character_id);
        });
    }

    /// Holds back the answer to the next login or refresh, until
    /// [`send_held_answer`](Self::send_held_answer). Later ones go out.
    pub fn hold_next_token_answer(&self) {
        self.answers.send_replace(TokenAnswers::HoldNext);
    }

    /// Waits until an answer is held back.
    pub async fn wait_until_holding(&self) {
        let mut answers = self.answers.subscribe();
        let _ = answers.wait_for(|a| *a == TokenAnswers::Holding).await;
    }

    /// Sends the answer held back.
    pub fn send_held_answer(&self) {
        self.answers.send_replace(TokenAnswers::Flowing);
    }

    /// Sets the `X-ESI-Error-Limit-Remain` and `-Reset` headers sent from now.
    pub fn set_error_limit(&self, remain: u32, reset_secs: u32) {
        self.lock().esi.error_limit = (remain, reset_secs);
    }

    /// Every ESI request received so far, oldest first.
    pub fn esi_requests(&self) -> Vec<EsiRequest> {
        self.lock().esi.requests.clone()
    }

    /// Forgets the ESI requests received so far.
    pub fn clear_esi_requests(&self) {
        self.lock().esi.requests.clear();
    }

    /// Puts `character_id` in `corporation_id` (and `alliance_id`), as
    /// `/characters/affiliation` will report it. A character never put
    /// anywhere is an invalid ID there.
    pub fn set_affiliation(
        &self,
        character_id: u64,
        corporation_id: u32,
        alliance_id: Option<u32>,
    ) {
        self.lock()
            .public
            .affiliations
            .insert(character_id, (corporation_id, alliance_id));
    }

    /// From now on `/characters/affiliation` answers without
    /// `character_id`, though it was asked about it.
    pub fn leave_out_affiliation(&self, character_id: u64) {
        self.lock().public.left_out.insert(character_id);
    }

    /// Names `id`, for `/universe/names` and `/universe/ids`.
    pub fn set_name(&self, id: u64, category: FakeCategory, name: &str) {
        self.lock().public.names.insert(id, (category, name.into()));
    }

    /// While down, every public ESI route answers 503.
    pub fn set_public_down(&self, down: bool) {
        self.lock().public.down = down;
    }

    /// The next public ESI request is answered with `status` instead.
    pub fn fail_next_public(&self, status: u16) {
        self.lock().public.scripted.push_back(status);
    }

    /// Every public ESI request received so far, oldest first.
    pub fn public_requests(&self) -> Vec<PublicRequest> {
        self.lock().public.requests.clone()
    }

    /// The next login through a fake browser logs in this character.
    pub fn will_log_in(&self, character_id: u64, name: &str) {
        self.lock().next_login = Some(NextLogin {
            character_id,
            name: name.into(),
            granted: None,
        });
    }

    /// The next login through a fake browser logs in this character, but
    /// gets only `granted` of the scopes it asks for: a login as an earlier
    /// version of Polarized made it, which asked for no others.
    pub fn will_log_in_with_only(&self, character_id: u64, name: &str, granted: &[&str]) {
        self.lock().next_login = Some(NextLogin {
            character_id,
            name: name.into(),
            granted: Some(granted.iter().map(|&s| s.into()).collect()),
        });
    }

    /// Issues the refresh token of a login the character made earlier, with
    /// `scopes`, such as in a version of Polarized that asked for others.
    pub fn issue_earlier_login(
        &self,
        character_id: u64,
        name: &str,
        scopes: &[&str],
    ) -> RefreshToken {
        let login = FakeLogin {
            character_id,
            name: name.into(),
            scopes: scopes.iter().map(|&s| s.into()).collect(),
        };
        RefreshToken::new(issue_refresh_token(&mut self.lock(), login))
    }

    /// Revokes every refresh token issued for the character.
    pub fn revoke(&self, character_id: u64) {
        revoke(&mut self.lock(), character_id);
    }

    /// Revokes every gate login refresh token issued for the character,
    /// leaving its tracking login's.
    pub fn revoke_gate(&self, character_id: u64) {
        self.lock()
            .refresh
            .retain(|_, login| !(login.is_gate() && login.character_id == character_id));
    }

    /// From now on a refresh that asks for a narrower token gets one with all
    /// of its login's scopes, as if EVE SSO ignored `scope`.
    pub fn never_narrow(&self) {
        self.lock().never_narrows = true;
    }

    /// Access tokens issued from now live `secs`. Under a minute, every use
    /// refreshes first, so a [`revoke`](Self::revoke) shows at once.
    pub fn set_access_token_lifetime(&self, secs: u32) {
        self.lock().access_lifetime = Some(secs);
    }

    /// While down, the token endpoint answers 503.
    pub fn set_down(&self, down: bool) {
        self.lock().down = down;
    }

    /// How many times the JWKS has been fetched.
    pub fn jwks_fetches(&self) -> usize {
        self.lock().jwks_fetches
    }

    /// Every refresh token issued so far, oldest first.
    pub fn refresh_tokens_issued(&self) -> Vec<String> {
        self.lock().issued.clone()
    }

    /// Every URL a fake browser was asked to open, oldest first.
    pub fn opened_urls(&self) -> Vec<Url> {
        self.lock().opened.clone()
    }

    /// The status and page a fake browser got back from each callback it
    /// loaded, oldest first.
    pub fn callback_responses(&self) -> Vec<CallbackResponse> {
        self.lock().callback_responses.clone()
    }

    /// Waits (up to 10s) until fake browsers have got `n` callback
    /// responses, and returns them. A login can finish before its browser
    /// has read the page.
    pub async fn wait_for_callback_responses(&self, n: usize) -> Vec<CallbackResponse> {
        for _ in 0..1000 {
            let responses = self.callback_responses();
            if responses.len() >= n {
                return responses;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!(
            "only {:?} callback responses came",
            self.callback_responses()
        );
    }

    /// A browser in which the user logs in the character from
    /// [`will_log_in`](Self::will_log_in).
    pub fn browser(&self) -> FakeBrowser {
        self.browser_doing(Act::LogIn)
    }

    /// A browser that only loads the callback from an older login: a
    /// `state` this login didn't send.
    pub fn browser_with_only_an_older_login(&self) -> FakeBrowser {
        self.browser_doing(Act::OlderLoginOnly)
    }

    /// A browser with a tab left over from an older login: it loads that
    /// login's callback (a `state` this login didn't send), then logs in as
    /// [`browser`](Self::browser) does.
    pub fn browser_with_an_older_login_tab(&self) -> FakeBrowser {
        self.browser_doing(Act::OlderLoginThenLogIn)
    }

    /// A browser in which the user declines the login.
    pub fn browser_that_declines(&self) -> FakeBrowser {
        self.browser_doing(Act::Decline)
    }

    /// A browser the user never finishes the login in.
    pub fn browser_that_never_returns(&self) -> FakeBrowser {
        self.browser_doing(Act::Nothing)
    }

    /// A browser in which the user logs in as [`browser`](Self::browser)
    /// does, but which can't load the callback, as a laptop's browser can't
    /// reach a headless box's `localhost`: the user has the redirect URL
    /// in the address bar, from [`unloaded_callbacks`](Self::unloaded_callbacks).
    pub fn browser_that_can_not_load_the_callback(&self) -> FakeBrowser {
        self.browser_doing(Act::LogInWithoutLoading)
    }

    /// Every callback URL a browser from
    /// [`browser_that_can_not_load_the_callback`](Self::browser_that_can_not_load_the_callback)
    /// was sent to, oldest first.
    pub fn unloaded_callbacks(&self) -> Vec<Url> {
        self.lock().unloaded.clone()
    }

    fn browser_doing(&self, act: Act) -> FakeBrowser {
        FakeBrowser {
            state: self.state.clone(),
            act,
        }
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        lock(&self.state)
    }
}

impl Drop for FakeSso {
    fn drop(&mut self) {
        self.server.abort();
    }
}

/// An SSO config for a [`FakeSso`] at `base` (its [`url`](FakeSso::url)),
/// with any free callback port.
pub fn sso_config_at(base: &Url) -> SsoConfig {
    let url = |path: &str| base.join(path).expect("a valid URL");
    SsoConfig {
        client_id: FakeSso::CLIENT_ID.into(),
        callback_port: 0,
        authorize_url: url("v2/oauth/authorize"),
        token_url: url("v2/oauth/token"),
        jwks_url: url("oauth/jwks"),
        login_timeout: Duration::from_secs(10),
    }
}

/// An ESI config for a [`FakeSso`] at `base`.
pub fn esi_config_at(base: &Url) -> EsiConfig {
    EsiConfig {
        base_url: base.clone(),
    }
}

fn lock(state: &Mutex<FakeState>) -> MutexGuard<'_, FakeState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Holds up a request for `character_id` for as long as those hang.
async fn hang(hanging: &watch::Sender<BTreeMap<u64, usize>>, character_id: u64) {
    let hangs = hanging.send_if_modified(|hanging| {
        let requests = hanging.get_mut(&character_id);
        requests.map(|n| *n += 1).is_some()
    });
    if hangs {
        let mut hanging = hanging.subscribe();
        let _ = hanging.wait_for(|h| !h.contains_key(&character_id)).await;
    }
}

/// Holds back a token endpoint's answer, if the next one is to be.
async fn hold(answers: &watch::Sender<TokenAnswers>) {
    let holds = answers.send_if_modified(|a| {
        let holds = *a == TokenAnswers::HoldNext;
        if holds {
            *a = TokenAnswers::Holding;
        }
        holds
    });
    if holds {
        let mut answers = answers.subscribe();
        let _ = answers.wait_for(|a| *a == TokenAnswers::Flowing).await;
    }
}

fn serve(state: &Mutex<FakeState>, request: &http::Request) -> (&'static str, String) {
    match (request.method.as_str(), request.path()) {
        ("GET", "/oauth/jwks") => {
            lock(state).jwks_fetches += 1;
            ("200 OK", JWKS.to_string())
        }
        ("POST", "/v2/oauth/token") => token(&mut lock(state), &request.form()),
        ("POST", "/fake/will-log-in") => control(state, &request.form(), will_log_in),
        ("POST", "/fake/character") => control(state, &request.form(), put_character),
        ("POST", "/fake/affiliation") => control(state, &request.form(), put_affiliation),
        ("POST", "/fake/name") => control(state, &request.form(), put_name),
        ("POST", "/fake/public-down") => control(state, &request.form(), put_public_down),
        ("POST", "/fake/characters-down") => control(state, &request.form(), put_characters_down),
        ("POST", "/fake/revoke") => control(state, &request.form(), put_revoke),
        ("POST", "/fake/access-lifetime") => control(state, &request.form(), put_access_lifetime),
        _ => ("404 Not Found", "{}".into()),
    }
}

/// Form parameters by name.
type Form<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Runs a control route: a test in another process (the end-to-end tests)
/// steering the fake as [`FakeSso::will_log_in`],
/// [`FakeSso::set_character`], [`FakeSso::set_affiliation`],
/// [`FakeSso::set_name`], [`FakeSso::set_public_down`],
/// [`FakeSso::set_routes_down`], [`FakeSso::revoke`] and
/// [`FakeSso::set_access_token_lifetime`] do.
fn control(
    state: &Mutex<FakeState>,
    form: &[(String, String)],
    act: fn(&mut FakeState, Form) -> Result<(), String>,
) -> (&'static str, String) {
    let get = |name: &str| form.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone());
    match act(&mut lock(state), &get) {
        Ok(()) => ("200 OK", "{}".into()),
        Err(why) => (
            "400 Bad Request",
            serde_json::json!({ "error": why }).to_string(),
        ),
    }
}

/// `id`, `name` and optionally `granted` (scopes with spaces between): the
/// next login logs in this character, with only those scopes if given, as
/// [`FakeSso::will_log_in_with_only`] does.
fn will_log_in(state: &mut FakeState, get: Form) -> Result<(), String> {
    state.next_login = Some(NextLogin {
        character_id: parse_param(get, "id")?,
        name: get("name").ok_or("no name")?,
        granted: get("granted").map(|s| s.split_whitespace().map(Into::into).collect()),
    });
    Ok(())
}

/// `id`, `system` and optionally `online` (`true` or `false`, default
/// `true`): ESI reports the character in space in that system.
fn put_character(state: &mut FakeState, get: Form) -> Result<(), String> {
    let id = parse_param(get, "id")?;
    let mut character = FakeCharacter::in_space(parse_param(get, "system")?);
    character.online = get("online").is_none_or(|v| v != "false");
    state.esi.characters.insert(id, character);
    Ok(())
}

/// `id`, `corporation` and optionally `alliance`: `/characters/affiliation`
/// reports the character there.
fn put_affiliation(state: &mut FakeState, get: Form) -> Result<(), String> {
    let id = parse_param(get, "id")?;
    let corporation = parse_param(get, "corporation")?;
    let alliance = match get("alliance") {
        None => None,
        Some(_) => Some(parse_param(get, "alliance")?),
    };
    state
        .public
        .affiliations
        .insert(id, (corporation, alliance));
    Ok(())
}

/// `id`, `category` (`character`, `corporation` or `alliance`) and `name`:
/// `/universe/names` and `/universe/ids` know the ID by that name. Several
/// IDs may share one name.
fn put_name(state: &mut FakeState, get: Form) -> Result<(), String> {
    let id = parse_param(get, "id")?;
    let category = match get("category").as_deref() {
        Some("character") => FakeCategory::Character,
        Some("corporation") => FakeCategory::Corporation,
        Some("alliance") => FakeCategory::Alliance,
        _ => return Err("no valid category".into()),
    };
    let name = get("name").ok_or("no name")?;
    state.public.names.insert(id, (category, name));
    Ok(())
}

/// `down` (`true` or `false`): while down, every public ESI route answers
/// 503.
fn put_public_down(state: &mut FakeState, get: Form) -> Result<(), String> {
    state.public.down = parse_param(get, "down")?;
    Ok(())
}

/// `down` (`true` or `false`): while down, the routes about a character
/// (`location`, `online` and `ship`) answer 503.
fn put_characters_down(state: &mut FakeState, get: Form) -> Result<(), String> {
    state.esi.down = match parse_param(get, "down")? {
        true => vec!["location", "online", "ship"],
        false => vec![],
    };
    Ok(())
}

/// `id`: revokes the character's logins, as [`FakeSso::revoke`] does.
fn put_revoke(state: &mut FakeState, get: Form) -> Result<(), String> {
    revoke(state, parse_param(get, "id")?);
    Ok(())
}

/// `secs`: access tokens issued from now live that long, as
/// [`FakeSso::set_access_token_lifetime`] does.
fn put_access_lifetime(state: &mut FakeState, get: Form) -> Result<(), String> {
    state.access_lifetime = Some(parse_param(get, "secs")?);
    Ok(())
}

fn revoke(state: &mut FakeState, character_id: u64) {
    state
        .refresh
        .retain(|_, login| login.character_id != character_id);
}

fn parse_param<T: std::str::FromStr>(get: Form, name: &str) -> Result<T, String> {
    get(name)
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| format!("no valid {name}"))
}

/// `GET /v2/oauth/authorize`: the user logs in the character from
/// [`FakeSso::will_log_in`] at once, and the page redirects back to the
/// callback, as EVE SSO does after a login. See [`HttpBrowser`].
fn authorize_page(
    state: &Mutex<FakeState>,
    request: &http::Request,
) -> (&'static str, Vec<(String, String)>, String) {
    let url = Url::parse("http://fake.invalid/")
        .and_then(|base| base.join(&request.target))
        .expect("a request target joins a base URL");
    match authorize(&mut lock(state), &url, Act::LogIn).map(|mut c| c.pop()) {
        Ok(Some(callback)) => (
            "302 Found",
            vec![("Location".into(), callback.to_string())],
            String::new(),
        ),
        Ok(None) => ("200 OK", Vec::new(), String::new()),
        Err(why) => (
            "400 Bad Request",
            vec![("Content-Type".into(), "text/plain".into())],
            why,
        ),
    }
}

fn token(state: &mut FakeState, form: &[(String, String)]) -> (&'static str, String) {
    let get = |name: &str| {
        form.iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    };
    let refused = |error: &str| ("400 Bad Request", format!(r#"{{"error":"{error}"}}"#));
    if state.down {
        return ("503 Service Unavailable", "{}".into());
    }
    if get("client_id") != FakeSso::CLIENT_ID {
        return refused("invalid_client");
    }
    let (login, old_refresh) = match get("grant_type") {
        "authorization_code" => {
            let Some((login, challenge)) = state.codes.remove(get("code")) else {
                return refused("invalid_grant");
            };
            if Pkce::from_verifier(get("code_verifier").into()).challenge() != challenge {
                return refused("invalid_grant");
            }
            (login, None)
        }
        "refresh_token" => match state.refresh.remove(get("refresh_token")) {
            Some(login) => (login, Some(get("refresh_token").to_string())),
            None => return refused("invalid_grant"),
        },
        _ => return refused("unsupported_grant_type"),
    };
    let gate = login.is_gate();
    let id = login.character_id;
    let mut claims = Claims::gate(FakeSso::CLIENT_ID, id, &login.name);
    // As the real one narrows (#628): no `scope`, or an empty one, means all
    // of the login's, and a token with a single scope has it as a string.
    // What it answers when asked for a scope the login doesn't have isn't
    // known: this answers with all it has, which peers must never see.
    let asked: Vec<String> = get("scope").split_whitespace().map(Into::into).collect();
    let narrows =
        !asked.is_empty() && !state.never_narrows && asked.iter().all(|s| login.scopes.contains(s));
    let scopes = if narrows { asked } else { login.scopes.clone() };
    let reads_esi = scopes.iter().any(|s| s.starts_with("esi-"));
    claims.scp = match scopes.as_slice() {
        [] => None,
        [only] => Some(only.clone().into()),
        _ => Some(scopes.into()),
    };
    // A tracking login's refresh token rotates on every use, so callers must
    // keep the new one. A gate login's doesn't.
    let refresh_token = match old_refresh {
        Some(old) if gate => {
            state.refresh.insert(old.clone(), login);
            old
        }
        _ => issue_refresh_token(state, login),
    };
    let lifetime = state.access_lifetime.unwrap_or(ACCESS_TOKEN_LIFETIME);
    claims.exp = claims.iat + i64::from(lifetime);
    let access_token = claims.sign();
    if reads_esi {
        // ESI refuses any other: it grants nothing.
        state.access.insert(access_token.clone(), id);
    }
    let body = serde_json::json!({
        "access_token": access_token,
        "expires_in": lifetime - 1,
        "token_type": "Bearer",
        "refresh_token": refresh_token,
    });
    ("200 OK", body.to_string())
}

/// Issues a new refresh token for `login`.
fn issue_refresh_token(state: &mut FakeState, login: FakeLogin) -> String {
    let new = format!("fake-refresh-{}", pkce::random_token());
    state.issued.push(new.clone());
    state.refresh.insert(new.clone(), login);
    new
}

#[derive(Debug, Clone, Copy)]
enum Act {
    LogIn,
    LogInWithoutLoading,
    OlderLoginOnly,
    OlderLoginThenLogIn,
    Decline,
    Nothing,
}

/// Plays the user's part of a login: given the authorization URL, it "logs
/// in" and sends the browser back to the callback.
pub struct FakeBrowser {
    state: Arc<Mutex<FakeState>>,
    act: Act,
}

impl Browser for FakeBrowser {
    fn open(&self, url: &Url) -> Result<(), String> {
        let callbacks = authorize(&mut lock(&self.state), url, self.act)?;
        if let Act::LogInWithoutLoading = self.act {
            lock(&self.state).unloaded.extend(callbacks);
            return Ok(());
        }
        let state = self.state.clone();
        tokio::spawn(async move {
            // One after the other, so an older login's tab is served first.
            for callback in callbacks {
                let Ok(response) = reqwest::get(callback).await else {
                    continue;
                };
                let status = response.status().as_u16();
                let page = response.text().await.unwrap_or_default();
                lock(&state)
                    .callback_responses
                    .push(CallbackResponse { status, page });
            }
        });
        Ok(())
    }
}

/// What a fake browser got back from loading the callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackResponse {
    pub status: u16,
    pub page: String,
}

/// The user's part of a login at the authorization URL `url`: the callbacks
/// the browser loads, in order.
fn authorize(state: &mut FakeState, url: &Url, act: Act) -> Result<Vec<Url>, String> {
    let query: BTreeMap<String, String> = url.query_pairs().into_owned().collect();
    let param = |name: &str| query.get(name).cloned().unwrap_or_default();
    state.opened.push(url.clone());
    let redirect = Url::parse(&param("redirect_uri")).map_err(|e| e.to_string())?;
    let callback = |pairs: &[(&str, &str)]| {
        let mut callback = redirect.clone();
        callback.query_pairs_mut().extend_pairs(pairs);
        callback
    };
    let older_login = || callback(&[("code", "an-old-code"), ("state", "an-old-state")]);
    let mut callbacks = Vec::new();
    match act {
        Act::Nothing => {}
        Act::Decline => callbacks.push(callback(&[
            ("error", "access_denied"),
            ("error_description", "The user declined."),
            ("state", &param("state")),
        ])),
        Act::OlderLoginOnly => callbacks.push(older_login()),
        Act::LogIn | Act::LogInWithoutLoading | Act::OlderLoginThenLogIn => {
            if let Act::OlderLoginThenLogIn = act {
                callbacks.push(older_login());
            }
            let next = state
                .next_login
                .take()
                .ok_or("the test didn't say who logs in")?;
            let code = pkce::random_token();
            let mut scopes: Vec<String> =
                param("scope").split_whitespace().map(Into::into).collect();
            if let Some(granted) = next.granted {
                scopes.retain(|s| granted.contains(s));
            }
            let login = FakeLogin {
                character_id: next.character_id,
                name: next.name,
                scopes,
            };
            state
                .codes
                .insert(code.clone(), (login, param("code_challenge")));
            callbacks.push(callback(&[("code", &code), ("state", &param("state"))]));
        }
    }
    Ok(callbacks)
}

/// A browser that loads the authorization URL over HTTP and follows its
/// redirects, for a [`FakeSso`] in another process: the fake's authorize
/// page logs the user in at once (see [`FakeSso::will_log_in`]) and
/// redirects back to the callback.
#[derive(Debug, Default, Clone, Copy)]
pub struct HttpBrowser;

impl Browser for HttpBrowser {
    fn open(&self, url: &Url) -> Result<(), String> {
        let url = url.clone();
        tokio::spawn(async move {
            match reqwest::get(url).await {
                Ok(r) if r.status().is_success() => {}
                Ok(r) => eprintln!("the fake SSO's authorize page answered {}", r.status()),
                Err(e) => eprintln!("couldn't load the fake SSO's authorize page: {e}"),
            }
        });
        Ok(())
    }
}
