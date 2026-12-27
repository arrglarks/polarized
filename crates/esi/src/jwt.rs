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

/// The one scope a gate token may carry. It opens nothing at ESI: no
/// operation there asks for it (ADR 0014).
pub const PUBLIC_DATA: &str = "publicData";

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
    /// What it grants: the scopes in `scp`, none if that is absent.
    pub scopes: Vec<String>,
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
    /// A gate token carries a scope other than [`PUBLIC_DATA`]: it could be
    /// a tracking token, which must never be shown to peers.
    Scoped,
    /// A token asked to be narrowed to [`PUBLIC_DATA`] carries anything
    /// else, such as every scope of its login.
    NotNarrowed,
    /// A gate token's `owner` differs from the one seen earlier for its
    /// character: the character changed hands.
    OwnerChanged,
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
            Self::Scoped => {
                write!(f, "the gate token carries scopes other than {PUBLIC_DATA}")
            }
            Self::NotNarrowed => {
                write!(f, "EVE SSO didn't narrow the token to {PUBLIC_DATA}")
            }
            Self::OwnerChanged => f.write_str("the character changed hands"),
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
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    scp: Option<serde_json::Value>,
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
    let (character_id, claims) = decode(token, jwks, client_id)?;
    Ok(VerifiedToken {
        character_id,
        name: claims.name,
        expires_at: claims.exp,
        scopes: scopes(claims.scp.as_ref()),
    })
}

/// The scopes in `scp`: a list, or a string for a single one, as EVE SSO
/// writes them. A string with spaces between scopes counts as several.
fn scopes(scp: Option<&serde_json::Value>) -> Vec<String> {
    let strings: Vec<&str> = match scp {
        Some(serde_json::Value::String(s)) => vec![s],
        Some(serde_json::Value::Array(a)) => a.iter().filter_map(|s| s.as_str()).collect(),
        _ => vec![],
    };
    let split = strings.into_iter().flat_map(str::split_whitespace);
    split.map(Into::into).collect()
}

/// What a verified gate token says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateIdentity {
    pub character_id: u64,
    /// The owner hash, which changes when the character changes hands.
    pub owner: String,
    /// Unix seconds.
    pub expires_at: i64,
}

/// Verifies a gate token: as [`verify`] does, and it must carry no scopes, or
/// only [`PUBLIC_DATA`].
pub fn verify_gate(token: &str, jwks: &Jwks, client_id: &str) -> Result<GateIdentity, JwtError> {
    let (character_id, claims) = decode(token, jwks, client_id)?;
    gate_identity(character_id, claims)
}

/// What only a gate token must have, on top of what [`decode`] checks.
fn gate_identity(character_id: u64, claims: Claims) -> Result<GateIdentity, JwtError> {
    if !grants_nothing(claims.scp.as_ref()) {
        return Err(JwtError::Scoped);
    }
    let owner = claims
        .owner
        .ok_or_else(|| JwtError::Malformed("no owner".into()))?;
    Ok(GateIdentity {
        character_id,
        owner,
        expires_at: claims.exp,
    })
}

/// Verifies a token that a tracking login was narrowed to, before any peer is
/// shown it: as [`verify_gate`] does, and it must carry exactly
/// [`PUBLIC_DATA`]. That EVE SSO answered proves nothing: asked wrongly, it
/// answers with every scope of the login (ADR 0014).
pub fn verify_narrowed(token: &str, jwks: &Jwks, client_id: &str) -> Result<(), JwtError> {
    let (character_id, claims) = decode(token, jwks, client_id)?;
    if scopes(claims.scp.as_ref()) != [PUBLIC_DATA] {
        return Err(JwtError::NotNarrowed);
    }
    gate_identity(character_id, claims).map(|_| ())
}

/// Whether `scp` grants nothing: absent (or `null`), `""` or `[]`, or exactly
/// [`PUBLIC_DATA`], as a string or a list of one. A string that holds more
/// than that one scope isn't split up, so it is refused.
fn grants_nothing(scp: Option<&serde_json::Value>) -> bool {
    match scp {
        None => true,
        Some(serde_json::Value::String(s)) => s.is_empty() || s == PUBLIC_DATA,
        Some(serde_json::Value::Array(a)) => match a.as_slice() {
            [] => true,
            [only] => only == PUBLIC_DATA,
            _ => false,
        },
        Some(_) => false,
    }
}

/// Checks everything both kinds of token share, and returns the character
/// ID and the claims.
fn decode(token: &str, jwks: &Jwks, client_id: &str) -> Result<(u64, Claims), JwtError> {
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
    Ok((character_id, claims))
}
