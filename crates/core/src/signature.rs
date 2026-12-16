//! Signatures: scannable sites in a system.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::connection::{EolStage, HoleType, MassState, Report};
use crate::system::SystemId;
use crate::time::Timestamp;
use crate::wormhole::{Size, TargetClass};

/// A signature's ID within its system, in the `AAA-000` format, e.g. `ABC-123`.
///
/// Always three ASCII letters, a dash and three ASCII digits, stored in upper
/// case. Construct one with [`SigId::parse`]; deserialising validates and
/// normalises in the same way.
///
/// Held as its seven ASCII bytes, so it is `Copy`. That keeps a
/// [`ConnectionId`](crate::ConnectionId), which can carry one, `Copy` too.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SigId([u8; 7]);

/// Error returned for text that isn't a sig ID in the `AAA-000` format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidSigId(pub String);

impl fmt::Display for InvalidSigId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} is not a sig ID like ABC-123", self.0)
    }
}

impl std::error::Error for InvalidSigId {}

impl SigId {
    /// Validates `text` against the `AAA-000` format and normalises it to upper
    /// case. Letters may be given in either case; nothing else is tolerated
    /// (no surrounding whitespace).
    pub fn parse(text: &str) -> Result<Self, InvalidSigId> {
        let b = text.as_bytes();
        let valid = b.len() == 7
            && b[..3].iter().all(u8::is_ascii_alphabetic)
            && b[3] == b'-'
            && b[4..].iter().all(u8::is_ascii_digit);
        if valid {
            let mut id = [0; 7];
            id.copy_from_slice(b);
            id.make_ascii_uppercase();
            Ok(Self(id))
        } else {
            Err(InvalidSigId(text.to_owned()))
        }
    }

    /// The normalised ID, e.g. `"ABC-123"`.
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("a sig ID is ASCII")
    }
}

impl fmt::Debug for SigId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SigId").field(&self.as_str()).finish()
    }
}

impl fmt::Display for SigId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl TryFrom<String> for SigId {
    type Error = InvalidSigId;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<SigId> for String {
    fn from(id: SigId) -> Self {
        id.as_str().to_owned()
    }
}

/// Identifies a [`Signature`]: its system plus its sig ID there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SignatureKey {
    pub system_id: SystemId,
    pub sig_id: SigId,
}

/// The scanner's top-level category for a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanGroup {
    CosmicSignature,
    CosmicAnomaly,
}

/// What kind of site a signature turned out to be, once scanned far enough.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureGroup {
    Wormhole,
    Data,
    Relic,
    Gas,
    Combat,
    Ore,
    /// Not scanned far enough to tell.
    #[default]
    Unknown,
}

/// A scannable site in a system, as recorded on the map.
///
/// Unlike systems and connections, signatures can be removed from the map:
/// removing one is a domain event, not pruning (ADR 0002).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Signature {
    pub system_id: SystemId,
    pub sig_id: SigId,
    pub scan_group: ScanGroup,
    pub group: SignatureGroup,
    /// The site's name, e.g. `"Unsecured Frontier Enclave Relay"`, once known.
    pub name: Option<String>,
    /// Signal strength as a percentage, `0.0..=100.0`.
    pub signal_strength: f32,
    /// When it was first added: the first seen of its wormhole until a
    /// connection claims it (ADR 0009).
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// What a member saw of the wormhole it is, before anyone jumped
    /// through it (ADR 0009): its hole type, and end-of-life and mass
    /// reports, as on a connection's end. Pastes and edits to the rest of
    /// the signature leave them alone; they have their own edits.
    pub hole_type: Option<HoleType>,
    /// The class a member set by hand for where it leads (#171), such as
    /// from the wormhole's in-game info. It counts only while the hole type
    /// gives no class ([`EndNarrowing::class`](crate::EndNarrowing::class)).
    pub class: Option<TargetClass>,
    /// The size a member set by hand (#256), such as from the wormhole's
    /// in-game info. It counts only while the hole type gives no size
    /// ([`Narrowing::size`](crate::Narrowing::size)).
    #[serde(default)]
    pub size: Option<Size>,
    pub eol: Option<Report<EolStage>>,
    pub mass: Option<Report<MassState>>,
}

impl Signature {
    /// The key this signature is stored under.
    pub fn key(&self) -> SignatureKey {
        SignatureKey {
            system_id: self.system_id,
            sig_id: self.sig_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sig_id_is_normalised_to_upper_case() {
        let id = SigId::parse("abc-123").unwrap();
        assert_eq!(id.as_str(), "ABC-123");
        assert_eq!(id, SigId::parse("ABC-123").unwrap());
    }

    #[test]
    fn sig_id_must_be_three_letters_dash_three_digits() {
        for bad in [
            "", "AB-123", "ABCD-123", "ABC123", "ABC-12", "ABC-1234", "ABC-12A", "1BC-123",
            "ABC_123", " ABC-123", "ÄBC-123",
        ] {
            assert_eq!(
                SigId::parse(bad),
                Err(InvalidSigId(bad.to_owned())),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn sig_id_is_validated_when_deserialised() {
        let id: SigId = serde_json::from_str("\"xyz-789\"").unwrap();
        assert_eq!(id.as_str(), "XYZ-789");
        assert_eq!(serde_json::to_string(&id).unwrap(), "\"XYZ-789\"");
        assert!(serde_json::from_str::<SigId>("\"XYZ789\"").is_err());
    }
}
