//! Logging characters in and out through a fake EVE SSO, with refresh tokens
//! in a fake keychain.

use std::net::TcpListener;
use std::sync::Arc;

use polarized_esi::fake::{
    FakeCharacter, FakeSso, MemoryKeychain, PromptingKeychain, SCOPES_BEFORE_PUBLIC_DATA,
};
use polarized_esi::{
    CharacterState, CharacterStatus, Characters, Keychain, KeychainError, LoginError, LoginPhase,
    Poller,
};

struct Setup {
    sso: FakeSso,
    keychain: Arc<MemoryKeychain>,
}

impl Setup {
    async fn new() -> Self {
        Self {
            sso: FakeSso::start().await,
            keychain: Arc::new(MemoryKeychain::default()),
        }
    }

    fn characters(&self, known: Vec<(u64, String)>) -> Characters {
        Characters::new(
            self.sso.config(),
            self.keychain.clone(),
            Arc::new(self.sso.browser()),
            known,
        )
    }
}

fn state(id: u64, name: &str, status: CharacterStatus) -> CharacterState {
    CharacterState {
        id,
        name: name.into(),
        status,
    }
}

#[tokio::test]
async fn logging_in_lists_the_character_as_ok_and_keeps_its_refresh_token_in_the_keychain() {
    let setup = Setup::new().await;
    let characters = setup.characters(vec![]);
    setup.sso.will_log_in(2112625428, "Arr Glarks");

    let logged_in = characters.login().await.unwrap();

    assert_eq!(
        logged_in,
        state(2112625428, "Arr Glarks", CharacterStatus::Ok)
    );
    assert_eq!(characters.list(), vec![logged_in]);
    let stored = setup.keychain.load(2112625428).unwrap().unwrap();
    assert_eq!(
        setup.sso.refresh_tokens_issued(),
        vec![stored.secret().to_string()]
    );
}

#[tokio::test]
async fn the_browser_is_sent_to_sso_with_pkce_the_location_scopes_and_public_data() {
    let setup = Setup::new().await;
    let characters = setup.characters(vec![]);
    setup.sso.will_log_in(1, "A");

    characters.login().await.unwrap();

    let url = setup.sso.opened_urls().pop().unwrap();
    let query: std::collections::BTreeMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["client_id"], FakeSso::CLIENT_ID);
    assert_eq!(query["code_challenge_method"], "S256");
    assert_eq!(
        query["scope"],
        "esi-location.read_location.v1 esi-location.read_ship_type.v1 \
         esi-location.read_online.v1 publicData"
    );
    assert!(query["redirect_uri"].starts_with("http://localhost:"));
    assert!(query["redirect_uri"].ends_with("/callback"));
    // The fake SSO refuses a token request whose verifier doesn't match the
    // challenge, so getting here means PKCE round-tripped.
}

#[tokio::test]
async fn several_characters_can_be_logged_in_and_one_logged_out() {
    let setup = Setup::new().await;
    let characters = setup.characters(vec![]);
    setup.sso.will_log_in(1, "Bravo");
    characters.login().await.unwrap();
    setup.sso.will_log_in(2, "alpha");
    characters.login().await.unwrap();

    assert_eq!(
        characters.list(),
        vec![
            state(2, "alpha", CharacterStatus::Ok),
            state(1, "Bravo", CharacterStatus::Ok)
        ]
    );

    assert!(characters.logout(1).await.unwrap());

    assert_eq!(
        characters.list(),
        vec![state(2, "alpha", CharacterStatus::Ok)]
    );
    assert!(setup.keychain.load(1).unwrap().is_none());
    assert!(setup.keychain.load(2).unwrap().is_some());
    assert!(!characters.logout(1).await.unwrap());
}

#[tokio::test]
async fn known_characters_with_working_refresh_tokens_check_ok() {
    let setup = Setup::new().await;
    setup.sso.will_log_in(7, "Seven");
    setup.characters(vec![]).login().await.unwrap();

    // A restart: the list comes from installation data, the token from the
    // keychain.
    let characters = setup.characters(vec![(7, "Seven".into())]);
    assert!(characters.check_all().await.is_empty());

    assert_eq!(
        characters.list(),
        vec![state(7, "Seven", CharacterStatus::Ok)]
    );
}

#[tokio::test]
async fn a_character_logged_in_before_public_data_was_asked_for_needs_no_new_login() {
    let setup = Setup::new().await;
    let old_login = setup
        .sso
        .issue_earlier_login(7, "Seven", &SCOPES_BEFORE_PUBLIC_DATA);
    setup.keychain.save(7, &old_login).unwrap();
    setup
        .sso
        .set_character(7, FakeCharacter::in_space(31000001));
    let characters = setup.characters(vec![(7, "Seven".into())]);

    characters.check_all().await;
    let polled = Poller::new(setup.sso.esi_config())
        .poll(&characters, std::time::SystemTime::now())
        .await;

    assert_eq!(
        characters.list(),
        vec![state(7, "Seven", CharacterStatus::Ok)]
    );
    assert_eq!(polled.answers[0].solar_system_id, 31000001);
    assert!(setup.sso.opened_urls().is_empty(), "no login was asked for");
}

#[tokio::test]
async fn a_revoked_refresh_token_shows_token_expired_until_logging_in_again() {
    let setup = Setup::new().await;
    setup.sso.will_log_in(7, "Seven");
    setup.characters(vec![]).login().await.unwrap();
    setup.sso.revoke(7);

    let characters = setup.characters(vec![(7, "Seven".into())]);
    characters.check_all().await;
    assert_eq!(
        characters.list(),
        vec![state(7, "Seven", CharacterStatus::TokenExpired)]
    );

    setup.sso.will_log_in(7, "Seven");
    characters.login().await.unwrap();
    assert_eq!(
        characters.list(),
        vec![state(7, "Seven", CharacterStatus::Ok)]
    );
}

#[tokio::test]
async fn a_character_without_a_keychain_entry_shows_token_expired() {
    let setup = Setup::new().await;
    let characters = setup.characters(vec![(7, "Seven".into())]);

    characters.check_all().await;

    assert_eq!(
        characters.list(),
        vec![state(7, "Seven", CharacterStatus::TokenExpired)]
    );
}

#[tokio::test]
async fn sso_being_down_shows_an_esi_error_with_a_retry_time() {
    let setup = Setup::new().await;
    setup.sso.will_log_in(7, "Seven");
    setup.characters(vec![]).login().await.unwrap();
    setup.sso.set_down(true);

    let characters = setup.characters(vec![(7, "Seven".into())]);
    let before = polarized_esi::fake::now_secs() * 1000;
    characters.check_all().await;

    let [
        CharacterState {
            status: CharacterStatus::EsiError { since, retry_at },
            ..
        },
    ] = characters.list()[..]
    else {
        panic!("expected an ESI error: {:?}", characters.list());
    };
    assert!(since >= before);
    assert!(retry_at > since);

    // It is still down: the retry moves, and the start of the outage stays.
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    characters.check_all().await;
    let [
        CharacterState {
            status:
                CharacterStatus::EsiError {
                    since: still,
                    retry_at: later,
                },
            ..
        },
    ] = characters.list()[..]
    else {
        panic!("expected an ESI error: {:?}", characters.list());
    };
    assert_eq!(still, since);
    assert!(later > retry_at);
}

#[tokio::test]
async fn a_rotated_refresh_token_replaces_the_old_one_in_the_keychain() {
    let setup = Setup::new().await;
    setup.sso.will_log_in(7, "Seven");
    setup.characters(vec![]).login().await.unwrap();

    let characters = setup.characters(vec![(7, "Seven".into())]);
    characters.check_all().await;

    let stored = setup.keychain.load(7).unwrap().unwrap();
    assert_eq!(
        Some(stored.secret().to_string()),
        setup.sso.refresh_tokens_issued().pop()
    );
}

#[tokio::test]
async fn an_access_token_is_handed_out_for_a_logged_in_character() {
    let setup = Setup::new().await;
    setup.sso.will_log_in(7, "Seven");
    let characters = setup.characters(vec![]);
    characters.login().await.unwrap();

    let token = characters.access_token(7).await.unwrap();

    let verified = polarized_esi::jwt::verify(
        token.secret(),
        &polarized_esi::jwt::Jwks::parse(polarized_esi::fake::JWKS).unwrap(),
        FakeSso::CLIENT_ID,
    )
    .unwrap();
    assert_eq!(verified.character_id, 7);
}

#[tokio::test]
async fn an_older_login_s_callback_gets_an_error_page_and_the_login_carries_on() {
    let setup = Setup::new().await;
    let characters = Characters::new(
        setup.sso.config(),
        setup.keychain.clone(),
        Arc::new(setup.sso.browser_with_an_older_login_tab()),
        vec![],
    );
    setup.sso.will_log_in(7, "Seven");

    let logged_in = characters.login().await.unwrap();

    assert_eq!(logged_in, state(7, "Seven", CharacterStatus::Ok));
    let responses = setup.sso.wait_for_callback_responses(2).await;
    let (older, current) = (&responses[0], &responses[1]);
    assert_eq!(older.status, 400);
    assert!(older.page.contains("older login"), "{}", older.page);
    assert_eq!(current.status, 200);
}

#[tokio::test]
async fn a_login_that_only_gets_older_logins_callbacks_times_out_naming_them() {
    let setup = Setup::new().await;
    let mut config = setup.sso.config();
    config.login_timeout = std::time::Duration::from_millis(500);
    let characters = Characters::new(
        config,
        setup.keychain.clone(),
        Arc::new(setup.sso.browser_with_only_an_older_login()),
        vec![],
    );
    setup.sso.will_log_in(7, "Seven");

    let err = characters.login().await.unwrap_err();

    assert!(matches!(err, LoginError::StateMismatch), "{err:?}");
    let message = err.to_string();
    assert!(message.contains("timed out"), "{message}");
    assert!(message.contains("older login"), "{message}");
    assert_eq!(
        setup.sso.wait_for_callback_responses(1).await[0].status,
        400
    );
    assert!(characters.list().is_empty());
    assert!(setup.keychain.load(7).unwrap().is_none());
}

#[tokio::test]
async fn a_login_the_browser_never_returns_from_times_out() {
    let setup = Setup::new().await;
    let mut config = setup.sso.config();
    config.login_timeout = std::time::Duration::from_millis(200);
    let characters = Characters::new(
        config,
        setup.keychain.clone(),
        Arc::new(setup.sso.browser_that_never_returns()),
        vec![],
    );

    let err = characters.login().await.unwrap_err();

    assert!(matches!(err, LoginError::TimedOut), "{err:?}");
}

#[tokio::test]
async fn a_login_the_user_declines_fails_with_sso_s_reason() {
    let setup = Setup::new().await;
    let characters = Characters::new(
        setup.sso.config(),
        setup.keychain.clone(),
        Arc::new(setup.sso.browser_that_declines()),
        vec![],
    );

    let err = characters.login().await.unwrap_err();

    assert!(matches!(err, LoginError::Denied(_)), "{err:?}");
}

#[tokio::test]
async fn a_busy_callback_port_fails_with_an_error_naming_the_port() {
    let setup = Setup::new().await;
    let busy = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = busy.local_addr().unwrap().port();
    let mut config = setup.sso.config();
    config.callback_port = port;
    let characters = Characters::new(
        config,
        setup.keychain.clone(),
        Arc::new(setup.sso.browser()),
        vec![],
    );

    let err = characters.login().await.unwrap_err();

    assert!(
        matches!(err, LoginError::PortInUse { port: p } if p == port),
        "{err:?}"
    );
    let message = err.to_string();
    assert!(message.contains(&port.to_string()), "{message}");
    assert!(message.contains("another program"), "{message}");
    assert!(setup.sso.opened_urls().is_empty());
}

#[tokio::test]
async fn a_new_login_cancels_one_still_waiting_for_the_browser() {
    let setup = Setup::new().await;
    let characters = Arc::new(Characters::new(
        setup.sso.config(),
        setup.keychain.clone(),
        Arc::new(setup.sso.browser_that_never_returns()),
        vec![],
    ));
    let first = tokio::spawn({
        let characters = characters.clone();
        async move { characters.login().await }
    });
    while setup.sso.opened_urls().is_empty() {
        tokio::task::yield_now().await;
    }

    let second = tokio::spawn({
        let characters = characters.clone();
        async move { characters.login().await }
    });
    let first = first.await.unwrap();

    assert!(matches!(first, Err(LoginError::Cancelled)), "{first:?}");
    while setup.sso.opened_urls().len() < 2 {
        tokio::task::yield_now().await;
    }
    second.abort();
}

/// Waits until `done` holds, yielding to other tasks.
async fn until(mut done: impl FnMut() -> bool) {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while !done() {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("timed out");
}

#[tokio::test]
async fn a_login_waiting_on_a_keychain_prompt_says_so() {
    let setup = Setup::new().await;
    let keychain = Arc::new(PromptingKeychain::default());
    let characters = Arc::new(Characters::new(
        setup.sso.config(),
        keychain.clone(),
        Arc::new(setup.sso.browser()),
        vec![],
    ));
    assert_eq!(characters.login_phase(), None);
    setup.sso.will_log_in(7, "Seven");

    let login = tokio::spawn({
        let characters = characters.clone();
        async move { characters.login().await }
    });
    until(|| keychain.waiting() == 1).await;

    assert_eq!(characters.login_phase(), Some(LoginPhase::SavingToKeychain));
    keychain.answer();
    let logged_in = login.await.unwrap().unwrap();
    assert_eq!(logged_in, state(7, "Seven", CharacterStatus::Ok));
    assert_eq!(characters.login_phase(), None);
}

#[tokio::test]
async fn a_login_waiting_on_a_keychain_prompt_can_be_cancelled_and_stores_nothing() {
    let setup = Setup::new().await;
    let keychain = Arc::new(PromptingKeychain::default());
    let characters = Arc::new(Characters::new(
        setup.sso.config(),
        keychain.clone(),
        Arc::new(setup.sso.browser()),
        vec![],
    ));
    setup.sso.will_log_in(7, "Seven");
    let login = tokio::spawn({
        let characters = characters.clone();
        async move { characters.login().await }
    });
    until(|| keychain.waiting() == 1).await;

    assert!(characters.cancel_login());

    let cancelled = login.await.unwrap();
    assert!(
        matches!(cancelled, Err(LoginError::Cancelled)),
        "{cancelled:?}"
    );
    assert_eq!(characters.login_phase(), None);
    assert!(characters.list().is_empty());
    // The prompt is answered after all: the token that went in comes out.
    keychain.answer();
    until(|| keychain.saves() == 1).await;
    until(|| keychain.load(7).unwrap().is_none()).await;
    assert!(characters.list().is_empty());
    assert!(!characters.cancel_login());
}

#[tokio::test]
async fn a_new_login_cancels_one_waiting_on_a_keychain_prompt() {
    let setup = Setup::new().await;
    let keychain = Arc::new(PromptingKeychain::default());
    let characters = Arc::new(Characters::new(
        setup.sso.config(),
        keychain.clone(),
        Arc::new(setup.sso.browser()),
        vec![],
    ));
    setup.sso.will_log_in(7, "Seven");
    let first = tokio::spawn({
        let characters = characters.clone();
        async move { characters.login().await }
    });
    until(|| keychain.waiting() == 1).await;

    setup.sso.will_log_in(7, "Seven");
    let second = tokio::spawn({
        let characters = characters.clone();
        async move { characters.login().await }
    });

    let first = first.await.unwrap();
    assert!(matches!(first, Err(LoginError::Cancelled)), "{first:?}");
    // The second login gets its turn at the keychain once the prompt is
    // answered, after the first one's token is taken out again.
    keychain.answer();
    let second = second.await.unwrap().unwrap();
    assert_eq!(second, state(7, "Seven", CharacterStatus::Ok));
    assert_eq!(characters.list(), vec![second]);
    assert_eq!(
        keychain.load(7).unwrap().map(|t| t.secret().to_string()),
        setup.sso.refresh_tokens_issued().pop()
    );
    assert_eq!(characters.login_phase(), None);
}

#[tokio::test]
async fn a_login_waiting_for_the_browser_says_so() {
    let setup = Setup::new().await;
    let characters = Arc::new(Characters::new(
        setup.sso.config(),
        setup.keychain.clone(),
        Arc::new(setup.sso.browser_that_never_returns()),
        vec![],
    ));

    let login = tokio::spawn({
        let characters = characters.clone();
        async move { characters.login().await }
    });
    until(|| !setup.sso.opened_urls().is_empty()).await;

    assert_eq!(
        characters.login_phase(),
        Some(LoginPhase::WaitingForBrowser)
    );
    login.abort();
}

#[cfg(all(
    unix,
    not(any(target_os = "macos", target_os = "ios", target_os = "android"))
))]
#[test]
fn a_login_without_a_keychain_service_says_what_to_start_and_to_log_in_again() {
    let err = LoginError::Keychain(KeychainError::Unavailable(
        "No default store has been set, so cannot search or create entries".into(),
    ));

    assert_eq!(
        err.to_string(),
        "the character wasn't logged in, because its login couldn't be saved: no keychain \
         service is running; Polarized keeps logins in a Secret Service provider such as \
         GNOME Keyring, KWallet, or KeePassXC with Secret Service integration enabled, so \
         start one and unlock it, then log in again"
    );
}

#[test]
fn a_login_with_a_locked_keychain_says_to_unlock_it_and_log_in_again() {
    let err = LoginError::Keychain(KeychainError::Locked(
        "Couldn't access platform storage: SS Error: object locked".into(),
    ));

    assert_eq!(
        err.to_string(),
        "the character wasn't logged in, because its login couldn't be saved: the OS keychain \
         is locked, or its unlock prompt was dismissed; unlock it, or accept its prompt when \
         it shows, then log in again"
    );
}

#[test]
fn a_login_the_keychain_fails_to_save_says_to_log_in_again() {
    let err = LoginError::Keychain(KeychainError::Failed("Platform failure: disk full".into()));

    assert_eq!(
        err.to_string(),
        "the character wasn't logged in, because its login couldn't be saved: the OS keychain \
         failed: Platform failure: disk full; fix that, then log in again"
    );
}

#[test]
fn tokens_never_show_in_debug_output() {
    let token = polarized_esi::RefreshToken::new("very-secret-refresh".into());
    assert!(!format!("{token:?}").contains("very-secret"));
    let token = polarized_esi::AccessToken::new("very-secret-access".into());
    assert!(!format!("{token:?}").contains("very-secret"));
}

/// What the end-to-end tests do from another process: steer the fake over
/// HTTP and log in through its authorize page with a plain HTTP browser.
#[tokio::test]
async fn a_login_through_the_fakes_authorize_page_works_from_another_process() {
    let sso = FakeSso::start().await;
    let base = sso.url();
    let characters = Characters::new(
        polarized_esi::fake::sso_config_at(&base),
        Arc::new(MemoryKeychain::default()),
        Arc::new(polarized_esi::fake::HttpBrowser),
        vec![],
    );
    let client = reqwest::Client::new();
    for (path, form) in [
        (
            "fake/will-log-in",
            vec![("id", "2112625428"), ("name", "Arr Glarks")],
        ),
        (
            "fake/character",
            vec![("id", "2112625428"), ("system", "31000005")],
        ),
    ] {
        let url = base.join(path).unwrap();
        let response = client.post(url).form(&form).send().await.unwrap();
        assert!(
            response.status().is_success(),
            "{path}: {}",
            response.status()
        );
    }

    let logged_in = characters.login().await.unwrap();

    assert_eq!(
        logged_in,
        state(2112625428, "Arr Glarks", CharacterStatus::Ok)
    );
    let poller = polarized_esi::Poller::new(polarized_esi::fake::esi_config_at(&base));
    poller.poll(&characters, std::time::SystemTime::now()).await;
    assert_eq!(
        poller.presence(2112625428).and_then(|p| p.solar_system_id),
        Some(31000005)
    );
}
