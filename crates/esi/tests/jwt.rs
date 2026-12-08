//! Access-token JWTs are verified against a JWKS: signature, issuer, audience
//! and expiry.

use polarized_esi::fake::{self, Claims};
use polarized_esi::jwt::{self, Jwks, JwtError};

const CLIENT_ID: &str = "test-client";

fn jwks() -> Jwks {
    Jwks::parse(fake::JWKS).unwrap()
}

#[test]
fn a_valid_token_names_the_character() {
    let token = Claims::new(CLIENT_ID, 2112625428, "Arr Glarks").sign();

    let verified = jwt::verify(&token, &jwks(), CLIENT_ID).unwrap();

    assert_eq!(verified.character_id, 2112625428);
    assert_eq!(verified.name, "Arr Glarks");
    assert!(verified.expires_at > fake::now_secs());
}

#[test]
fn both_issuer_spellings_ccp_uses_are_accepted() {
    let mut claims = Claims::new(CLIENT_ID, 1, "A");
    claims.iss = "login.eveonline.com".into();
    assert!(jwt::verify(&claims.sign(), &jwks(), CLIENT_ID).is_ok());
}

#[test]
fn a_token_for_another_client_is_refused() {
    let token = Claims::new("someone-else", 1, "A").sign();

    assert_eq!(
        jwt::verify(&token, &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::WrongAudience
    );
}

#[test]
fn a_token_not_also_for_eve_online_is_refused() {
    let mut claims = Claims::new(CLIENT_ID, 1, "A");
    claims.aud = vec![CLIENT_ID.into()];

    assert_eq!(
        jwt::verify(&claims.sign(), &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::WrongAudience
    );
}

#[test]
fn an_expired_token_is_refused() {
    let mut claims = Claims::new(CLIENT_ID, 1, "A");
    claims.exp = fake::now_secs() - 3600;

    assert_eq!(
        jwt::verify(&claims.sign(), &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::Expired
    );
}

#[test]
fn a_token_signed_by_another_key_is_refused() {
    let token = Claims::new(CLIENT_ID, 1, "A").sign_with_other_key();

    assert_eq!(
        jwt::verify(&token, &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::BadSignature
    );
}

#[test]
fn a_tampered_token_is_refused() {
    let token = Claims::new(CLIENT_ID, 1, "A").sign();
    let forged = Claims::new(CLIENT_ID, 2, "B").sign();
    let mut parts: Vec<&str> = token.split('.').collect();
    parts[1] = forged.split('.').nth(1).unwrap();

    assert_eq!(
        jwt::verify(&parts.join("."), &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::BadSignature
    );
}

#[test]
fn a_token_from_another_issuer_is_refused() {
    let mut claims = Claims::new(CLIENT_ID, 1, "A");
    claims.iss = "https://evil.example".into();

    assert_eq!(
        jwt::verify(&claims.sign(), &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::WrongIssuer
    );
}

#[test]
fn a_key_id_missing_from_the_jwks_is_reported_so_the_caller_can_refetch() {
    let mut claims = Claims::new(CLIENT_ID, 1, "A");
    claims.kid = "rotated-key".into();

    assert_eq!(
        jwt::verify(&claims.sign(), &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::UnknownKey
    );
}

#[test]
fn an_unsigned_token_is_refused() {
    // {"alg":"none","typ":"JWT"}
    let token = Claims::new(CLIENT_ID, 1, "A").sign();
    let payload = token.split('.').nth(1).unwrap();
    let unsigned = format!("eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.{payload}.");

    assert!(jwt::verify(&unsigned, &jwks(), CLIENT_ID).is_err());
}

#[test]
fn a_subject_that_is_not_a_character_is_refused() {
    let mut claims = Claims::new(CLIENT_ID, 1, "A");
    claims.sub = "CORPORATION:EVE:98000001".into();

    assert_eq!(
        jwt::verify(&claims.sign(), &jwks(), CLIENT_ID).unwrap_err(),
        JwtError::NotACharacter
    );
}
