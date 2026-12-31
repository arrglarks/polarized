//! Wormhole rules: which space a system is in, whether a jump gets mapped, and
//! the estimate of when a connection reaches end of life and expires.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::connection::{Connection, EolStage, HoleType, Report};
use crate::narrowing::{Narrowing, narrow_connection, narrow_signature};
use crate::signature::Signature;
use crate::system::SystemId;
use crate::time::Timestamp;

/// The kind of space a system is in, worked out from its ID alone.
///
/// Security status and wormhole class need static data and aren't covered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Space {
    /// Known space, reached by stargates: `30000000..31000000`. Includes
    /// Pochven and Turnur.
    KSpace,
    /// Wormhole space: `31000000..32000000`, except Thera.
    JSpace,
    /// Thera (`31000005`), the wormhole hub. It is J-space, with wormholes to
    /// all over New Eden.
    Thera,
    /// Abyssal deadspace pockets, reached by filament: `32000000..33000000`.
    Abyssal,
    /// Any other ID.
    Unknown,
}

/// Which kind of space `system` is in.
pub fn classify(system: SystemId) -> Space {
    match system.0 {
        THERA => Space::Thera,
        30_000_000..31_000_000 => Space::KSpace,
        31_000_000..32_000_000 => Space::JSpace,
        32_000_000..33_000_000 => Space::Abyssal,
        _ => Space::Unknown,
    }
}

const THERA: u32 = 31_000_005;

/// The stargate network, from static data.
pub trait GateGraph {
    /// The systems a stargate joins `system` to directly, each once.
    fn gate_neighbours(&self, system: SystemId) -> impl Iterator<Item = SystemId>;

    /// Whether a stargate joins `a` and `b` directly.
    fn are_gate_neighbours(&self, a: SystemId, b: SystemId) -> bool {
        self.gate_neighbours(a).any(|neighbour| neighbour == b)
    }
}

/// Whether a character's jump from `from` to `to` should be added to the map.
///
/// It should when either end is in J-space (Thera included), or when the two
/// systems aren't stargate neighbours, as with a wormhole between two k-space
/// systems. Ordinary gate jumps aren't mapped, and neither are trips into or
/// out of Abyssal deadspace (filaments, not wormholes) or "jumps" that stay in
/// the same system.
pub fn should_map_jump(from: SystemId, to: SystemId, gates: &impl GateGraph) -> bool {
    if from == to || classify(from) == Space::Abyssal || classify(to) == Space::Abyssal {
        return false;
    }
    let in_j_space = |s| matches!(classify(s), Space::JSpace | Space::Thera);
    in_j_space(from) || in_j_space(to) || !gates.are_gate_neighbours(from, to)
}

/// Whether a character can respawn in `system`, that is, wake up there in a
/// clone: in known space and Thera, but nowhere else in J-space.
pub fn can_respawn_in(system: SystemId) -> bool {
    matches!(classify(system), Space::KSpace | Space::Thera)
}

/// Where a wormhole type leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum TargetClass {
    HighSec,
    LowSec,
    NullSec,
    Pochven,
    Thera,
    /// A J-space class: 1 to 6, 13 (shattered), or 14 to 18 (Drifter).
    Wormhole(u8),
}

impl TargetClass {
    /// Every class, in the order a member picks from: `HS`, `LS`, `NS`,
    /// `Pochven`, `Thera`, then `C1` to `C6` and `C13` to `C18`.
    pub fn all() -> impl Iterator<Item = TargetClass> {
        [
            Self::HighSec,
            Self::LowSec,
            Self::NullSec,
            Self::Pochven,
            Self::Thera,
        ]
        .into_iter()
        .chain((1..=6).chain(13..=18).map(Self::Wormhole))
    }

    /// The short name, such as `C5`, `HS` or `Thera`.
    pub fn short_name(self) -> String {
        match self {
            Self::HighSec => "HS".into(),
            Self::LowSec => "LS".into(),
            Self::NullSec => "NS".into(),
            Self::Pochven => "Pochven".into(),
            Self::Thera => "Thera".into(),
            Self::Wormhole(n) => format!("C{n}"),
        }
    }

    /// The class whose [`short_name`](Self::short_name) is `text`, if any.
    pub fn from_short_name(text: &str) -> Option<Self> {
        Self::all().find(|c| c.short_name() == text)
    }
}

/// What static data says about a wormhole type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoleTypeInfo {
    /// How long the wormhole lives after it spawns.
    pub lifetime: Duration,
    /// Total mass it can pass before it collapses, in kg.
    pub max_mass_kg: u64,
    /// Heaviest ship that fits through, in kg.
    pub max_jump_mass_kg: u64,
    /// Where it leads. `None` for K162, which leads back to wherever the
    /// matching wormhole came from.
    pub target: Option<TargetClass>,
}

/// The biggest ships a wormhole lets through, bucketed from its hole type's
/// max jump mass. How players talk about a hole's size. A member can also
/// set it by hand (#256); it is stored by its [`Size::short_name`]. A smaller
/// one is less than a bigger one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Size {
    /// Under 62,000,000 kg: frigates and destroyers.
    S,
    /// 62,000,000 kg up to but not including 375,000,000 kg: up to
    /// battlecruisers.
    M,
    /// 375,000,000 kg up to but not including 1,000,000,000 kg: up to
    /// battleships.
    L,
    /// 1,000,000,000 kg and over: capitals.
    Xl,
}

impl Size {
    /// The size of a wormhole whose heaviest ship that fits is `kg`.
    pub fn from_max_jump_mass_kg(kg: u64) -> Self {
        match kg {
            0..62_000_000 => Self::S,
            62_000_000..375_000_000 => Self::M,
            375_000_000..1_000_000_000 => Self::L,
            1_000_000_000.. => Self::Xl,
        }
    }

    /// Every size, smallest first.
    pub fn all() -> [Self; 4] {
        [Self::S, Self::M, Self::L, Self::Xl]
    }

    /// How players write it: `S`, `M`, `L` or `XL`.
    pub fn short_name(self) -> &'static str {
        match self {
            Self::S => "S",
            Self::M => "M",
            Self::L => "L",
            Self::Xl => "XL",
        }
    }

    /// The size whose [`short_name`](Self::short_name) is `text`, if any.
    pub fn from_short_name(text: &str) -> Option<Self> {
        Self::all().into_iter().find(|s| s.short_name() == text)
    }
}

impl HoleTypeInfo {
    /// The size of wormholes of this type.
    pub fn size(&self) -> Size {
        Size::from_max_jump_mass_kg(self.max_jump_mass_kg)
    }
}

/// Wormhole types, from static data.
pub trait HoleTypes {
    /// What's known about `hole_type`, or `None` if it isn't a known type.
    fn lookup(&self, hole_type: &HoleType) -> Option<HoleTypeInfo>;

    /// The longest lifetime of any wormhole type.
    fn longest_lifetime(&self) -> Duration;
}

/// Which class each system is, from static data.
pub trait SystemClasses {
    /// The class wormholes into `system` are typed by, or `None` if it isn't
    /// known.
    fn class_of(&self, system: SystemId) -> Option<TargetClass>;
}

/// The security of each system, from static data.
pub trait SystemSecurity {
    /// The security status of `system`, unrounded, or `None` if it isn't
    /// known.
    fn security_of(&self, system: SystemId) -> Option<f64>;
}

/// A class of system a wormhole type can spawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpawnClass {
    pub class: TargetClass,
    /// Only in the shattered systems of this class, such as U210 in a
    /// shattered C4. Those systems list such types among their statics.
    pub shattered_only: bool,
}

/// Where wormholes spawn, from static data: each type's spawn classes and
/// each system's statics.
pub trait HoleSpawns {
    /// Every wormhole type static data knows, K162 included.
    fn hole_type_codes(&self) -> Vec<HoleType>;

    /// The classes of system `hole_type` can spawn in, or `None` when there
    /// is no spawn data for it: K162, a type the data sources lack, or an
    /// unknown type.
    fn spawn_classes(&self, hole_type: &HoleType) -> Option<Vec<SpawnClass>>;

    /// The static wormholes of `system`. Empty when it has none or none are
    /// known.
    fn statics_of(&self, system: SystemId) -> Vec<HoleType>;
}

/// How long a wormhole at end of life has left at most, a fixed game fact
/// (#130): a wormhole reaches EOL 4h this long before it expires, and is
/// taken to be gone this long after an end-of-life report (spec #100 §2).
pub const EOL_4H_LIFETIME: Duration = Duration::from_secs(4 * 60 * 60);

/// How long a wormhole at EOL 1h, the second stage of end of life, has left
/// at most, a fixed game fact (#130).
pub const EOL_1H_LIFETIME: Duration = Duration::from_secs(60 * 60);

impl EolStage {
    /// How long a wormhole at this stage has left at most:
    /// [`EOL_4H_LIFETIME`] or [`EOL_1H_LIFETIME`].
    pub fn lifetime(self) -> Duration {
        match self {
            EolStage::Eol4h => EOL_4H_LIFETIME,
            EolStage::Eol1h => EOL_1H_LIFETIME,
        }
    }
}

/// When a wormhole reported at end of life can no longer exist: the report
/// time plus its stage's lifetime.
fn report_expires_at(report: &Report<EolStage>) -> Timestamp {
    plus(report.at, report.value.lifetime())
}

/// Whether a connection's wormholes are still young, in one of the two
/// stages of end of life, or probably gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LifeStatus {
    Fresh,
    /// Four hours or less left.
    Eol4h,
    /// One hour or less left.
    Eol1h,
    /// Past its expiry: likely gone, though nobody has reported it collapsed.
    Expired,
}

/// When a connection reaches each stage of end of life and expires, worked
/// out from its first-seen time, its hole type and any reported end of life.
///
/// `eol4h_at`, `eol1h_at` and `expires_at` don't depend on the time the
/// estimate is made for; only `status` does. A caller that shows a countdown
/// can keep the times and work the status out again as the clock moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Estimate {
    pub status: LifeStatus,
    pub eol4h_at: Timestamp,
    pub eol1h_at: Timestamp,
    pub expires_at: Timestamp,
}

impl Estimate {
    /// The status at `now`, which can be another time than the estimate was
    /// made for.
    pub fn status_at(&self, now: Timestamp) -> LifeStatus {
        if now >= self.expires_at {
            LifeStatus::Expired
        } else if now >= self.eol1h_at {
            LifeStatus::Eol1h
        } else if now >= self.eol4h_at {
            LifeStatus::Eol4h
        } else {
            LifeStatus::Fresh
        }
    }
}

/// Estimates `connection`'s end of life and expiry as of `now`.
///
/// From the hole type's lifetime, the connection expires at `first_seen` plus
/// that lifetime, reaches EOL 4h [`EOL_4H_LIFETIME`] before it and EOL 1h
/// [`EOL_1H_LIFETIME`] before it. A K162's lifetime is only used when the
/// other end's type isn't known.
///
/// Reported state always wins: a reported end of life sets expiry at the
/// report time plus its stage's lifetime ([`EolStage::lifetime`]) in place of
/// the hole type's estimate, earlier or later (ADR 0013). So an EOL 4h report
/// makes the connection EOL 4h from the report on and EOL 1h from three hours
/// after it, and an EOL 1h report makes it EOL 1h from the report on.
///
/// The hole type's lifetime is the pair's ([`pair_info`]): from an entered
/// type, else one inferred at either end (#259).
///
/// Returns `None` for a collapsed connection, which has no estimate, and when
/// neither a known hole type nor a reported end of life gives anything to go
/// on.
pub fn estimate(
    connection: &Connection,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
    now: Timestamp,
) -> Option<Estimate> {
    let lifetime = pair_info(connection, data).map(|info| info.lifetime);
    estimate_with(connection, lifetime, now)
}

/// [`estimate`] from what was seen on the connection alone, with nothing
/// inferred: from its entered types. EVE-Scout's import judges expiry by it,
/// as possible hole types stay out of imports (spec #254).
pub(crate) fn seen_estimate(
    connection: &Connection,
    hole_types: &impl HoleTypes,
    now: Timestamp,
) -> Option<Estimate> {
    let lifetime = seen_pair_info(connection, hole_types).map(|info| info.lifetime);
    estimate_with(connection, lifetime, now)
}

/// The estimate of `connection` living `lifetime`, if that is known.
fn estimate_with(
    connection: &Connection,
    lifetime: Option<Duration>,
    now: Timestamp,
) -> Option<Estimate> {
    if connection.is_collapsed() {
        return None;
    }
    estimate_from(
        lifetime,
        connection.first_seen,
        connection.eol.as_ref(),
        now,
    )
}

/// When `connection` dies: from then on it can no longer exist (D26 of #745).
/// That is when it expires by its [`estimate`] or, with neither an end-of-life
/// report nor a known hole type, when it has outlived every hole type.
///
/// A collapsed connection is judged as if nobody had reported the collapse, so
/// the report alone doesn't make it dead. A connection recorded as two entries
/// is judged as one hole: pass what [`hole_of`](crate::hole_of) or
/// [`connections_on_map`](crate::connections_on_map) gives.
pub fn dies_at(
    connection: &Connection,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Timestamp {
    let first_seen = connection.first_seen;
    let lifetime = pair_info(connection, data).map(|info| info.lifetime);
    // Its times don't depend on the time it is made for.
    let estimate = estimate_from(lifetime, first_seen, connection.eol.as_ref(), first_seen);
    dies_at_with(connection, estimate, data)
}

/// [`dies_at`] of a connection that isn't collapsed, from its `estimate`.
pub(crate) fn dies_at_with(
    connection: &Connection,
    estimate: Option<Estimate>,
    hole_types: &impl HoleTypes,
) -> Timestamp {
    estimate.map_or_else(
        || plus(connection.first_seen, hole_types.longest_lifetime()),
        |estimate| estimate.expires_at,
    )
}

/// Estimates the end of life and expiry of the wormhole an unclaimed
/// signature stands for, as of `now`, the way [`estimate`] does for a
/// connection: from its pair's lifetime counted from the signature's first
/// seen (`created_at`), and from a reported end of life.
///
/// The lifetime is that of the pair's type that isn't a K162: the entered
/// type, else the inferred one at either end (#258). Returns `None` when
/// nothing gives anything to go on.
pub fn signature_estimate(
    signature: &Signature,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
    now: Timestamp,
) -> Option<Estimate> {
    let lifetime = signature_pair_info(signature, data).map(|info| info.lifetime);
    estimate_from(lifetime, signature.created_at, signature.eol.as_ref(), now)
}

/// What static data says about `hole_type` itself: `None` for a K162, whose
/// lifetime and size come from the other end, or an unknown type.
fn own_info(hole_type: Option<&HoleType>, hole_types: &impl HoleTypes) -> Option<HoleTypeInfo> {
    hole_type
        .filter(|t| !t.is_k162())
        .and_then(|t| hole_types.lookup(t))
}

/// What static data says about the pair an unclaimed wormhole signature
/// stands for, from its type that isn't a K162: the entered type, else the
/// one inferred at the signature's end, else the one inferred at the far
/// end (#258). Nothing inferred is written; it is worked out on read.
fn signature_pair_info(
    signature: &Signature,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Option<HoleTypeInfo> {
    entered_else_inferred(
        [signature.hole_type.as_ref()],
        || narrow_signature(signature, data),
        data,
    )
}

/// What static data says about a pair's type that isn't a K162: the first
/// such type in `entered`, else the first one `narrowing` infers, at end 0
/// then end 1. `narrowing` is worked out only when no entered type gives
/// anything, and nothing inferred is written.
fn entered_else_inferred<'a>(
    entered: impl IntoIterator<Item = Option<&'a HoleType>>,
    narrowing: impl FnOnce() -> Narrowing,
    data: &impl HoleTypes,
) -> Option<HoleTypeInfo> {
    entered
        .into_iter()
        .find_map(|t| own_info(t, data))
        .or_else(|| {
            narrowing()
                .ends
                .iter()
                .find_map(|end| own_info(end.inferred.as_ref(), data))
        })
}

/// The class signature `signature` leads into from what was seen on it
/// alone, with nothing inferred: its hole type's, else one set by hand.
pub(crate) fn seen_class(
    signature: &Signature,
    hole_types: &impl HoleTypes,
) -> Option<TargetClass> {
    hole_type_class(signature, hole_types).or(signature.class)
}

/// The class wormhole signature `signature`'s hole type leads into, when
/// static data knows the type and where it leads. `None` with no type, a
/// K162, or a type static data doesn't know.
pub fn hole_type_class(signature: &Signature, hole_types: &impl HoleTypes) -> Option<TargetClass> {
    signature
        .hole_type
        .as_ref()
        .and_then(|t| hole_types.lookup(t))
        .and_then(|info| info.target)
}

/// When an unclaimed wormhole signature's hole can no longer exist, so the
/// signature is expired and its unknown system hidden (spec #100 §2). An EOL
/// report sets it: the report's time plus its stage's lifetime
/// ([`EolStage::lifetime`]), whatever the hole type (ADR 0013). With no
/// report, it is the signature's first seen (`created_at`) plus its pair's
/// lifetime, from the entered or an inferred type (#258) as for
/// [`signature_estimate`], or plus the longest lifetime of any type when
/// none gives one. Exact, with no early margin. It is worked out on read;
/// nothing is stored.
pub fn signature_expires_at(
    signature: &Signature,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Timestamp {
    expires_at_with(signature, signature_pair_info(signature, data), data)
}

/// When signature `signature` expires from what was seen on it alone, with
/// nothing inferred: as [`signature_expires_at`], from its entered type.
pub(crate) fn seen_expires_at(signature: &Signature, hole_types: &impl HoleTypes) -> Timestamp {
    expires_at_with(
        signature,
        own_info(signature.hole_type.as_ref(), hole_types),
        hole_types,
    )
}

/// When signature `signature` expires, with `info` its pair's type.
fn expires_at_with(
    signature: &Signature,
    info: Option<HoleTypeInfo>,
    hole_types: &impl HoleTypes,
) -> Timestamp {
    if let Some(report) = &signature.eol {
        return report_expires_at(report);
    }
    let lifetime = info.map_or_else(|| hole_types.longest_lifetime(), |info| info.lifetime);
    plus(signature.created_at, lifetime)
}

/// The estimate of a wormhole first seen at `first_seen` that lives
/// `lifetime` if that is known, with `eol` its reported end of life. A report
/// sets expiry by itself; only without one does the lifetime count.
fn estimate_from(
    lifetime: Option<Duration>,
    first_seen: Timestamp,
    eol: Option<&Report<EolStage>>,
    now: Timestamp,
) -> Option<Estimate> {
    let expires_at = match eol {
        Some(report) => report_expires_at(report),
        None => plus(first_seen, lifetime?),
    };
    // Every stage counts back from the one expiry in force.
    let mut estimate = Estimate {
        status: LifeStatus::Fresh,
        eol4h_at: minus(expires_at, EOL_4H_LIFETIME),
        eol1h_at: minus(expires_at, EOL_1H_LIFETIME),
        expires_at,
    };
    estimate.status = estimate.status_at(now);
    Some(estimate)
}

/// What the connection's wormhole pair is: lifetime, mass and where the
/// non-K162 end leads. A K162 is the far end of some other type, which
/// decides all of these, so that type is looked up first: an entered one,
/// else one inferred at either end (#259), else an entered K162's own data.
/// Nothing inferred is written; it is worked out on read.
pub fn pair_info(
    connection: &Connection,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Option<HoleTypeInfo> {
    pair_info_with(
        connection,
        || narrow_connection(connection, [None, None], data),
        data,
    )
}

/// [`pair_info`] with `narrowing` giving the connection's narrowed pair.
fn pair_info_with(
    connection: &Connection,
    narrowing: impl FnOnce() -> Narrowing,
    data: &impl HoleTypes,
) -> Option<HoleTypeInfo> {
    entered_else_inferred(
        [
            connection.low_wormhole.hole_type.as_ref(),
            connection.high_wormhole.hole_type.as_ref(),
        ],
        narrowing,
        data,
    )
    .or_else(|| seen_pair_info(connection, data))
}

/// [`pair_info`] from the connection's entered types alone, with nothing
/// inferred.
fn seen_pair_info(connection: &Connection, hole_types: &impl HoleTypes) -> Option<HoleTypeInfo> {
    let mut types: Vec<&HoleType> = [&connection.low_wormhole, &connection.high_wormhole]
        .into_iter()
        .filter_map(|w| w.hole_type.as_ref())
        .collect();
    types.sort_by_key(|t| t.is_k162());
    types.into_iter().find_map(|t| hole_types.lookup(t))
}

/// The size of the connection's wormhole pair: its hole types' (from the
/// first entered end that isn't a K162, low then high), else one a member
/// set by hand (#256), else the one every possible pair agrees on (#259),
/// such as an inferred type's. `None` once the connection is collapsed.
pub fn connection_size(
    connection: &Connection,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Option<Size> {
    if connection.collapsed.is_some() {
        return None;
    }
    narrow_connection(connection, [None, None], data)
        .size
        .map(|s| s.value)
}

/// [`estimate`] and [`connection_size`] at once: narrowing the pair is most of
/// the work of either, and this does it once.
pub(crate) fn estimate_and_size(
    connection: &Connection,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
    now: Timestamp,
) -> (Option<Estimate>, Option<Size>) {
    if connection.is_collapsed() {
        return (None, None);
    }
    let narrowing = narrow_connection(connection, [None, None], data);
    let size = narrowing.size.map(|s| s.value);
    let lifetime = pair_info_with(connection, || narrowing, data).map(|info| info.lifetime);
    (estimate_with(connection, lifetime, now), size)
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

pub(crate) fn plus(t: Timestamp, d: Duration) -> Timestamp {
    Timestamp::from_unix_millis(t.unix_millis().saturating_add(millis(d)))
}

fn minus(t: Timestamp, d: Duration) -> Timestamp {
    Timestamp::from_unix_millis(t.unix_millis().saturating_sub(millis(d)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::ActorId;
    use crate::signature::{ScanGroup, SigId, SignatureGroup};

    #[test]
    fn systems_are_classified_by_id_range() {
        let cases = [
            (0, Space::Unknown),
            (29_999_999, Space::Unknown),
            (30_000_000, Space::KSpace),
            (30_000_142, Space::KSpace), // Jita
            (30_002_086, Space::KSpace), // Turnur
            (30_999_999, Space::KSpace),
            (31_000_000, Space::JSpace),
            (31_000_001, Space::JSpace),
            (31_000_005, Space::Thera),
            (31_002_605, Space::JSpace),
            (31_999_999, Space::JSpace),
            (32_000_000, Space::Abyssal),
            (32_999_999, Space::Abyssal),
            (33_000_000, Space::Unknown),
        ];
        for (id, expected) in cases {
            assert_eq!(classify(SystemId(id)), expected, "system {id}");
        }
    }

    /// A gate graph listing its gates as pairs, in either direction.
    struct Gates(&'static [(u32, u32)]);

    impl GateGraph for Gates {
        fn gate_neighbours(&self, system: SystemId) -> impl Iterator<Item = SystemId> {
            self.0.iter().filter_map(move |&(a, b)| match system.0 {
                s if s == a => Some(SystemId(b)),
                s if s == b => Some(SystemId(a)),
                _ => None,
            })
        }
    }

    const JITA: SystemId = SystemId(30_000_142);
    const PERIMETER: SystemId = SystemId(30_000_144);
    const AMARR: SystemId = SystemId(30_002_187);
    const HOME: SystemId = SystemId(31_000_001);
    const C5: SystemId = SystemId(31_002_605);
    const GATES: Gates = Gates(&[(30_000_142, 30_000_144)]);

    #[test]
    fn jumps_touching_j_space_are_mapped() {
        assert!(should_map_jump(HOME, C5, &GATES));
        assert!(should_map_jump(JITA, HOME, &GATES));
        assert!(should_map_jump(HOME, JITA, &GATES));
        assert!(should_map_jump(SystemId(THERA), JITA, &GATES));
    }

    /// A clone wakes up in known space or Thera (rules E1 and H1 of #541).
    #[test]
    fn respawns_happen_in_known_space_and_thera_only() {
        assert!(can_respawn_in(JITA));
        assert!(can_respawn_in(SystemId(THERA)));
        assert!(!can_respawn_in(HOME));
        assert!(!can_respawn_in(SystemId(32_000_001)), "an abyssal pocket");
    }

    #[test]
    fn gate_jumps_in_k_space_are_not_mapped() {
        assert!(!should_map_jump(JITA, PERIMETER, &GATES));
        assert!(!should_map_jump(PERIMETER, JITA, &GATES));
    }

    #[test]
    fn k_space_jumps_between_non_neighbours_are_mapped() {
        // A wormhole from Jita straight to Amarr.
        assert!(should_map_jump(JITA, AMARR, &GATES));
    }

    #[test]
    fn staying_in_the_same_system_is_not_a_jump() {
        assert!(!should_map_jump(HOME, HOME, &GATES));
        assert!(!should_map_jump(JITA, JITA, &GATES));
    }

    #[test]
    fn abyssal_filament_trips_are_not_mapped() {
        let abyss = SystemId(32_000_001);
        assert!(!should_map_jump(JITA, abyss, &GATES));
        assert!(!should_map_jump(abyss, JITA, &GATES));
        assert!(!should_map_jump(HOME, abyss, &GATES));
    }

    #[test]
    fn turnur_wormholes_are_mapped_like_any_k_space_wormhole() {
        // Turnur is k-space but, like Thera, gets wormholes to all over New
        // Eden. Those join non-neighbours, so they're mapped.
        let turnur = SystemId(30_002_086);
        assert!(should_map_jump(turnur, AMARR, &GATES));
        assert!(should_map_jump(turnur, SystemId(THERA), &GATES));
    }

    #[test]
    #[ignore = "TODO: needs to know how the character travelled, not just where"]
    fn pochven_filament_trips_are_not_mapped() {
        // Pochven systems keep their k-space IDs and are joined to each other
        // by stargates, so gate jumps inside Pochven are already left out.
        // Filaments into and out of Pochven, and other k-space filaments,
        // look like jumps between non-neighbours and are wrongly mapped.
        let pochven = SystemId(30_000_021); // Kuharah
        assert!(!should_map_jump(JITA, pochven, &GATES));
    }

    /// A few hole types, with lifetimes in hours.
    struct Holes;

    impl HoleTypes for Holes {
        fn lookup(&self, hole_type: &HoleType) -> Option<HoleTypeInfo> {
            let (hours, target) = match hole_type.as_str() {
                "H296" => (24, Some(TargetClass::Wormhole(5))),
                "C247" => (16, Some(TargetClass::Wormhole(3))),
                "K162" => (24, None),
                _ => return None,
            };
            Some(HoleTypeInfo {
                lifetime: Duration::from_secs(hours * 3600),
                max_mass_kg: 3_000_000_000,
                max_jump_mass_kg: 1_350_000_000,
                target,
            })
        }

        fn longest_lifetime(&self) -> Duration {
            // Longer than any type above, as some type in real data is.
            Duration::from_secs(48 * 3600)
        }
    }

    /// No spawn data, so it never narrows: no type is ever inferred.
    impl HoleSpawns for Holes {
        fn hole_type_codes(&self) -> Vec<HoleType> {
            ["H296", "C247", "K162"]
                .map(|t| HoleType::parse(t).unwrap())
                .to_vec()
        }

        fn spawn_classes(&self, _: &HoleType) -> Option<Vec<SpawnClass>> {
            None
        }

        fn statics_of(&self, _: SystemId) -> Vec<HoleType> {
            Vec::new()
        }
    }

    impl SystemClasses for Holes {
        fn class_of(&self, _: SystemId) -> Option<TargetClass> {
            None
        }
    }

    const HOUR: i64 = 3_600_000;
    const T0: i64 = 1_700_000_000_000;

    fn at(hours: i64) -> Timestamp {
        Timestamp::from_unix_millis(T0 + hours * HOUR)
    }

    /// A connection first seen at `T0`, with `low` and `high` as the hole
    /// types at each end.
    fn connection(low: Option<&str>, high: Option<&str>) -> Connection {
        let mut c = Connection::new(HOME, C5, at(0)).unwrap();
        c.low_wormhole.hole_type = low.map(|t| HoleType::parse(t).unwrap());
        c.high_wormhole.hole_type = high.map(|t| HoleType::parse(t).unwrap());
        c
    }

    fn estimate_at(c: &Connection, hours: i64) -> Option<Estimate> {
        estimate(c, &Holes, at(hours))
    }

    #[test]
    fn a_young_hole_is_fresh_with_eol_and_expiry_from_its_lifetime() {
        let c = connection(Some("H296"), Some("K162"));
        assert_eq!(
            estimate_at(&c, 1),
            Some(Estimate {
                status: LifeStatus::Fresh,
                eol4h_at: at(20),
                eol1h_at: at(23),
                expires_at: at(24),
            })
        );
    }

    fn status_at(c: &Connection, millis_after_t0: i64) -> LifeStatus {
        let now = Timestamp::from_unix_millis(T0 + millis_after_t0);
        estimate(c, &Holes, now).unwrap().status
    }

    #[test]
    fn a_hole_is_eol_4h_once_four_hours_or_less_are_left() {
        let c = connection(Some("H296"), Some("K162"));
        assert_eq!(status_at(&c, 20 * HOUR - 1), LifeStatus::Fresh);
        assert_eq!(status_at(&c, 20 * HOUR), LifeStatus::Eol4h);
        assert_eq!(status_at(&c, 23 * HOUR - 1), LifeStatus::Eol4h);
    }

    #[test]
    fn a_hole_is_eol_1h_once_one_hour_or_less_is_left() {
        let c = connection(Some("H296"), Some("K162"));
        assert_eq!(status_at(&c, 23 * HOUR), LifeStatus::Eol1h);
        assert_eq!(status_at(&c, 24 * HOUR - 1), LifeStatus::Eol1h);
    }

    #[test]
    fn a_hole_past_its_lifetime_has_expired() {
        let c = connection(Some("H296"), Some("K162"));
        assert_eq!(status_at(&c, 24 * HOUR), LifeStatus::Expired);
        assert_eq!(status_at(&c, 100 * HOUR), LifeStatus::Expired);
    }

    #[test]
    fn an_overridden_first_seen_moves_the_estimate() {
        let mut c = connection(Some("H296"), Some("K162"));
        // A member says the hole was already six hours old when mapped.
        c.first_seen = at(-6);
        let e = estimate_at(&c, 14).unwrap();
        assert_eq!(e.status, LifeStatus::Eol4h);
        assert_eq!(e.eol4h_at, at(14));
        assert_eq!(e.eol1h_at, at(17));
        assert_eq!(e.expires_at, at(18));
    }

    #[test]
    fn the_lifetime_comes_from_the_end_that_is_not_a_k162() {
        // The fixture gives K162 24 hours and C247 16: a K162 is the far end
        // of some other type, so the C247 decides, from either end.
        for c in [
            connection(Some("K162"), Some("C247")),
            connection(Some("C247"), Some("K162")),
            connection(None, Some("C247")),
        ] {
            assert_eq!(estimate_at(&c, 0).unwrap().expires_at, at(16));
        }
    }

    #[test]
    fn a_lone_k162_still_gives_an_estimate() {
        let c = connection(Some("K162"), None);
        assert_eq!(estimate_at(&c, 0).unwrap().expires_at, at(24));
    }

    #[test]
    fn size_is_bucketed_from_max_jump_mass_at_each_boundary() {
        for (kg, size) in [
            (61_999_999, Size::S),
            (62_000_000, Size::M),
            (374_999_999, Size::M),
            (375_000_000, Size::L),
            (999_999_999, Size::L),
            (1_000_000_000, Size::Xl),
        ] {
            assert_eq!(Size::from_max_jump_mass_kg(kg), size, "{kg} kg");
        }
    }

    #[test]
    fn the_max_jump_masses_static_data_has_today_have_the_expected_sizes() {
        // Every max jump mass in static data (crates/sde/data/static.tsv).
        for (kg, size) in [
            (5_000_000, Size::S),
            (62_000_000, Size::M),
            (375_000_000, Size::L),
            (410_000_000, Size::L),
            (1_000_000_000, Size::Xl),
            (2_000_000_000, Size::Xl),
        ] {
            assert_eq!(Size::from_max_jump_mass_kg(kg), size, "{kg} kg");
        }
    }

    #[test]
    fn a_connections_size_comes_from_its_end_that_is_not_a_k162() {
        for c in [
            connection(Some("H296"), Some("K162")),
            connection(Some("K162"), Some("H296")),
            connection(None, Some("H296")),
        ] {
            assert_eq!(connection_size(&c, &Holes), Some(Size::Xl));
        }
    }

    #[test]
    fn a_connection_with_no_known_end_but_a_k162_has_only_the_size_every_type_agrees_on() {
        // Every type this fake knows is XL, so with nothing entered that
        // isn't a K162, XL is agreed on (#259).
        for c in [connection(Some("K162"), None), connection(None, None)] {
            assert_eq!(connection_size(&c, &Holes), Some(Size::Xl));
        }
        // An unknown type fixes the far end as a K162 and gives no size.
        for c in [
            connection(Some("K162"), Some("K162")),
            connection(Some("Q003"), Some("K162")),
        ] {
            assert_eq!(connection_size(&c, &Holes), None);
        }
    }

    #[test]
    fn a_collapsed_connection_has_no_size() {
        let mut c = connection(Some("H296"), Some("K162"));
        c.collapsed = Some(report(2));
        assert_eq!(connection_size(&c, &Holes), None);
    }

    #[test]
    fn there_is_no_estimate_without_a_known_hole_type() {
        assert_eq!(estimate_at(&connection(None, None), 0), None);
        assert_eq!(estimate_at(&connection(Some("Q003"), None), 0), None);
    }

    fn report(hours: i64) -> Report {
        Report::new(at(hours), ActorId(vec![1]))
    }

    fn eol_report(stage: EolStage, hours: i64) -> Report<EolStage> {
        Report {
            value: stage,
            at: at(hours),
            by: ActorId(vec![1]),
        }
    }

    fn eol4h(hours: i64) -> Report<EolStage> {
        eol_report(EolStage::Eol4h, hours)
    }

    fn eol1h(hours: i64) -> Report<EolStage> {
        eol_report(EolStage::Eol1h, hours)
    }

    #[test]
    fn a_collapsed_connection_has_no_estimate() {
        let mut c = connection(Some("H296"), Some("K162"));
        c.collapsed = Some(report(2));
        assert_eq!(estimate_at(&c, 3), None);
    }

    #[test]
    fn a_reported_eol_beats_a_fresh_estimate_and_sets_expiry() {
        let mut c = connection(Some("H296"), Some("K162"));
        c.eol = Some(eol4h(2));
        assert_eq!(
            estimate_at(&c, 3),
            Some(Estimate {
                status: LifeStatus::Eol4h,
                eol4h_at: at(2),
                eol1h_at: at(5),
                expires_at: at(6),
            })
        );
        assert_eq!(estimate_at(&c, 5).unwrap().status, LifeStatus::Eol1h);
        assert_eq!(estimate_at(&c, 6).unwrap().status, LifeStatus::Expired);
    }

    #[test]
    fn a_reported_eol_sets_the_remaining_lifetime_past_the_estimate() {
        // The H296 has 2h left by its estimate at 22h; a report gives it the
        // stage's lifetime from the report instead (#178).
        let mut c = connection(Some("H296"), Some("K162"));
        c.eol = Some(eol4h(22));
        assert_eq!(
            estimate_at(&c, 22),
            Some(Estimate {
                status: LifeStatus::Eol4h,
                eol4h_at: at(22),
                eol1h_at: at(25),
                expires_at: at(26),
            })
        );
        c.eol = Some(eol1h(22));
        let e = estimate_at(&c, 22).unwrap();
        assert_eq!(e.status, LifeStatus::Eol1h);
        assert_eq!(e.expires_at, at(23));
    }

    #[test]
    fn a_reported_eol_brings_back_a_hole_its_estimate_says_has_expired() {
        // A C247 lives 16h; at 17h its estimate has it expired, but a member
        // saw it alive at EOL 4h.
        let mut c = connection(Some("C247"), Some("K162"));
        assert_eq!(estimate_at(&c, 17).unwrap().status, LifeStatus::Expired);
        c.eol = Some(eol4h(17));
        let e = estimate_at(&c, 17).unwrap();
        assert_eq!(e.status, LifeStatus::Eol4h);
        assert_eq!(e.expires_at, at(21));
    }

    #[test]
    fn a_reported_eol_still_sets_expiry_once_a_hole_type_is_set_after_it() {
        // Reported at 5h with no type, then found to be an H296, whose
        // estimate would run to 24h: the report's 9h stays.
        let mut c = connection(None, None);
        c.eol = Some(eol4h(5));
        c.low_wormhole.hole_type = Some(HoleType::parse("H296").unwrap());
        assert_eq!(estimate_at(&c, 5).unwrap().expires_at, at(9));
    }

    #[test]
    fn undoing_a_reported_eol_puts_the_hole_back_on_its_estimate() {
        let mut c = connection(Some("H296"), Some("K162"));
        c.eol = Some(eol4h(22));
        c.eol = None;
        assert_eq!(estimate_at(&c, 22).unwrap().expires_at, at(24));
    }

    #[test]
    fn a_reported_eol_gives_an_estimate_without_a_hole_type() {
        let mut c = connection(None, None);
        c.eol = Some(eol4h(5));
        assert_eq!(
            estimate_at(&c, 5),
            Some(Estimate {
                status: LifeStatus::Eol4h,
                eol4h_at: at(5),
                eol1h_at: at(8),
                expires_at: at(9),
            })
        );
    }

    #[test]
    fn a_reported_eol_1h_is_at_eol_1h_at_once_and_expires_an_hour_later() {
        let mut c = connection(Some("H296"), Some("K162"));
        c.eol = Some(eol1h(2));
        assert_eq!(
            estimate_at(&c, 2),
            Some(Estimate {
                status: LifeStatus::Eol1h,
                eol4h_at: at(-1),
                eol1h_at: at(2),
                expires_at: at(3),
            })
        );
        assert_eq!(estimate_at(&c, 3).unwrap().status, LifeStatus::Expired);
    }

    #[test]
    fn a_reported_eol_1h_gives_an_estimate_without_a_hole_type() {
        let mut c = connection(None, None);
        c.eol = Some(eol1h(5));
        let e = estimate_at(&c, 5).unwrap();
        assert_eq!(e.status, LifeStatus::Eol1h);
        assert_eq!(e.expires_at, at(6));
    }

    /// A wormhole signature in HOME first seen at `T0`, of hole type `hole`.
    fn signature(hole: Option<&str>) -> Signature {
        Signature {
            system_id: HOME,
            sig_id: SigId::parse("ABC-123").unwrap(),
            scan_group: ScanGroup::CosmicSignature,
            group: SignatureGroup::Wormhole,
            name: None,
            signal_strength: 100.0,
            created_at: at(0),
            updated_at: at(0),
            hole_type: hole.map(|t| HoleType::parse(t).unwrap()),
            class: None,
            size: None,
            eol: None,
            mass: None,
        }
    }

    fn signature_estimate_at(s: &Signature, hours: i64) -> Option<Estimate> {
        signature_estimate(s, &Holes, at(hours))
    }

    #[test]
    fn a_signatures_estimate_runs_from_its_first_seen_and_hole_type() {
        assert_eq!(
            signature_estimate_at(&signature(Some("C247")), 13),
            Some(Estimate {
                status: LifeStatus::Eol4h,
                eol4h_at: at(12),
                eol1h_at: at(15),
                expires_at: at(16),
            })
        );
        assert_eq!(
            signature_estimate_at(&signature(Some("C247")), 15)
                .unwrap()
                .status,
            LifeStatus::Eol1h
        );
    }

    #[test]
    fn a_signature_with_no_type_or_a_k162_has_no_estimate() {
        // The fixture gives K162 a lifetime, but the hole at the other end
        // decides it, and that isn't known.
        for hole in [None, Some("K162"), Some("Q003")] {
            assert_eq!(signature_estimate_at(&signature(hole), 0), None, "{hole:?}");
        }
    }

    #[test]
    fn a_reported_eol_on_a_signature_sets_its_expiry() {
        let mut s = signature(Some("H296"));
        s.eol = Some(eol4h(2));
        assert_eq!(
            signature_estimate_at(&s, 3),
            Some(Estimate {
                status: LifeStatus::Eol4h,
                eol4h_at: at(2),
                eol1h_at: at(5),
                expires_at: at(6),
            })
        );
        assert_eq!(
            signature_estimate_at(&s, 5).unwrap().status,
            LifeStatus::Eol1h
        );

        let mut k162 = signature(Some("K162"));
        k162.eol = Some(eol4h(5));
        assert_eq!(signature_estimate_at(&k162, 5).unwrap().expires_at, at(9));
    }

    #[test]
    fn a_reported_eol_1h_on_a_signature_sets_its_expiry_an_hour_on() {
        let mut s = signature(Some("H296"));
        s.eol = Some(eol1h(2));
        let e = signature_estimate_at(&s, 2).unwrap();
        assert_eq!(e.status, LifeStatus::Eol1h);
        assert_eq!(e.expires_at, at(3));
    }

    fn expired_at(s: &Signature) -> Timestamp {
        signature_expires_at(s, &Holes)
    }

    #[test]
    fn a_signature_expires_exactly_its_hole_types_lifetime_after_first_seen() {
        assert_eq!(expired_at(&signature(Some("C247"))), at(16));
        assert_eq!(expired_at(&signature(Some("H296"))), at(24));
    }

    #[test]
    fn a_signature_of_no_known_type_expires_after_the_longest_lifetime() {
        // A K162 counts as no type: the hole at the other end decides.
        for hole in [None, Some("K162"), Some("Q003")] {
            assert_eq!(expired_at(&signature(hole)), at(48), "{hole:?}");
        }
    }

    #[test]
    fn a_signature_expires_four_hours_after_an_eol_report() {
        let mut s = signature(Some("H296"));
        s.eol = Some(eol4h(2));
        assert_eq!(expired_at(&s), at(6));

        let mut untyped = signature(None);
        untyped.eol = Some(eol4h(10));
        assert_eq!(expired_at(&untyped), at(14));

        // A late report sets expiry past the hole type's lifetime (#178),
        // even one the estimate says has passed.
        let mut late = signature(Some("C247"));
        late.eol = Some(eol4h(14));
        assert_eq!(expired_at(&late), at(18));
        late.eol = Some(eol4h(17));
        assert_eq!(expired_at(&late), at(21));

        let mut late_untyped = signature(None);
        late_untyped.eol = Some(eol4h(46));
        assert_eq!(expired_at(&late_untyped), at(50));
    }

    #[test]
    fn a_signature_expires_an_hour_after_an_eol_1h_report() {
        let mut s = signature(Some("H296"));
        s.eol = Some(eol1h(2));
        assert_eq!(expired_at(&s), at(3));

        let mut untyped = signature(None);
        untyped.eol = Some(eol1h(10));
        assert_eq!(expired_at(&untyped), at(11));
    }
}
