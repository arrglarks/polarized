//! Invites (ADR 0006).

use std::fmt;
use std::str::FromStr;

use data_encoding::{BASE32_NOPAD, DecodeKind};
use polarized_core::{AccessPolicy, InvalidAccessPolicy, MapId, MapName, SigningPublicKey};
use sha2::{Digest, Sha256};

use crate::{MapSecret, OnionAddr};

const PREFIX: &str = "polarized:";
/// Ungated maps' invites.
const VERSION: u8 = 1;
/// Gated maps' invites: v1 plus the access policy (ADR 0006 amendment).
const GATED_VERSION: u8 = 2;
/// Gated maps' invites with an owner key: v2 plus the founding owner's
/// public key (ADR 0018, amending ADR 0006).
const ACL_VERSION: u8 = 3;
const CHECKSUM_LEN: usize = 4;
/// The most onion addresses an invite carries.
pub const MAX_INVITE_ADDRESSES: usize = 8;
const MAX_NAME_LEN: usize = MapName::MAX_BYTES;

/// The text a member sends privately to let someone join a map.
///
/// `polarized:` followed by lowercase base32 (no padding) of:
///
/// | bytes | field |
/// |---|---|
/// | 1 | version (1; 2 for a gated map; 3 for one with an owner key) |
/// | 16 | map ID |
/// | 32 | map secret |
/// | 1 + n | name length, then the name (1..=64 UTF-8 bytes) |
/// | 2 + 4·m | v2 and v3: the [`AccessPolicy`] in its canonical byte form |
/// | 32 | v3 only: the founding owner's public signing key (ADR 0018) |
/// | 1 + 32·k | address count (0..=8), then each onion address's public key |
/// | 4 | first 4 bytes of SHA-256 over everything before |
///
/// Addresses are stored as their 32-byte public keys: the checksum and
/// version of a v3 address are derived from the key. Addresses keep their
/// order (most reliably online first).
///
/// An invite **is** the secret, so its `Debug` output leaves the secret out.
#[derive(Clone, PartialEq, Eq)]
pub struct Invite {
    map_id: MapId,
    secret: MapSecret,
    name: MapName,
    addresses: Vec<OnionAddr>,
    /// `Some` for a gated map, written as v2.
    policy: Option<AccessPolicy>,
    /// With a policy, the founding owner's key: written as v3.
    owner: Option<SigningPublicKey>,
}

/// Why an invite couldn't be made or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InviteError {
    /// The text doesn't start with `polarized:`.
    MissingPrefix,
    /// The text after the prefix isn't base32.
    NotBase32,
    /// The text ends too early (usually a truncated paste).
    Truncated,
    /// The checksum doesn't match: the text was cut or mistyped.
    BadChecksum,
    /// Written by a version of Polarized this one can't read.
    UnknownVersion(u8),
    /// More than [`MAX_INVITE_ADDRESSES`] addresses.
    TooManyAddresses,
    /// The map name is longer than 64 bytes.
    NameTooLong,
    /// The map name is empty or not UTF-8.
    InvalidName,
    /// Bytes left over after the last address.
    TrailingBytes,
    /// A v2 invite's access policy isn't in its one canonical form.
    BadPolicy(InvalidAccessPolicy),
}

impl fmt::Display for InviteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InviteError::MissingPrefix => {
                f.write_str("not an invite (it should start with \"polarized:\")")
            }
            InviteError::NotBase32 => {
                f.write_str("the invite contains characters an invite can't have")
            }
            InviteError::Truncated => f.write_str("the invite is cut off"),
            InviteError::BadChecksum => f.write_str("the invite is cut off or mistyped"),
            InviteError::UnknownVersion(v) => {
                write!(
                    f,
                    "the invite is version {v}, which this version of Polarized can't read"
                )
            }
            InviteError::TooManyAddresses => {
                write!(
                    f,
                    "an invite holds at most {MAX_INVITE_ADDRESSES} addresses"
                )
            }
            InviteError::NameTooLong => f.write_str("the map name is longer than 64 bytes"),
            InviteError::InvalidName => f.write_str("the map name is empty or not valid text"),
            InviteError::TrailingBytes => f.write_str("the invite has unexpected data at the end"),
            InviteError::BadPolicy(e) => write!(f, "the invite's access policy is invalid: {e}"),
        }
    }
}

impl std::error::Error for InviteError {}

impl Invite {
    /// Fails only with [`InviteError::TooManyAddresses`].
    pub fn new(
        map_id: MapId,
        secret: MapSecret,
        name: MapName,
        addresses: Vec<OnionAddr>,
    ) -> Result<Self, InviteError> {
        if addresses.len() > MAX_INVITE_ADDRESSES {
            return Err(InviteError::TooManyAddresses);
        }
        Ok(Invite {
            map_id,
            secret,
            name,
            addresses,
            policy: None,
            owner: None,
        })
    }

    /// The same invite for a gated map with `policy`: it is written as v2.
    pub fn with_policy(mut self, policy: AccessPolicy) -> Self {
        self.policy = Some(policy);
        self
    }

    /// The same invite for a gated map whose founding owner has `key`
    /// (ADR 0018): with a policy, it is written as v3. Left out of an
    /// ungated map's invite.
    pub fn with_owner_key(mut self, key: SigningPublicKey) -> Self {
        self.owner = Some(key);
        self
    }

    /// The founding owner's key, if the map is gated and has one.
    pub fn owner_key(&self) -> Option<SigningPublicKey> {
        self.policy.as_ref().and(self.owner)
    }

    /// The map's access policy, if it is gated.
    pub fn policy(&self) -> Option<&AccessPolicy> {
        self.policy.as_ref()
    }

    pub fn map_id(&self) -> MapId {
        self.map_id
    }

    pub fn secret(&self) -> &MapSecret {
        &self.secret
    }

    pub fn name(&self) -> &MapName {
        &self.name
    }

    /// In the order to dial them.
    pub fn addresses(&self) -> &[OnionAddr] {
        &self.addresses
    }

    fn payload(&self) -> Vec<u8> {
        let name = self.name.as_str().as_bytes();
        let mut p = Vec::with_capacity(52 + name.len() + 32 * self.addresses.len() + CHECKSUM_LEN);
        p.push(match (&self.policy, self.owner_key()) {
            (Some(_), Some(_)) => ACL_VERSION,
            (Some(_), None) => GATED_VERSION,
            (None, _) => VERSION,
        });
        p.extend_from_slice(&self.map_id.0);
        p.extend_from_slice(&self.secret.0);
        p.push(name.len() as u8);
        p.extend_from_slice(name);
        if let Some(policy) = &self.policy {
            p.extend_from_slice(&policy.to_bytes());
        }
        if let Some(owner) = self.owner_key() {
            p.extend_from_slice(&owner.to_bytes());
        }
        p.push(self.addresses.len() as u8);
        for a in &self.addresses {
            p.extend_from_slice(&a.public_key());
        }
        let sum = checksum(&p);
        p.extend_from_slice(&sum);
        p
    }
}

fn checksum(payload: &[u8]) -> [u8; CHECKSUM_LEN] {
    let d = Sha256::digest(payload);
    [d[0], d[1], d[2], d[3]]
}

impl fmt::Display for Invite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(PREFIX)?;
        f.write_str(&BASE32_NOPAD.encode(&self.payload()).to_ascii_lowercase())
    }
}

impl fmt::Debug for Invite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Invite")
            .field("map_id", &self.map_id)
            .field("secret", &self.secret)
            .field("name", &self.name)
            .field("addresses", &self.addresses)
            .field("policy", &self.policy)
            .field("owner", &self.owner_key())
            .finish()
    }
}

/// Reads an invite, ignoring surrounding whitespace. Base32 is accepted in
/// either case.
impl FromStr for Invite {
    type Err = InviteError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let body = s
            .trim()
            .strip_prefix(PREFIX)
            .ok_or(InviteError::MissingPrefix)?;
        let bytes = BASE32_NOPAD
            .decode(body.to_ascii_uppercase().as_bytes())
            .map_err(|e| match e.kind {
                DecodeKind::Length => InviteError::Truncated,
                _ => InviteError::NotBase32,
            })?;
        if bytes.len() < 1 + CHECKSUM_LEN {
            return Err(InviteError::Truncated);
        }
        let version = bytes[0];
        if ![VERSION, GATED_VERSION, ACL_VERSION].contains(&version) {
            return Err(InviteError::UnknownVersion(version));
        }
        let (payload, sum) = bytes.split_at(bytes.len() - CHECKSUM_LEN);
        if checksum(payload) != sum {
            return Err(InviteError::BadChecksum);
        }
        let mut r = Reader(&payload[1..]);
        let map_id = MapId(r.array()?);
        let secret = MapSecret(r.array()?);
        let name_len = r.byte()? as usize;
        if name_len > MAX_NAME_LEN {
            return Err(InviteError::NameTooLong);
        }
        let name = std::str::from_utf8(r.take(name_len)?).map_err(|_| InviteError::InvalidName)?;
        let name = MapName::new(name.to_owned()).map_err(|_| InviteError::InvalidName)?;
        let policy = if version != VERSION {
            let (policy, rest) = AccessPolicy::read_prefix(r.0).map_err(|e| match e {
                InvalidAccessPolicy::Truncated => InviteError::Truncated,
                e => InviteError::BadPolicy(e),
            })?;
            r.0 = rest;
            Some(policy)
        } else {
            None
        };
        let owner = if version == ACL_VERSION {
            Some(SigningPublicKey::from_bytes(r.array()?))
        } else {
            None
        };
        let count = r.byte()? as usize;
        if count > MAX_INVITE_ADDRESSES {
            return Err(InviteError::TooManyAddresses);
        }
        let addresses = (0..count)
            .map(|_| r.array().map(OnionAddr::from_public_key))
            .collect::<Result<_, _>>()?;
        if !r.0.is_empty() {
            return Err(InviteError::TrailingBytes);
        }
        let mut invite = Invite::new(map_id, secret, name, addresses)?;
        invite.policy = policy;
        invite.owner = owner;
        Ok(invite)
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], InviteError> {
        if self.0.len() < n {
            return Err(InviteError::Truncated);
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8, InviteError> {
        Ok(self.take(1)?[0])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], InviteError> {
        Ok(self.take(N)?.try_into().expect("took N bytes"))
    }
}
