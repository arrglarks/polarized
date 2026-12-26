//! Map-level identity and metadata: map ID, name, epoch and document ID.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A map's ID: 16 random bytes, written as 32 lowercase hex digits (ADR 0006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MapId(pub [u8; 16]);

impl fmt::Display for MapId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

/// Parses the [`Display`](fmt::Display) form: exactly 32 hex digits, in either
/// case.
impl std::str::FromStr for MapId {
    type Err = InvalidMapId;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        fn digit(d: u8) -> Result<u8, InvalidMapId> {
            (d as char)
                .to_digit(16)
                .map(|v| v as u8)
                .ok_or(InvalidMapId)
        }

        let (pairs, []) = s.as_bytes().as_chunks::<2>() else {
            return Err(InvalidMapId);
        };
        if pairs.len() != 16 {
            return Err(InvalidMapId);
        }
        let mut bytes = [0; 16];
        for (byte, [high, low]) in bytes.iter_mut().zip(pairs) {
            *byte = digit(*high)? << 4 | digit(*low)?;
        }
        Ok(Self(bytes))
    }
}

/// Error returned for text that isn't a map ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidMapId;

impl fmt::Display for InvalidMapId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a map ID is 32 hex digits")
    }
}

impl std::error::Error for InvalidMapId {}

/// A map's display name: 1 to [`MapName::MAX_BYTES`] bytes of UTF-8.
///
/// The name lives in the shared document (ADR 0003), so nothing here says who
/// may rename the map: in one with an owner key, a member's own app lets only
/// the owner and the managers (ADR 0018).
///
/// The limit keeps it small enough to fit in an invite (ADR 0006).
/// Deserialising validates in the same way as [`MapName::new`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MapName(String);

/// Error returned for an unusable map name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidMapName {
    Empty,
    /// Longer than [`MapName::MAX_BYTES`] bytes of UTF-8.
    TooLong(String),
}

impl fmt::Display for InvalidMapName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a map name can't be empty"),
            Self::TooLong(name) => write!(
                f,
                "map name is {} bytes, more than the {} allowed",
                name.len(),
                MapName::MAX_BYTES
            ),
        }
    }
}

impl std::error::Error for InvalidMapName {}

impl MapName {
    /// The longest name allowed, in UTF-8 bytes.
    pub const MAX_BYTES: usize = 64;

    /// Validates `name`. It is kept exactly as given (no trimming).
    pub fn new(name: String) -> Result<Self, InvalidMapName> {
        if name.is_empty() {
            Err(InvalidMapName::Empty)
        } else if name.len() > Self::MAX_BYTES {
            Err(InvalidMapName::TooLong(name))
        } else {
            Ok(Self(name))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MapName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for MapName {
    type Error = InvalidMapName;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        Self::new(name)
    }
}

impl From<MapName> for String {
    fn from(name: MapName) -> Self {
        name.0
    }
}

/// The metadata stored in the map itself and shared by every member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapMeta {
    pub id: MapId,
    pub name: MapName,
}

/// One continuous history of a map (ADR 0002).
///
/// A re-base starts a new epoch with a higher `seq`. Two members cutting a new
/// epoch concurrently pick the same `seq`; the random `id` tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Epoch {
    pub seq: u32,
    pub id: [u8; 16],
}

/// Identifies one map document: a map in one epoch.
///
/// Held **outside** the map document, never inside it (ADR 0002). Members sync
/// only when both parts match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DocumentId {
    pub map_id: MapId,
    pub epoch: Epoch,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_name_is_at_most_64_utf8_bytes() {
        let name = "x".repeat(64);
        assert_eq!(MapName::new(name.clone()).unwrap().as_str(), name);
        // 22 three-byte characters = 66 bytes, though only 22 chars.
        let long = "€".repeat(22);
        assert_eq!(
            MapName::new(long.clone()),
            Err(InvalidMapName::TooLong(long))
        );
        assert!(MapName::new("x".repeat(65)).is_err());
    }

    #[test]
    fn map_name_is_not_empty() {
        assert_eq!(MapName::new(String::new()), Err(InvalidMapName::Empty));
    }

    #[test]
    fn map_name_is_validated_when_deserialised() {
        let json = format!("\"{}\"", "x".repeat(65));
        assert!(serde_json::from_str::<MapName>(&json).is_err());
        let name: MapName = serde_json::from_str("\"Home chain\"").unwrap();
        assert_eq!(name.as_str(), "Home chain");
    }

    #[test]
    fn map_id_displays_as_lowercase_hex() {
        let id = MapId([
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ]);
        assert_eq!(id.to_string(), "00010203040506070809aabbccddeeff");
    }

    #[test]
    fn map_id_parses_its_own_display_form_in_either_case() {
        let id = MapId([
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ]);
        assert_eq!("00010203040506070809aabbccddeeff".parse(), Ok(id));
        assert_eq!("00010203040506070809AABBCCDDEEFF".parse(), Ok(id));
    }

    #[test]
    fn map_id_refuses_anything_but_32_hex_digits() {
        for bad in [
            "",
            "00010203040506070809aabbccddeeff00",
            "00010203040506070809aabbccddeef",
            "0001020304050607080 aabbccddeeff",
            "00010203040506070809aabbccddeefg",
            "€0010203040506070809aabbccddeef",
        ] {
            assert_eq!(bad.parse::<MapId>(), Err(InvalidMapId), "{bad:?}");
        }
    }
}
