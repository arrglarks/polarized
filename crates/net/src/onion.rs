//! v3 onion service addresses.

use std::fmt;
use std::str::FromStr;

use data_encoding::BASE32_NOPAD;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha3::{Digest, Sha3_256};

const SUFFIX: &str = ".onion";
/// Base32 characters before `.onion`: 35 bytes (key, checksum, version).
const HOST_LEN: usize = 56;
const VERSION: u8 = 3;

/// A v3 onion service address, such as
/// `2gzyxa5ihm7nsggfxnu52rck2vv4rvmdlkiu3zzui5du4xyclen53wid.onion`.
///
/// Only a well-formed v3 address parses: 56 base32 characters (either case,
/// kept in lower case) encoding a public key, a matching checksum and version
/// 3, then `.onion`. IP addresses, host names, subdomains, ports and v2
/// addresses are refused. Every dial takes this type, so dialing anything but
/// an onion service can't be written (security invariant 1).
///
/// Ordered by the address text, as needed to pick which of two simultaneous
/// connections to keep.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OnionAddr(String);

/// The text isn't a valid v3 onion address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidOnionAddr;

impl fmt::Display for InvalidOnionAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a v3 .onion address")
    }
}

impl std::error::Error for InvalidOnionAddr {}

impl OnionAddr {
    /// The address of the onion service with this ed25519 public key.
    pub fn from_public_key(key: [u8; 32]) -> Self {
        let mut raw = [0u8; 35];
        raw[..32].copy_from_slice(&key);
        raw[32..34].copy_from_slice(&checksum(&key));
        raw[34] = VERSION;
        let mut s = BASE32_NOPAD.encode(&raw).to_ascii_lowercase();
        s.push_str(SUFFIX);
        OnionAddr(s)
    }

    /// The service's ed25519 public key (32 bytes); invites carry only this.
    pub fn public_key(&self) -> [u8; 32] {
        let raw = decode_host(&self.0[..HOST_LEN]).expect("validated on construction");
        let mut key = [0u8; 32];
        key.copy_from_slice(&raw[..32]);
        key
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// `SHA3-256(".onion checksum" || key || version)[..2]` (rend-spec-v3).
fn checksum(key: &[u8; 32]) -> [u8; 2] {
    let mut h = Sha3_256::new();
    h.update(b".onion checksum");
    h.update(key);
    h.update([VERSION]);
    let d = h.finalize();
    [d[0], d[1]]
}

fn decode_host(host: &str) -> Option<[u8; 35]> {
    let upper = host.to_ascii_uppercase();
    let bytes = BASE32_NOPAD.decode(upper.as_bytes()).ok()?;
    bytes.try_into().ok()
}

impl FromStr for OnionAddr {
    type Err = InvalidOnionAddr;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.len() != HOST_LEN + SUFFIX.len() || !s.is_ascii() {
            return Err(InvalidOnionAddr);
        }
        let (host, suffix) = s.split_at(HOST_LEN);
        if !suffix.eq_ignore_ascii_case(SUFFIX) {
            return Err(InvalidOnionAddr);
        }
        let raw = decode_host(host).ok_or(InvalidOnionAddr)?;
        let mut key = [0u8; 32];
        key.copy_from_slice(&raw[..32]);
        if raw[34] != VERSION || raw[32..34] != checksum(&key) {
            return Err(InvalidOnionAddr);
        }
        Ok(OnionAddr::from_public_key(key))
    }
}

impl fmt::Display for OnionAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for OnionAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OnionAddr({})", self.0)
    }
}

/// Serialised as the address text; deserialising validates it.
impl Serialize for OnionAddr {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for OnionAddr {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}
