//! Gate tokens: the access tokens a peer shows to prove a character, which
//! carry no scopes or only `publicData` (ADR 0014).

use polarized_esi::fake::{self, Claims};
use polarized_esi::jwt::{self, Jwks, JwtError};

const CLIENT_ID: &str = "test-client";

fn jwks() -> Jwks {
    Jwks::parse(fake::JWKS).unwrap()
}

#[test]
fn a_gate_token_names_the_character_and_its_owner() {
    let token = Claims::gate(CLIENT_ID, 2112625428, "Arr Glarks").sign();

    let verified = jwt::verify_gate(&token, &jwks(), CLIENT_ID).unwrap();

    assert_eq!(verified.character_id, 2112625428);
    assert_eq!(verified.owner, "owner-2112625428");
}

#[test]
fn a_tracking_token_with_location_scopes_is_refused() {
    let token = Claims::new(CLIENT_ID, 1, "A").sign();

    assert_eq!(
        jwt::verify_gate(&token, &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::Scoped
    );
}

#[test]
fn an_empty_or_null_scope_claim_counts_as_no_scopes() {
    for empty in [
        serde_json::json!(""),
        serde_json::json!([]),
        serde_json::json!(null),
    ] {
        let mut claims = Claims::gate(CLIENT_ID, 1, "A");
        claims.scp = Some(empty.clone());

        assert!(
            jwt::verify_gate(&claims.sign(), &jwks(), CLIENT_ID).is_ok(),
            "{empty}"
        );
    }
}

#[test]
fn a_token_that_carries_only_public_data_passes() {
    // EVE SSO sends a single scope as a string; a list is allowed too.
    for only in [
        serde_json::json!("publicData"),
        serde_json::json!(["publicData"]),
    ] {
        let mut claims = Claims::gate(CLIENT_ID, 2112625428, "Arr Glarks");
        claims.scp = Some(only.clone());

        let verified = jwt::verify_gate(&claims.sign(), &jwks(), CLIENT_ID);

        assert_eq!(verified.map(|v| v.character_id), Ok(2112625428), "{only}");
    }
}

#[test]
fn any_other_scope_is_refused_even_next_to_public_data() {
    for scp in [
        serde_json::json!("esi-location.read_online.v1"),
        serde_json::json!(["esi-location.read_online.v1"]),
        serde_json::json!("publicData esi-location.read_location.v1"),
        serde_json::json!("esi-location.read_location.v1 publicData"),
        serde_json::json!(["publicData", "esi-location.read_location.v1"]),
        serde_json::json!(["esi-location.read_location.v1", "publicData"]),
        serde_json::json!(["publicData esi-location.read_location.v1"]),
        serde_json::json!("publicdata"),
        serde_json::json!({ "publicData": true }),
        serde_json::json!(true),
    ] {
        let mut claims = Claims::gate(CLIENT_ID, 1, "A");
        claims.scp = Some(scp.clone());

        assert_eq!(
            jwt::verify_gate(&claims.sign(), &jwks(), CLIENT_ID).unwrap_err(),
            JwtError::Scoped,
            "{scp}"
        );
    }
}

#[test]
fn a_gate_token_up_to_a_minute_past_expiry_passes_and_later_is_refused() {
    let mut claims = Claims::gate(CLIENT_ID, 1, "A");
    claims.exp = fake::now_secs() - 30;
    assert!(jwt::verify_gate(&claims.sign(), &jwks(), CLIENT_ID).is_ok());

    claims.exp = fake::now_secs() - 90;
    assert_eq!(
        jwt::verify_gate(&claims.sign(), &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::Expired
    );
}

#[test]
fn a_gate_token_is_checked_like_any_token() {
    let mut wrong_issuer = Claims::gate(CLIENT_ID, 1, "A");
    wrong_issuer.iss = "https://evil.example".into();
    let mut bare_issuer = Claims::gate(CLIENT_ID, 1, "A");
    bare_issuer.iss = "login.eveonline.com".into();
    let mut not_eve = Claims::gate(CLIENT_ID, 1, "A");
    not_eve.aud = vec![CLIENT_ID.into()];

    let verify = |token: String| jwt::verify_gate(&token, &jwks(), CLIENT_ID);
    assert!(verify(bare_issuer.sign()).is_ok());
    assert_eq!(
        verify(wrong_issuer.sign()).unwrap_err(),
        JwtError::WrongIssuer
    );
    assert_eq!(verify(not_eve.sign()).unwrap_err(), JwtError::WrongAudience);
    assert_eq!(
        verify(Claims::gate("someone-else", 1, "A").sign()).unwrap_err(),
        JwtError::WrongAudience
    );
    assert_eq!(
        verify(Claims::gate(CLIENT_ID, 1, "A").sign_with_other_key()).unwrap_err(),
        JwtError::BadSignature
    );
}

mod checking_a_peers_token {
    use polarized_esi::fake::{Claims, FakeSso};
    use polarized_esi::jwt::JwtError;
    use polarized_esi::{GateTokenError, GateVerifier};

    const CLIENT_ID: &str = FakeSso::CLIENT_ID;

    #[tokio::test]
    async fn a_gate_token_passes_and_the_jwks_is_fetched_once() {
        let sso = FakeSso::start().await;
        let verifier = GateVerifier::new(&sso.config());
        let session = verifier.session();

        let first = session
            .check(&Claims::gate(CLIENT_ID, 7, "Seven").sign())
            .await
            .unwrap();
        session
            .check(&Claims::gate(CLIENT_ID, 8, "Eight").sign())
            .await
            .unwrap();
        verifier
            .session()
            .check(&Claims::gate(CLIENT_ID, 9, "Nine").sign())
            .await
            .unwrap();

        assert_eq!(first.character_id, 7);
        assert_eq!(first.owner, "owner-7");
        assert_eq!(sso.jwks_fetches(), 1);
    }

    #[tokio::test]
    async fn an_unknown_key_fetches_the_jwks_again() {
        let sso = FakeSso::start().await;
        let session = GateVerifier::new(&sso.config()).session();
        session
            .check(&Claims::gate(CLIENT_ID, 7, "Seven").sign())
            .await
            .unwrap();
        let mut rotated = Claims::gate(CLIENT_ID, 7, "Seven");
        rotated.kid = "rotated-key".into();

        let err = session.check(&rotated.sign()).await.unwrap_err();

        assert_eq!(err, GateTokenError::BadToken(JwtError::UnknownKey));
        assert_eq!(sso.jwks_fetches(), 2);
    }

    #[tokio::test]
    async fn a_tracking_token_is_a_bad_token() {
        let sso = FakeSso::start().await;
        let session = GateVerifier::new(&sso.config()).session();

        let err = session
            .check(&Claims::new(CLIENT_ID, 7, "Seven").sign())
            .await
            .unwrap_err();

        assert_eq!(err, GateTokenError::BadToken(JwtError::Scoped));
    }

    #[tokio::test]
    async fn a_token_narrowed_to_public_data_passes_but_not_with_a_location_scope() {
        let sso = FakeSso::start().await;
        let session = GateVerifier::new(&sso.config()).session();
        let mut narrowed = Claims::gate(CLIENT_ID, 7, "Seven");
        narrowed.scp = Some("publicData".into());
        let mut with_location = narrowed.clone();
        with_location.scp = Some("publicData esi-location.read_location.v1".into());

        assert_eq!(
            session.check(&narrowed.sign()).await.unwrap().character_id,
            7
        );
        assert_eq!(
            session.check(&with_location.sign()).await.unwrap_err(),
            GateTokenError::BadToken(JwtError::Scoped)
        );
    }

    #[tokio::test]
    async fn a_new_owner_for_a_character_seen_this_session_is_refused() {
        let sso = FakeSso::start().await;
        let verifier = GateVerifier::new(&sso.config());
        let session = verifier.session();
        session
            .check(&Claims::gate(CLIENT_ID, 7, "Seven").sign())
            .await
            .unwrap();
        let mut sold = Claims::gate(CLIENT_ID, 7, "Seven");
        sold.owner = "someone-else".into();

        let err = session.check(&sold.sign()).await.unwrap_err();

        assert_eq!(err, GateTokenError::BadToken(JwtError::OwnerChanged));
        // The same owner still passes, and another session has seen no owner.
        session
            .check(&Claims::gate(CLIENT_ID, 7, "Seven").sign())
            .await
            .unwrap();
        assert_eq!(
            verifier.session().check(&sold.sign()).await.unwrap().owner,
            "someone-else"
        );
    }

    #[tokio::test]
    async fn a_refused_token_does_not_set_the_owner() {
        let sso = FakeSso::start().await;
        let session = GateVerifier::new(&sso.config()).session();
        let mut expired = Claims::gate(CLIENT_ID, 7, "Seven");
        expired.owner = "someone-else".into();
        expired.exp = polarized_esi::fake::now_secs() - 3600;
        assert!(session.check(&expired.sign()).await.is_err());

        session
            .check(&Claims::gate(CLIENT_ID, 7, "Seven").sign())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn an_unreachable_jwks_is_not_a_bad_token() {
        let sso = FakeSso::start().await;
        let mut config = sso.config();
        config.jwks_url = sso.url().join("no-such-jwks").unwrap();
        let session = GateVerifier::new(&config).session();

        let err = session
            .check(&Claims::gate(CLIENT_ID, 7, "Seven").sign())
            .await
            .unwrap_err();

        assert!(matches!(err, GateTokenError::Unreachable(_)), "{err:?}");
    }
}
