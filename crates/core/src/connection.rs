//! Connections between systems and the wormholes at each end.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::actor::ActorId;
use crate::signature::{SigId, SignatureKey};
use crate::system::SystemId;
use crate::time::Timestamp;
use crate::wormhole::Size;

/// Identifies a [`Connection`] by its two systems, regardless of direction,
/// plus its founding signature if it has one (ADR 0010).
///
/// A connection mapped from a jump has the **bare pair**: the sorted system
/// IDs, written `low:high`, at most one per pair. A connection created from a
/// signature adds that signature's key: `low:high@<system>/<sig ID>`, where
/// `<system>` is one of the two. Two members who act on the same knowledge,
/// from either side, produce the same ID, so the map document merges them
/// instead of keeping duplicates. The ID never changes: signatures claimed
/// later are fields of the [`Connection`].
///
/// A connection always joins two different systems; see [`ConnectionId::new`].
/// IDs order by pair first, with the bare one ahead of its pair's
/// signature-keyed ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnectionId {
    low: SystemId,
    high: SystemId,
    founding: Option<SignatureKey>,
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
    /// The bare-pair ID of the connection between `a` and `b`, in either
    /// order: the one a jump maps.
    ///
    /// Fails with [`SelfConnection`] if `a == b`.
    pub fn new(a: SystemId, b: SystemId) -> Result<Self, SelfConnection> {
        let (low, high) = match a.cmp(&b) {
            std::cmp::Ordering::Less => (a, b),
            std::cmp::Ordering::Greater => (b, a),
            std::cmp::Ordering::Equal => return Err(SelfConnection(a)),
        };
        Ok(Self {
            low,
            high,
            founding: None,
        })
    }

    /// The ID of the connection between `a` and `b`, in either order, created
    /// from the signature `founding` in one of them.
    ///
    /// Fails if `a == b`, or if `founding` is in neither system.
    pub fn founded(
        a: SystemId,
        b: SystemId,
        founding: SignatureKey,
    ) -> Result<Self, InvalidConnectionId> {
        let bare = Self::new(a, b).map_err(InvalidConnectionId::SelfConnection)?;
        if founding.system_id != a && founding.system_id != b {
            return Err(InvalidConnectionId::FoundingNotAnEnd(bare, founding));
        }
        Ok(Self {
            founding: Some(founding),
            ..bare
        })
    }

    /// The signature this connection was created from, if any. `None` for a
    /// connection mapped from a jump.
    pub fn founding_signature(&self) -> Option<&SignatureKey> {
        self.founding.as_ref()
    }

    /// The system with the lower ID.
    pub fn low(self) -> SystemId {
        self.low
    }

    /// The system with the higher ID.
    pub fn high(self) -> SystemId {
        self.high
    }

    /// Whether `other` joins the same two systems, founded on a signature
    /// or not (ADR 0010).
    pub fn same_pair(&self, other: &ConnectionId) -> bool {
        (self.low, self.high) == (other.low, other.high)
    }
}

impl fmt::Display for ConnectionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.low, self.high)?;
        if let Some(sig) = &self.founding {
            write!(f, "@{}/{}", sig.system_id, sig.sig_id)?;
        }
        Ok(())
    }
}

/// Error returned for text, or parts, that can't make a connection ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidConnectionId {
    /// Not two decimal system IDs separated by `:`, optionally followed by
    /// `@<system>/<sig ID>`.
    Malformed(String),
    SelfConnection(SelfConnection),
    /// The founding signature is in neither system of the pair.
    FoundingNotAnEnd(ConnectionId, SignatureKey),
}

impl fmt::Display for InvalidConnectionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(text) => write!(
                f,
                "{text:?} is not a connection ID like 1:2 or 1:2@1/ABC-123"
            ),
            Self::SelfConnection(e) => e.fmt(f),
            Self::FoundingNotAnEnd(pair, sig) => write!(
                f,
                "signature {} in system {} can't found connection {pair}: \
                 it isn't in either system",
                sig.sig_id, sig.system_id
            ),
        }
    }
}

impl std::error::Error for InvalidConnectionId {}

/// Parses `a:b` or `a:b@<system>/<sig ID>`, with the pair in either order, so
/// `"9:3"` gives the same ID as `"3:9"`. The sig ID may be in either case.
impl FromStr for ConnectionId {
    type Err = InvalidConnectionId;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let malformed = || InvalidConnectionId::Malformed(text.to_owned());
        let system = |s: &str| s.parse().map(SystemId).map_err(|_| malformed());
        let (pair, founding) = match text.split_once('@') {
            None => (text, None),
            Some((pair, sig)) => {
                let (system_id, sig_id) = sig.split_once('/').ok_or_else(malformed)?;
                let key = SignatureKey {
                    system_id: system(system_id)?,
                    sig_id: SigId::parse(sig_id).map_err(|_| malformed())?,
                };
                (pair, Some(key))
            }
        };
        let (a, b) = pair.split_once(':').ok_or_else(malformed)?;
        let (a, b) = (system(a)?, system(b)?);
        match founding {
            None => Self::new(a, b).map_err(InvalidConnectionId::SelfConnection),
            Some(key) => Self::founded(a, b, key),
        }
    }
}

/// Serialises as its text form, `low:high` or `low:high@<system>/<sig ID>`,
/// so it can key a map.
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

/// The stage of end of life a member saw a wormhole at: **EOL 4h** (at most
/// four hours left) or **EOL 1h** (at most one hour left). An EOL report
/// carries it (ADR 0012). They order as a wormhole passes through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EolStage {
    Eol4h,
    Eol1h,
}

impl Report<EolStage> {
    /// How this report ranks against another EOL report of the same
    /// wormhole (ADR 0012): the later report time wins, then the greater
    /// reporter, then EOL 4h over EOL 1h, so every member picks the same.
    pub fn cmp_latest(&self, other: &Self) -> std::cmp::Ordering {
        let rank = |r: &Self| (r.at, r.by.0.clone(), r.value == EolStage::Eol4h);
        rank(self).cmp(&rank(other))
    }
}

/// A reported reduction in a wormhole's mass. They order as a wormhole passes
/// through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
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
    /// A member saw it at a stage of end of life: the one report with the
    /// latest report time (ADR 0012).
    pub eol: Option<Report<EolStage>>,
    /// A member saw its mass reduced or critical.
    pub mass: Option<Report<MassState>>,
    /// The size a member set by hand (#256), one for the pair. It counts
    /// only while the hole types give no size
    /// ([`connection_size`](crate::connection_size)).
    #[serde(default)]
    pub size: Option<Size>,
    /// When and by whom the connection was reported collapsed. Written once.
    pub collapsed: Option<Report>,
    /// When a cascade removal took the connection off the map, if it is
    /// removed (ADR 0011). A removed connection is hidden, not deleted. It
    /// keeps its fields but claims no signature until it is shown again
    /// ([`holds_claim`](crate::holds_claim)). Last writer wins; no author.
    #[serde(default)]
    pub removed_at: Option<Timestamp>,
    /// Where an imported connection came from: `eve-scout/<id>` for an
    /// EVE-Scout entry (spec #131 §4.2). `None` for a member's own.
    #[serde(default)]
    pub source: Option<String>,
    /// When a cascade removal that started from this imported connection
    /// took it off the map: a member's or a retirement's (spec #131 §7.1).
    /// Equal to `removed_at` while that removal stands, so the import won't
    /// add the connection again (§8.2).
    #[serde(default)]
    pub source_dismissed_at: Option<Timestamp>,
    /// The change time of the switch that retired this imported connection
    /// when a member turned the import off (`/source_off_at`, spec #131
    /// §9.2). Turning it on again restores the ones carrying it that the
    /// feed still lists (§9.3).
    #[serde(default)]
    pub source_off_at: Option<Timestamp>,
    /// The time of the last scout EOL the import applied to it
    /// (`/source_eol_at`, spec #131 §5.5): only a scout EOL newer than
    /// this is written, so a member's Undo EOL holds until a scout reports
    /// EOL again.
    #[serde(default)]
    pub source_eol_at: Option<Timestamp>,
    /// What the import last applied from the feed, field by field (spec
    /// #131 §6.1). Empty on a member's own connection.
    #[serde(default)]
    pub markers: SourceMarkers,
}

/// The feed values an import last applied to its connection, one per field
/// it follows (spec #131 §6.1), stored as `/source_<field>`. The import
/// writes a field again only when a newer entry (`updated_at`) carries a
/// value that differs from the one here, so a member's edit to that field
/// stands until a scout changes it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceMarkers {
    /// `/source_updated_at`: the entry's `updated_at`.
    pub updated_at: Option<Timestamp>,
    /// `/source_in_system`: the far system.
    pub in_system: Option<SystemId>,
    /// `/source_in_sig`: the far signature.
    pub in_sig: Option<SigId>,
    /// `/source_wh_type`: the hole type that isn't K162.
    pub wh_type: Option<HoleType>,
    /// `/source_wh_exits_outward`: whether `wh_type` is on the hub's side.
    pub exits_outward: Option<bool>,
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
            size: None,
            collapsed: None,
            removed_at: None,
            source: None,
            source_dismissed_at: None,
            source_off_at: None,
            markers: SourceMarkers::default(),
            source_eol_at: None,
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

    fn key(system: u32, sig: &str) -> SignatureKey {
        SignatureKey {
            system_id: SystemId(system),
            sig_id: SigId::parse(sig).unwrap(),
        }
    }

    #[test]
    fn connection_id_can_carry_its_founding_signature() {
        let id = ConnectionId::founded(SystemId(9), SystemId(3), key(9, "ABC-123")).unwrap();
        assert_eq!(id.to_string(), "3:9@9/ABC-123");
        assert_eq!((id.low(), id.high()), (SystemId(3), SystemId(9)));
        assert_eq!(id.founding_signature(), Some(&key(9, "ABC-123")));
        assert_eq!(
            ConnectionId::new(SystemId(3), SystemId(9))
                .unwrap()
                .founding_signature(),
            None
        );

        assert_eq!(serde_json::to_string(&id).unwrap(), "\"3:9@9/ABC-123\"");
        assert_eq!(
            serde_json::from_str::<ConnectionId>("\"3:9@9/ABC-123\"").unwrap(),
            id
        );
        assert_eq!("9:3@9/abc-123".parse::<ConnectionId>().unwrap(), id);
    }

    #[test]
    fn same_pair_with_different_founding_signatures_are_different_connections() {
        let (a, b) = (SystemId(3), SystemId(9));
        let bare = ConnectionId::new(a, b).unwrap();
        let one = ConnectionId::founded(a, b, key(9, "ABC-123")).unwrap();
        let other_sig = ConnectionId::founded(a, b, key(9, "XYZ-789")).unwrap();
        let other_side = ConnectionId::founded(a, b, key(3, "ABC-123")).unwrap();
        let all = [bare, one, other_sig, other_side];
        for (i, x) in all.iter().enumerate() {
            for y in &all[i + 1..] {
                assert_ne!(x, y);
            }
        }
    }

    #[test]
    fn founding_signature_must_be_in_one_of_the_two_systems() {
        let (a, b) = (SystemId(3), SystemId(9));
        assert!(ConnectionId::founded(a, b, key(5, "ABC-123")).is_err());
        assert!("3:9@5/ABC-123".parse::<ConnectionId>().is_err());
    }

    #[test]
    fn signature_keyed_self_connection_is_refused() {
        let a = SystemId(3);
        assert_eq!(
            ConnectionId::founded(a, a, key(3, "ABC-123")),
            Err(InvalidConnectionId::SelfConnection(SelfConnection(a)))
        );
        assert!("3:3@3/ABC-123".parse::<ConnectionId>().is_err());
    }

    #[test]
    fn malformed_signature_keyed_ids_are_rejected() {
        for bad in [
            "3:9@",
            "3:9@9",
            "3:9@9/",
            "3:9@/ABC-123",
            "3:9@9/ABC123",
            "3:9@x/ABC-123",
            "3:9@9/ABC-123@9/ABC-123",
            "3:9/ABC-123",
        ] {
            assert!(bad.parse::<ConnectionId>().is_err(), "{bad}");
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
