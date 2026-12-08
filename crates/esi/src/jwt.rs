//! Verifying EVE SSO access tokens, which are JWTs signed with a key from
//! CCP's JWKS (`https://login.eveonline.com/oauth/jwks`).
//!
//! A token is accepted only if its signature checks out against the key its
//! header names, its issuer is EVE SSO, its audience holds both our client ID
//! and `"EVE Online"`, it hasn't expired (60 s leeway), and its subject is a
//! character.

use std::fmt;

use jsonwebtoken::errors::ErrorKind;
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;

/// The issuers EVE SSO puts in tokens; CCP documents both.
pub const ISSUERS: [&str; 2] = ["https://login.eveonline.com", "login.eveonline.com"];

/// The audience every EVE SSO access token carries besides the client ID.
pub const EVE_AUDIENCE: &str = "EVE Online";

/// Signature algorithms CCP's JWKS uses. Anything else is refused.
const ALGORITHMS: [Algorithm; 2] = [Algorithm::RS256, Algorithm::ES256];

/// A parsed JSON Web Key Set.
#[derive(Debug, Clone)]
pub struct Jwks(JwkSet);

impl Jwks {
    pub fn parse(json: &str) -> Result<Self, JwtError> {
        serde_json::from_str(json)
            .map(Self)
            .map_err(|e| JwtError::Malformed(format!("JWKS: {e}")))
    }
}

/// What a verified access token says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedToken {
    pub character_id: u64,
    pub name: String,
    /// Unix seconds.
    pub expires_at: i64,
}

/// Why a token was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JwtError {
    /// Not a JWT, or one this code can't read.
    Malformed(String),
    /// The header names a key the JWKS doesn't have. CCP may have rotated
    /// keys: fetch the JWKS again and retry once.
    UnknownKey,
    UnsupportedAlgorithm,
    BadSignature,
    WrongIssuer,
    WrongAudience,
    Expired,
    /// The subject isn't `CHARACTER:EVE:<id>`.
    NotACharacter,
}

impl fmt::Display for JwtError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(why) => write!(f, "the access token can't be read: {why}"),
            Self::UnknownKey => f.write_str("the access token is signed by an unknown key"),
            Self::UnsupportedAlgorithm => {
                f.write_str("the access token uses an unsupported algorithm")
            }
            Self::BadSignature => f.write_str("the access token's signature is invalid"),
            Self::WrongIssuer => f.write_str("the access token wasn't issued by EVE SSO"),
            Self::WrongAudience => f.write_str("the access token is for another application"),
            Self::Expired => f.write_str("the access token has expired"),
            Self::NotACharacter => f.write_str("the access token isn't for a character"),
        }
    }
}

impl std::error::Error for JwtError {}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    name: String,
    exp: i64,
    aud: Audience,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
    One(String),
    Many(Vec<String>),
}

impl Audience {
    fn contains(&self, value: &str) -> bool {
        match self {
            Self::One(a) => a == value,
            Self::Many(all) => all.iter().any(|a| a == value),
        }
    }
}

/// Verifies `token` against `jwks` for our `client_id`.
pub fn verify(token: &str, jwks: &Jwks, client_id: &str) -> Result<VerifiedToken, JwtError> {
    let header =
        jsonwebtoken::decode_header(token).map_err(|e| JwtError::Malformed(e.to_string()))?;
    if !ALGORITHMS.contains(&header.alg) {
        return Err(JwtError::UnsupportedAlgorithm);
    }
    let kid = header.kid.ok_or(JwtError::UnknownKey)?;
    let jwk = jwks.0.find(&kid).ok_or(JwtError::UnknownKey)?;
    let key = DecodingKey::from_jwk(jwk).map_err(|e| JwtError::Malformed(format!("JWK: {e}")))?;

    let mut validation = Validation::new(header.alg);
    validation.set_issuer(&ISSUERS);
    validation.set_audience(&[client_id]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    let claims = jsonwebtoken::decode::<Claims>(token, &key, &validation)
        .map_err(|e| match e.kind() {
            ErrorKind::InvalidSignature => JwtError::BadSignature,
            ErrorKind::InvalidIssuer => JwtError::WrongIssuer,
            ErrorKind::InvalidAudience => JwtError::WrongAudience,
            ErrorKind::ExpiredSignature => JwtError::Expired,
            ErrorKind::InvalidAlgorithm => JwtError::UnsupportedAlgorithm,
            _ => JwtError::Malformed(e.to_string()),
        })?
        .claims;
    if !claims.aud.contains(EVE_AUDIENCE) {
        return Err(JwtError::WrongAudience);
    }
    let character_id = claims
        .sub
        .strip_prefix("CHARACTER:EVE:")
        .and_then(|id| id.parse().ok())
        .ok_or(JwtError::NotACharacter)?;
    Ok(VerifiedToken {
        character_id,
        name: claims.name,
        expires_at: claims.exp,
    })
}
