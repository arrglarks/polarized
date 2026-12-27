//! Proving a character to peers (ADR 0014): with its tracking login, narrowed
//! to `publicData`, or with a gate login, a separate scopeless one.

use std::sync::Arc;

use polarized_esi::fake::{FakeSso, MemoryKeychain, PromptingKeychain, SCOPES_BEFORE_PUBLIC_DATA};
use polarized_esi::{CharacterStatus, Characters, GateVerifier, Keychain, TokenError};

struct Setup {
    sso: FakeSso,
    keychain: Arc<MemoryKeychain>,
}

impl Setup {
    /// A fake SSO, and character 7 "Seven" logged in for tracking.
    async fn new() -> Self {
        let setup = Self::logged_out().await;
        setup.sso.will_log_in(7, "Seven");
        setup.characters(vec![]).login().await.unwrap();
        setup
    }

    /// The same, with a login made before `publicData` was asked for.
    async fn with_an_older_login() -> Self {
        let setup = Self::logged_out().await;
        setup
            .sso
            .will_log_in_with_only(7, "Seven", &SCOPES_BEFORE_PUBLIC_DATA);
        setup.characters(vec![]).login().await.unwrap();
        setup
    }

    async fn logged_out() -> Self {
        Self {
            sso: FakeSso::start().await,
            keychain: Arc::new(MemoryKeychain::default()),
        }
    }

    /// Logs in Seven's gate login, as an earlier version of the app or an
    /// always-on member does.
    async fn gate_login(&self, characters: &Characters, name: &str) {
        self.sso.will_log_in(7, name);
        let (_paste, pasted) = tokio::sync::mpsc::channel(1);
        characters.add_gate_login(pasted).await.unwrap();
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
async fn a_gate_login_hands_out_tokens_that_pass_a_peers_gate_check() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    setup.gate_login(&characters, "Seven").await;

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
    setup.gate_login(&characters, "Seven").await;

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
    setup.gate_login(&characters, "Seven").await;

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
    setup.gate_login(&setup.seven(), "Seven").await;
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
async fn logging_a_character_out_removes_its_gate_login() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    setup.gate_login(&characters, "Seven").await;

    characters.logout(7).await.unwrap();

    assert!(setup.keychain.load_gate(7).unwrap().is_none());
    assert!(setup.keychain.load(7).unwrap().is_none());
}

#[tokio::test]
async fn a_revoked_gate_login_is_forgotten_and_the_tracking_login_takes_over() {
    let setup = Setup::new().await;
    setup.gate_login(&setup.seven(), "Seven").await;
    let characters = setup.seven();
    setup.sso.revoke_gate(7);

    let token = characters.gate_token(7).await.unwrap();

    assert!(!characters.has_gate_login(7).await.unwrap());
    assert!(claims(token.secret()).contains(r#""scp":"publicData""#));
    assert!(characters.access_token(7).await.is_ok());
}

#[tokio::test]
async fn with_its_gate_login_revoked_a_character_with_an_older_login_needs_another() {
    let setup = Setup::with_an_older_login().await;
    setup.gate_login(&setup.seven(), "Seven").await;
    let characters = setup.seven();
    assert!(characters.can_prove(7).await.unwrap());
    let mut proof = characters.watch_proof();
    setup.sso.revoke_gate(7);

    let refused = characters.gate_token(7).await.unwrap_err();

    assert_eq!(refused, TokenError::Expired);
    assert_eq!(proof.try_recv(), Ok(7));
    assert!(!characters.can_prove(7).await.unwrap());
    assert!(characters.access_token(7).await.is_ok(), "still tracked");
}

#[tokio::test]
async fn a_gate_login_is_kept_while_sso_is_unreachable() {
    let setup = Setup::new().await;
    setup.gate_login(&setup.seven(), "Seven").await;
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
    setup.gate_login(&running, "Seven").await;
    running.gate_token(7).await.unwrap();
    // Another process sharing the keychain logs it in again; SSO now
    // names it differently, which only the new login's tokens say.
    setup.gate_login(&setup.seven(), "Seven Renamed").await;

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

/// Checks `token` as a peer would, and returns the character it proves.
async fn proven(setup: &Setup, token: &polarized_esi::AccessToken) -> u64 {
    let verifier = GateVerifier::new(&setup.sso.config());
    let identity = verifier.session().check(token.secret()).await.unwrap();
    identity.character_id
}

#[tokio::test]
async fn a_tracking_login_with_public_data_gives_a_gate_token_with_no_second_login() {
    let setup = Setup::new().await;
    let characters = setup.seven();

    let token = characters.gate_token(7).await.unwrap();

    assert_eq!(proven(&setup, &token).await, 7);
    assert!(claims(token.secret()).contains(r#""scp":"publicData""#));
    assert_eq!(setup.sso.opened_urls().len(), 1, "only the tracking login");
}

#[tokio::test]
async fn a_gate_login_is_used_before_the_tracking_login() {
    let setup = Setup::new().await;
    setup.gate_login(&setup.seven(), "Seven").await;

    let token = setup.seven().gate_token(7).await.unwrap();

    assert_eq!(proven(&setup, &token).await, 7);
    assert!(!claims(token.secret()).contains("scp"));
}

#[tokio::test]
async fn a_character_with_an_older_login_can_be_proven_once_it_logs_in_again() {
    let setup = Setup::with_an_older_login().await;
    // After a restart, only EVE SSO can say what the login has.
    let characters = setup.seven();

    assert!(!characters.can_prove(7).await.unwrap());
    assert_eq!(
        characters.gate_token(7).await.unwrap_err(),
        TokenError::Expired
    );
    assert_eq!(characters.list()[0].status, CharacterStatus::Ok);
    assert!(characters.access_token(7).await.is_ok(), "still tracked");

    setup.sso.will_log_in(7, "Seven");
    characters.login().await.unwrap();

    assert!(characters.can_prove(7).await.unwrap());
    let token = characters.gate_token(7).await.unwrap();
    assert_eq!(proven(&setup, &token).await, 7);
}

#[tokio::test]
async fn a_character_not_logged_in_can_not_be_proven() {
    let setup = Setup::new().await;
    let characters = setup.seven();

    assert!(!characters.can_prove(8).await.unwrap());
    assert_eq!(
        characters.gate_token(8).await.unwrap_err(),
        TokenError::UnknownCharacter
    );
}

#[tokio::test]
async fn a_token_that_eve_sso_did_not_narrow_is_never_handed_out() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    setup.sso.never_narrow();

    let refused = characters.gate_token(7).await.unwrap_err();

    assert!(matches!(refused, TokenError::Failed(_)), "{refused:?}");
    // Its refresh token was replaced all the same, and the login works.
    assert!(setup.seven().access_token(7).await.is_ok());
}

#[tokio::test]
async fn gate_tokens_and_tracking_tokens_do_not_replace_each_other() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    let access = characters.access_token(7).await.unwrap();

    let gate = characters.gate_token(7).await.unwrap();

    assert!(characters.access_token(7).await.unwrap() == access);
    characters.check_all().await;
    assert!(characters.gate_token(7).await.unwrap() == gate);
    let access = characters.access_token(7).await.unwrap();
    assert!(claims(access.secret()).contains("esi-location.read_location.v1"));
}

#[tokio::test]
async fn a_new_refresh_token_from_either_use_is_kept_for_both() {
    let setup = Setup::new().await;

    // The fake replaces a tracking login's refresh token on every use, and
    // refuses the old one.
    setup.seven().gate_token(7).await.unwrap();
    setup.seven().access_token(7).await.unwrap();
    setup.seven().gate_token(7).await.unwrap();

    let stored = setup.keychain.load(7).unwrap().unwrap();
    let newest = setup.sso.refresh_tokens_issued().pop().unwrap();
    assert_eq!(stored.secret(), newest);
}

#[tokio::test]
async fn tokens_for_both_uses_can_be_asked_for_at_once() {
    let setup = Setup::new().await;
    // Every use refreshes first.
    setup.sso.set_access_token_lifetime(30);
    let characters = setup.seven();

    for _ in 0..5 {
        let (gate, access, _) = tokio::join!(
            characters.gate_token(7),
            characters.access_token(7),
            characters.check_all(),
        );
        assert!(gate.is_ok() && access.is_ok(), "{gate:?} {access:?}");
    }
    assert_eq!(characters.list()[0].status, CharacterStatus::Ok);
}

#[tokio::test]
async fn a_gate_token_nobody_waits_for_any_more_does_not_lose_the_login() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    characters.access_token(7).await.unwrap();
    setup.sso.hold_next_token_answer();
    // The runtime stops waiting while EVE SSO's answer, with a new refresh
    // token, is on its way.
    tokio::select! {
        _ = characters.gate_token(7) => panic!("the answer is held back"),
        () = setup.sso.wait_until_holding() => {}
    }
    setup.sso.send_held_answer();

    characters.check_all().await;

    assert_eq!(characters.list()[0].status, CharacterStatus::Ok);
}

#[tokio::test]
async fn a_refresh_that_ends_after_a_new_login_leaves_that_login_alone() {
    let setup = Setup::with_an_older_login().await;
    let characters = setup.seven();
    setup.sso.hold_next_token_answer();
    let log_in_meanwhile = async {
        setup.sso.wait_until_holding().await;
        setup.sso.will_log_in(7, "Seven");
        characters.login().await.unwrap();
        setup.sso.send_held_answer();
    };

    let (checked, ()) = tokio::join!(characters.check_all(), log_in_meanwhile);

    assert!(checked.is_empty());
    assert!(characters.can_prove(7).await.unwrap());
    let stored = setup.keychain.load(7).unwrap().unwrap();
    let newest = setup.sso.refresh_tokens_issued().pop().unwrap();
    assert_eq!(stored.secret(), newest);
}

#[tokio::test]
async fn a_revoked_tracking_login_is_found_by_asking_for_a_gate_token() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    assert!(characters.can_prove(7).await.unwrap());
    let mut proof = characters.watch_proof();
    setup.sso.revoke(7);

    let refused = characters.gate_token(7).await.unwrap_err();

    assert_eq!(refused, TokenError::Expired);
    assert_eq!(characters.list()[0].status, CharacterStatus::TokenExpired);
    assert_eq!(proof.try_recv(), Ok(7));
    assert!(!characters.can_prove(7).await.unwrap());
}

#[tokio::test]
async fn while_sso_is_unreachable_no_other_login_is_asked_for() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    let mut proof = characters.watch_proof();
    setup.sso.set_down(true);

    assert!(characters.can_prove(7).await.unwrap());
    let refused = characters.gate_token(7).await.unwrap_err();
    assert!(matches!(refused, TokenError::Failed(_)), "{refused:?}");
    assert!(proof.try_recv().is_err());

    setup.sso.set_down(false);
    assert!(characters.gate_token(7).await.is_ok());
}

#[tokio::test]
async fn a_cancelled_login_that_the_keychain_still_saved_can_prove_the_character() {
    let sso = FakeSso::start().await;
    let keychain = Arc::new(PromptingKeychain::default());
    let browser = Arc::new(sso.browser());
    let characters = Characters::new(sso.config(), keychain.clone(), browser, vec![]);
    keychain.answer();
    sso.will_log_in_with_only(7, "Seven", &SCOPES_BEFORE_PUBLIC_DATA);
    characters.login().await.unwrap();
    assert!(!characters.can_prove(7).await.unwrap());
    let mut proof = characters.watch_proof();
    keychain.prompt_again();
    sso.will_log_in(7, "Seven");
    let cancel = async {
        while keychain.waiting() == 0 {
            tokio::task::yield_now().await;
        }
        characters.cancel_login();
    };
    let (login, ()) = tokio::join!(characters.login(), cancel);
    login.unwrap_err();

    keychain.answer();

    let told = tokio::time::timeout(std::time::Duration::from_secs(20), proof.recv());
    assert_eq!(told.await.unwrap(), Ok(7));
    assert!(characters.can_prove(7).await.unwrap());
}

#[tokio::test]
async fn a_locked_keychain_is_no_reason_to_log_in_again() {
    let setup = Setup::new().await;
    let characters = setup.seven();
    setup.keychain.set_locked(true);
    assert_eq!(characters.check_all().await.len(), 1);
    assert!(characters.can_prove(7).await.is_err());
    assert!(matches!(
        characters.gate_token(7).await.unwrap_err(),
        TokenError::Failed(_)
    ));

    setup.keychain.set_locked(false);

    assert!(characters.can_prove(7).await.unwrap());
    assert!(characters.gate_token(7).await.is_ok());
    assert_eq!(characters.list()[0].status, CharacterStatus::Ok);
}
