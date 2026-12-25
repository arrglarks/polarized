//! A character's gate login: a second, scopeless EVE login, kept apart from
//! the tracking login (ADR 0014).

use std::collections::BTreeMap;
use std::sync::Arc;

use polarized_esi::fake::{FakeSso, MemoryKeychain};
use polarized_esi::{Characters, GateVerifier, Keychain, LoginError, TokenError};

struct Setup {
    sso: FakeSso,
    keychain: Arc<MemoryKeychain>,
}

impl Setup {
    /// A fake SSO, and character 7 "Seven" logged in for tracking.
    async fn new() -> Self {
        let setup = Self {
            sso: FakeSso::start().await,
            keychain: Arc::new(MemoryKeychain::default()),
        };
        setup.sso.will_log_in(7, "Seven");
        setup.characters(vec![]).login().await.unwrap();
        setup
    }

    fn characters(&self, known: Vec<(u64, String)>) -> Characters {
        Characters::new(
            self.sso.config(),
            self.keychain.clone(),
            Arc::new(self.sso.browser()),
            known,
        )
    }

    fn seven(&self) -> Characters {
        self.characters(vec![(7, "Seven".into())])
    }
}

#[tokio::test]
async fn a_gate_login_asks_sso_for_no_scopes_on_the_same_client_with_pkce() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    setup.sso.will_log_in(7, "Seven");

    characters.gate_login(7).await.unwrap();

    let url = setup.sso.opened_urls().pop().unwrap();
    let query: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
    assert!(!query.contains_key("scope"), "{url}");
    assert_eq!(query["client_id"], FakeSso::CLIENT_ID);
    assert_eq!(query["response_type"], "code");
    assert_eq!(query["code_challenge_method"], "S256");
}

#[tokio::test]
async fn a_gate_login_hands_out_tokens_that_pass_a_peers_gate_check() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    setup.sso.will_log_in(7, "Seven");
    characters.gate_login(7).await.unwrap();

    let token = characters.gate_token(7).await.unwrap();

    let verified = GateVerifier::new(&setup.sso.config())
        .session()
        .check(token.secret())
        .await
        .unwrap();
    assert_eq!(verified.character_id, 7);
}

#[tokio::test]
async fn a_gate_token_comes_with_its_expiry_for_renewing_it_in_time() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    setup.sso.will_log_in(7, "Seven");
    characters.gate_login(7).await.unwrap();

    let (token, expires_at) = characters.gate_token_expiring(7).await.unwrap();

    let verified = GateVerifier::new(&setup.sso.config())
        .session()
        .check(token.secret())
        .await
        .unwrap();
    assert_eq!(expires_at, verified.expires_at);
}

#[tokio::test]
async fn the_gate_login_is_stored_apart_from_the_tracking_login() {
    let setup = Setup::new().await;
    let tracking = setup.keychain.load(7).unwrap().unwrap();
    let characters = setup.seven();
    setup.sso.will_log_in(7, "Seven");

    characters.gate_login(7).await.unwrap();

    assert_eq!(setup.keychain.load(7).unwrap(), Some(tracking.clone()));
    let gate = setup.keychain.load_gate(7).unwrap().unwrap();
    assert_ne!(gate, tracking);
    assert!(characters.has_gate_login(7).await.unwrap());
    // The tracking login still hands out its own, scoped tokens.
    let access = characters.access_token(7).await.unwrap();
    assert!(
        GateVerifier::new(&setup.sso.config())
            .session()
            .check(access.secret())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_gate_login_after_a_restart_is_refreshed_without_the_browser() {
    let setup = Setup::new().await;
    setup.sso.will_log_in(7, "Seven");
    setup.seven().gate_login(7).await.unwrap();
    let opened = setup.sso.opened_urls().len();

    let characters = setup.seven();
    let token = characters.gate_token(7).await.unwrap();

    assert_eq!(setup.sso.opened_urls().len(), opened);
    GateVerifier::new(&setup.sso.config())
        .session()
        .check(token.secret())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_character_without_a_gate_login_has_no_gate_token() {
    let setup = Setup::new().await;
    let characters = setup.seven();

    assert!(!characters.has_gate_login(7).await.unwrap());
    assert_eq!(
        characters.gate_token(7).await.unwrap_err(),
        TokenError::Expired
    );
    assert_eq!(
        characters.gate_token(8).await.unwrap_err(),
        TokenError::UnknownCharacter
    );
}

#[tokio::test]
async fn logging_a_character_out_removes_its_gate_login() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    setup.sso.will_log_in(7, "Seven");
    characters.gate_login(7).await.unwrap();

    characters.logout(7).await.unwrap();

    assert!(setup.keychain.load_gate(7).unwrap().is_none());
    assert!(setup.keychain.load(7).unwrap().is_none());
}

#[tokio::test]
async fn a_gate_login_as_another_character_is_refused_and_stores_nothing() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    setup.sso.will_log_in(8, "Eight");

    let err = characters.gate_login(7).await.unwrap_err();

    assert!(
        matches!(
            err,
            LoginError::WrongCharacter {
                expected: 7,
                got: 8
            }
        ),
        "{err:?}"
    );
    assert!(setup.keychain.load_gate(7).unwrap().is_none());
    assert!(setup.keychain.load_gate(8).unwrap().is_none());
}

#[tokio::test]
async fn a_gate_login_needs_a_logged_in_character() {
    let setup = Setup::new().await;
    let characters = setup.seven();

    let err = characters.gate_login(8).await.unwrap_err();

    assert!(matches!(err, LoginError::UnknownCharacter), "{err:?}");
    assert_eq!(setup.sso.opened_urls().len(), 1, "only the tracking login");
}

#[tokio::test]
async fn a_revoked_gate_login_is_forgotten() {
    let setup = Setup::new().await;
    setup.sso.will_log_in(7, "Seven");
    setup.seven().gate_login(7).await.unwrap();
    let characters = setup.seven();
    setup.sso.revoke_gate(7);

    assert_eq!(
        characters.gate_token_expiring(7).await.unwrap_err(),
        TokenError::Expired
    );

    assert!(!characters.has_gate_login(7).await.unwrap());
    assert!(setup.keychain.load_gate(7).unwrap().is_none());
    // The tracking login is another login, and stays.
    assert!(characters.access_token(7).await.is_ok());
}

#[tokio::test]
async fn a_gate_login_is_kept_while_sso_is_unreachable() {
    let setup = Setup::new().await;
    setup.sso.will_log_in(7, "Seven");
    setup.seven().gate_login(7).await.unwrap();
    let characters = setup.seven();
    setup.sso.set_down(true);

    assert!(matches!(
        characters.gate_token_expiring(7).await.unwrap_err(),
        TokenError::Failed(_)
    ));

    assert!(characters.has_gate_login(7).await.unwrap());
    setup.sso.set_down(false);
    assert!(characters.gate_token(7).await.is_ok());
}

#[tokio::test]
async fn a_character_logged_in_again_elsewhere_uses_its_new_gate_login() {
    let setup = Setup::new().await;
    let running = setup.seven();
    setup.sso.will_log_in(7, "Seven");
    running.gate_login(7).await.unwrap();
    running.gate_token(7).await.unwrap();
    // Another process sharing the keychain logs it in again; SSO now
    // names it differently, which only the new login's tokens say.
    setup.sso.will_log_in(7, "Seven Renamed");
    setup.seven().gate_login(7).await.unwrap();

    running.add_known(7, "Seven Renamed".into());
    let token = running.gate_token(7).await.unwrap();

    assert!(
        claims(token.secret()).contains("Seven Renamed"),
        "the old login's cached token was used"
    );
}

/// A JWT's claims, as JSON text.
fn claims(jwt: &str) -> String {
    use base64::Engine;
    let payload = jwt.split('.').nth(1).unwrap();
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .unwrap();
    String::from_utf8(bytes).unwrap()
}
