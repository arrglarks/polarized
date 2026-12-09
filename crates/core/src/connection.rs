//! Connections between systems and the wormholes at each end.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::actor::ActorId;
use crate::signature::SigId;
use crate::system::SystemId;
use crate::time::Timestamp;

/// Identifies a [`Connection`] by its two systems, regardless of direction.
///
/// The ID is the sorted pair of system IDs, written `low:high`. Two members
/// who map the same jump at the same moment, from either side, produce the
/// same ID, so the map document merges them instead of keeping duplicates.
///
/// A connection always joins two different systems; see [`ConnectionId::new`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnectionId {
    low: SystemId,
    high: SystemId,
}

/// Error returned when asked for a connection from a system to itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelfConnection(pub SystemId);

impl fmt::Display for SelfConnection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a connection can't join system {} to itself", self.0)
    }
}

impl std::error::Error for SelfConnection {}

impl ConnectionId {
    /// The ID of the connection between `a` and `b`, in either order.
    ///
    /// Fails with [`SelfConnection`] if `a == b`.
    pub fn new(a: SystemId, b: SystemId) -> Result<Self, SelfConnection> {
        match a.cmp(&b) {
            std::cmp::Ordering::Less => Ok(Self { low: a, high: b }),
            std::cmp::Ordering::Greater => Ok(Self { low: b, high: a }),
            std::cmp::Ordering::Equal => Err(SelfConnection(a)),
        }
    }

    /// The system with the lower ID.
    pub fn low(self) -> SystemId {
        self.low
    }

    /// The system with the higher ID.
    pub fn high(self) -> SystemId {
        self.high
    }
}

impl fmt::Display for ConnectionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.low, self.high)
    }
}

/// Error returned when parsing text that isn't a connection ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidConnectionId {
    /// Not two decimal system IDs separated by `:`.
    Malformed(String),
    SelfConnection(SelfConnection),
}

impl fmt::Display for InvalidConnectionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(text) => write!(f, "{text:?} is not a connection ID like 1:2"),
            Self::SelfConnection(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for InvalidConnectionId {}

/// Parses `a:b`, in either order, so `"9:3"` gives the same ID as `"3:9"`.
impl FromStr for ConnectionId {
    type Err = InvalidConnectionId;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let malformed = || InvalidConnectionId::Malformed(text.to_owned());
        let (a, b) = text.split_once(':').ok_or_else(malformed)?;
        let a = a.parse().map_err(|_| malformed())?;
        let b = b.parse().map_err(|_| malformed())?;
        Self::new(SystemId(a), SystemId(b)).map_err(InvalidConnectionId::SelfConnection)
    }
}

/// Serialises as the string `low:high`, so it can key a map.
impl Serialize for ConnectionId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for ConnectionId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// A wormhole's type as shown in game, e.g. `H296` or `K162`.
///
/// One to eight ASCII letters or digits, stored in upper case. Whether the type
/// exists is a question for static data, not for this type.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct HoleType(String);

/// Error returned for text that can't be a hole type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidHoleType(pub String);

impl fmt::Display for InvalidHoleType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} is not a hole type like K162", self.0)
    }
}

impl std::error::Error for InvalidHoleType {}

impl HoleType {
    /// Validates `text` and normalises it to upper case.
    pub fn parse(text: &str) -> Result<Self, InvalidHoleType> {
        if (1..=8).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric()) {
            Ok(Self(text.to_ascii_uppercase()))
        } else {
            Err(InvalidHoleType(text.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is a K162: the far end of a wormhole whose type is the
    /// other end's, with no lifetime or mass of its own.
    pub fn is_k162(&self) -> bool {
        self.0 == "K162"
    }
}

impl fmt::Display for HoleType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for HoleType {
    type Error = InvalidHoleType;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<HoleType> for String {
    fn from(hole: HoleType) -> Self {
        hole.0
    }
}

/// One end of a connection: the in-game wormhole in one system.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wormhole {
    /// The signature this wormhole was scanned down as, if known.
    pub sig_id: Option<SigId>,
    pub hole_type: Option<HoleType>,
}

/// Something a member saw in game and recorded: when, and who reported it.
///
/// `T` is what was seen; reports that carry no value beyond "it happened"
/// (end of life, collapse) use the default `()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report<T = ()> {
    pub value: T,
    pub at: Timestamp,
    /// The member who reported it. Unsigned: a hint, not proof (ADR 0004).
    pub by: ActorId,
}

impl Report {
    /// A report that something happened, with no further value.
    pub fn new(at: Timestamp, by: ActorId) -> Self {
        Self { value: (), at, by }
    }
}

/// A reported reduction in a wormhole's mass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MassState {
    /// Under half its mass left.
    Reduced,
    /// Under 10% of its mass left.
    Critical,
}

/// The link between two systems through a wormhole pair.
///
/// Holds facts and [reported state](Report) only. The estimate (expiry, EOL)
/// is computed on read from these and the hole types, never stored, and there
/// are no "last touched" or "last seen" stamps (ADR 0002).
///
/// Connections are never deleted. When the wormholes die the connection is
/// marked [`collapsed`](Connection::collapsed); pruning happens only during a
/// re-base into a new epoch (ADR 0002).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub id: ConnectionId,
    /// The wormhole in [`ConnectionId::low`].
    pub low_wormhole: Wormhole,
    /// The wormhole in [`ConnectionId::high`].
    pub high_wormhole: Wormhole,
    /// When the connection was first seen. Set when it is created; members may
    /// override it.
    pub first_seen: Timestamp,
    /// A member saw it reach end of life.
    pub eol: Option<Report>,
    /// A member saw its mass reduced or critical.
    pub mass: Option<Report<MassState>>,
    /// When and by whom the connection was reported collapsed. Written once.
    pub collapsed: Option<Report>,
    /// When a cascade removal took the connection off the map, if it is
    /// removed (ADR 0011). A removed connection is hidden, not deleted, and
    /// still claims its signatures. Last writer wins; no author.
    #[serde(default)]
    pub removed_at: Option<Timestamp>,
}

impl Connection {
    /// A newly mapped connection between `a` and `b`, with nothing known about
    /// its wormholes yet. Fails if `a == b`.
    pub fn new(a: SystemId, b: SystemId, first_seen: Timestamp) -> Result<Self, SelfConnection> {
        Ok(Self {
            id: ConnectionId::new(a, b)?,
            low_wormhole: Wormhole::default(),
            high_wormhole: Wormhole::default(),
            first_seen,
            eol: None,
            mass: None,
            collapsed: None,
            removed_at: None,
        })
    }

    /// The wormhole on `system`'s side, or `None` if `system` isn't an end of
    /// this connection.
    pub fn wormhole_in(&self, system: SystemId) -> Option<&Wormhole> {
        if system == self.id.low {
            Some(&self.low_wormhole)
        } else if system == self.id.high {
            Some(&self.high_wormhole)
        } else {
            None
        }
    }

    /// Mutable access to the wormhole on `system`'s side.
    pub fn wormhole_in_mut(&mut self, system: SystemId) -> Option<&mut Wormhole> {
        if system == self.id.low {
            Some(&mut self.low_wormhole)
        } else if system == self.id.high {
            Some(&mut self.high_wormhole)
        } else {
            None
        }
    }

    /// The system at the far end from `system`, or `None` if `system` isn't an
    /// end of this connection.
    pub fn other_end(&self, system: SystemId) -> Option<SystemId> {
        if system == self.id.low {
            Some(self.id.high)
        } else if system == self.id.high {
            Some(self.id.low)
        } else {
            None
        }
    }

    pub fn is_collapsed(&self) -> bool {
        self.collapsed.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::SystemId;

    #[test]
    fn connection_id_ignores_direction() {
        let a = SystemId(31000005);
        let b = SystemId(30000142);
        assert_eq!(ConnectionId::new(a, b), ConnectionId::new(b, a));
        assert_eq!(
            ConnectionId::new(a, b).unwrap().to_string(),
            "30000142:31000005"
        );
    }

    #[test]
    fn connection_from_a_system_to_itself_is_rejected() {
        let a = SystemId(31000005);
        assert_eq!(ConnectionId::new(a, a), Err(SelfConnection(a)));
    }

    #[test]
    fn connection_id_serialises_as_low_colon_high() {
        let id = ConnectionId::new(SystemId(9), SystemId(3)).unwrap();
        assert_eq!(serde_json::to_string(&id).unwrap(), "\"3:9\"");
        assert_eq!(serde_json::from_str::<ConnectionId>("\"3:9\"").unwrap(), id);
        assert_eq!("9:3".parse::<ConnectionId>().unwrap(), id);
        for bad in ["\"5:5\"", "\"5\"", "\"a:b\"", "\"1:2:3\""] {
            assert!(serde_json::from_str::<ConnectionId>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn each_end_of_a_connection_has_its_own_wormhole() {
        let home = SystemId(31000001);
        let out = SystemId(30000142);
        let mut c = Connection::new(home, out, Timestamp::from_unix_millis(1_000)).unwrap();
        c.wormhole_in_mut(home).unwrap().hole_type = Some(HoleType::parse("h296").unwrap());
        c.wormhole_in_mut(out).unwrap().hole_type = Some(HoleType::parse("K162").unwrap());

        assert_eq!(
            c.wormhole_in(home)
                .unwrap()
                .hole_type
                .as_ref()
                .unwrap()
                .as_str(),
            "H296"
        );
        assert_eq!(
            c.wormhole_in(out)
                .unwrap()
                .hole_type
                .as_ref()
                .unwrap()
                .as_str(),
            "K162"
        );
        assert!(c.wormhole_in(SystemId(1)).is_none());
        assert_eq!(c.other_end(home), Some(out));
    }

    #[test]
    fn a_new_connection_has_no_reports_and_is_not_collapsed() {
        let c = Connection::new(SystemId(1), SystemId(2), Timestamp::from_unix_millis(5)).unwrap();
        assert_eq!(c.first_seen, Timestamp::from_unix_millis(5));
        assert!(c.eol.is_none() && c.mass.is_none() && c.collapsed.is_none());
        assert!(!c.is_collapsed());
    }

    #[test]
    fn hole_type_is_short_alphanumeric_upper_case() {
        assert_eq!(HoleType::parse("k162").unwrap().as_str(), "K162");
        for bad in ["", "K 162", "K-162", "TOOLONGTYPE"] {
            assert!(HoleType::parse(bad).is_err(), "{bad:?}");
        }
    }
}
