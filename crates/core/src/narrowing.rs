//! Narrowing a wormhole pair (#250): which hole types each end can still
//! be, given what is known about the pair, and what that infers.

use crate::connection::{Connection, HoleType, Wormhole};
use crate::signature::Signature;
use crate::system::SystemId;
use crate::wormhole::{HoleSpawns, HoleTypes, Size, SystemClasses, TargetClass};

/// What is known about one end of a wormhole pair.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EndFacts<'a> {
    /// The system this end sits in, when known. `None` for the far end of an
    /// unclaimed signature: its unknown system.
    pub system: Option<SystemId>,
    /// The hole type a member entered for this end.
    pub hole_type: Option<&'a HoleType>,
    /// The class this end leads into, set by hand by a member: the class of
    /// the other end's system.
    pub hand_set_class: Option<TargetClass>,
}

/// What is known about a wormhole pair: its two ends, and the size a member
/// set by hand (the size of the pair's non-K162 end).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PairFacts<'a> {
    pub ends: [EndFacts<'a>; 2],
    pub hand_set_size: Option<Size>,
}

impl<'a> PairFacts<'a> {
    /// What is known about the wormhole unclaimed wormhole signature
    /// `signature` stands for: end 0 in the signature's system, with the
    /// hole type, class and size seen on it; end 1 in its unknown system.
    pub fn of_signature(signature: &'a Signature) -> Self {
        let near = EndFacts {
            system: Some(signature.system_id),
            hole_type: signature.hole_type.as_ref(),
            hand_set_class: signature.class,
        };
        Self {
            ends: [near, EndFacts::default()],
            hand_set_size: signature.size,
        }
    }

    /// What is known about `connection`'s wormhole pair: end 0 its low
    /// wormhole, end 1 its high one, each in its known system with its
    /// entered hole type, and the connection's hand-set size.
    pub fn of_connection(connection: &'a Connection) -> Self {
        fn end(system: SystemId, w: &Wormhole) -> EndFacts<'_> {
            EndFacts {
                system: Some(system),
                hole_type: w.hole_type.as_ref(),
                hand_set_class: None,
            }
        }
        Self {
            ends: [
                end(connection.id.low(), &connection.low_wormhole),
                end(connection.id.high(), &connection.high_wormhole),
            ],
            hand_set_size: connection.size,
        }
    }
}

/// A possible hole type of one end, as ranked by [`narrow`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Possible {
    pub hole_type: HoleType,
    /// Whether it counts as a static of the end's own system (★).
    pub is_static: bool,
}

/// Where a class or size comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provenance {
    /// Given by an entered hole type or a known system. A member can't set
    /// it by hand while it is given.
    Given,
    /// Set by hand by a member, and counting.
    HandSet,
    /// Agreed on by every possible pair left.
    Inferred,
}

/// A class or size, with where it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Resolved<T> {
    pub value: T,
    pub provenance: Provenance,
}

impl<T> Resolved<T> {
    fn inferred(value: T) -> Self {
        Self {
            value,
            provenance: Provenance::Inferred,
        }
    }
}

/// What [`narrow`] works out for one end of a pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndNarrowing {
    /// The hole types this end can still be, ranked: statics of its own
    /// known system first, then `K162`, then by the class each leads into
    /// ([`TargetClass::all`] order), then by code. With an entered type it is
    /// that type alone, or nothing when no pair fits.
    pub possible: Vec<Possible>,
    /// The only possible hole type left, when exactly one is and none is
    /// entered. An entered type stays entered, so it is never inferred.
    pub inferred: Option<HoleType>,
    /// The class this end leads into, if anything gives it.
    pub class: Option<Resolved<TargetClass>>,
    /// This end's hand-set class, when it doesn't count because an entered
    /// type or a known system gives a different one (contradiction b).
    pub overridden_class: Option<TargetClass>,
}

/// What [`narrow`] works out for a wormhole pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Narrowing {
    /// The two ends, in the order of [`PairFacts::ends`].
    pub ends: [EndNarrowing; 2],
    /// The pair's size, if anything gives it.
    pub size: Option<Resolved<Size>>,
    /// The hand-set size, when it doesn't count because an entered type
    /// gives a different one (contradiction b).
    pub overridden_size: Option<Size>,
    /// Whether no pair fits the facts (contradiction a). Gaps in static
    /// data never cause it.
    pub no_pair_fits: bool,
}

impl Narrowing {
    /// Whether the facts about the pair can't all be true (#261): no pair
    /// fits, or a hand-set class or size is overridden by a value that
    /// disagrees. Shown as a warning, never acted on.
    pub fn has_warning(&self) -> bool {
        self.no_pair_fits
            || self.overridden_size.is_some()
            || self.ends.iter().any(|e| e.overridden_class.is_some())
    }
}

/// Narrows the wormhole pair `pair` with static data `data` (#250).
///
/// The possible pairs are each type that isn't a K162 and can sit in one
/// end's system and leads into the other's class, with a K162 at the other
/// end. Every fact that counts removes pairs: an entered type at either
/// end, either end's class, and the size of the pair's non-K162 end. Gaps
/// in static data (an unknown type, no spawn data, no target class) never
/// remove a pair. Nothing inferred is written anywhere: callers use the
/// result on read.
pub fn narrow(
    pair: &PairFacts<'_>,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Narrowing {
    let led_into = [0, 1].map(|i| led_into(pair, i, data));
    let places = [0, 1].map(|i| match pair.ends[i].system {
        Some(system) => Place::Known(data.class_of(system), data.statics_of(system)),
        None => Place::Unknown(led_into[1 - i].0.map(|c| c.value)),
    });
    // An entered type's size beats a hand-set one (a K162 has none).
    let given_size = pair.ends.iter().find_map(|end| {
        let info = data.lookup(end.hole_type.filter(|t| !t.is_k162())?)?;
        Some(info.size())
    });
    let hand_set_size = pair.hand_set_size.filter(|_| given_size.is_none());
    let pairs = pairs(pair, &places, hand_set_size, data);
    let ends = [0, 1].map(|i| {
        let possible = possible(pair, &pairs, i, data);
        let class = led_into[i].0.or_else(|| {
            agreed(pairs.iter().map(|(end, t)| {
                if *end == i {
                    data.lookup(t)?.target
                } else {
                    // A K162 here leads into the system `t` sits in.
                    let spawns = data.spawn_classes(t)?;
                    let first = spawns.first()?.class;
                    spawns.iter().all(|s| s.class == first).then_some(first)
                }
            }))
            .map(Resolved::inferred)
        });
        EndNarrowing {
            inferred: match &possible[..] {
                [only] if pair.ends[i].hole_type.is_none() => Some(only.hole_type.clone()),
                _ => None,
            },
            possible,
            class,
            overridden_class: led_into[i].1,
        }
    });
    let size = match (given_size, hand_set_size) {
        (Some(value), _) => Some(Resolved {
            value,
            provenance: Provenance::Given,
        }),
        (None, Some(value)) => Some(Resolved {
            value,
            provenance: Provenance::HandSet,
        }),
        (None, None) => {
            agreed(pairs.iter().map(|(_, t)| Some(data.lookup(t)?.size()))).map(Resolved::inferred)
        }
    };
    Narrowing {
        ends,
        size,
        overridden_size: pair
            .hand_set_size
            .filter(|&h| given_size.is_some_and(|g| g != h)),
        no_pair_fits: pairs.is_empty(),
    }
}

/// Narrows the wormhole an unclaimed wormhole signature stands for: its end
/// is end 0, in the signature's system, with the hole type, class and size
/// seen on the signature; the far end, end 1, is in its unknown system.
pub fn narrow_signature(
    signature: &Signature,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Narrowing {
    narrow(&PairFacts::of_signature(signature), data)
}

/// Narrows a connection's wormhole pair (#259): end 0 is its low wormhole,
/// end 1 its high one, each in its known system with its entered hole
/// type, and the pair's size the connection's hand-set one.
///
/// `claimed_classes` holds, low then high, the class set by hand on the
/// signature claimed at each end, if any. A known system gives each end's
/// class, so a hand-set one never counts and never narrows: it is only
/// reported as [`EndNarrowing::overridden_class`] when the given class
/// differs (#261, contradiction b).
pub fn narrow_connection(
    connection: &Connection,
    claimed_classes: [Option<TargetClass>; 2],
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Narrowing {
    let mut narrowing = narrow(&PairFacts::of_connection(connection), data);
    for (end, hand_set) in narrowing.ends.iter_mut().zip(claimed_classes) {
        let given = end
            .class
            .filter(|c| c.provenance == Provenance::Given)
            .map(|c| c.value);
        end.overridden_class = hand_set.filter(|&h| given.is_some_and(|g| g != h));
    }
    narrowing
}

/// The hole types whose code starts with `prefix` (ignoring case and
/// surrounding spaces) for end `end` of `pair`, as a hole type field
/// suggests them (#311). First the end's possible hole types, in
/// [`EndNarrowing::possible`] order with statics flagged, worked out as
/// if no type were entered on that end: the other end and the rest of what
/// is known still count. Then every other hole type static data knows, in
/// code order, none flagged. Each code comes once. Nothing for a blank
/// `prefix`.
pub fn hole_type_matches(
    pair: &PairFacts<'_>,
    end: usize,
    prefix: &str,
    data: &(impl HoleTypes + HoleSpawns + SystemClasses),
) -> Vec<Possible> {
    let prefix = prefix.trim().to_ascii_uppercase();
    if prefix.is_empty() {
        return Vec::new();
    }
    let mut facts = *pair;
    facts.ends[end].hole_type = None;
    let mut ends = narrow(&facts, data).ends;
    let mut matches = std::mem::take(&mut ends[end].possible);
    matches.retain(|p| p.hole_type.as_str().starts_with(&prefix));
    let mut rest: Vec<HoleType> = data
        .hole_type_codes()
        .into_iter()
        .filter(|t| t.as_str().starts_with(&prefix))
        .filter(|t| !matches.iter().any(|p| &p.hole_type == t))
        .collect();
    rest.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    rest.dedup();
    matches.extend(rest.into_iter().map(|hole_type| Possible {
        hole_type,
        is_static: false,
    }));
    matches
}

/// The one value all of `values` are, if there is at least one and none is
/// `None`.
fn agreed<T: PartialEq>(mut values: impl Iterator<Item = Option<T>>) -> Option<T> {
    let first = values.next()??;
    values.all(|v| v.as_ref() == Some(&first)).then_some(first)
}

/// The system an end sits in, as far as which types can sit there goes.
#[derive(Debug, Clone)]
enum Place {
    /// A known system: its class if static data knows it, and its statics.
    Known(Option<TargetClass>, Vec<HoleType>),
    /// An unknown system, and its class if something gives it.
    Unknown(Option<TargetClass>),
}

impl Place {
    fn class(&self) -> Option<TargetClass> {
        match self {
            Place::Known(class, _) | Place::Unknown(class) => *class,
        }
    }

    /// Whether `hole_type` can sit in a system here: in a known system, a
    /// type that spawns in its class (not shattered-only) or one of its
    /// statics; in an unknown system, a type that spawns in some system of
    /// its class. A type with no spawn data can sit anywhere.
    fn holds(&self, hole_type: &HoleType, data: &impl HoleSpawns) -> bool {
        let Some(class) = self.class() else {
            return true;
        };
        let Some(spawns) = data.spawn_classes(hole_type) else {
            return true;
        };
        match self {
            Place::Known(_, statics) => {
                spawns.iter().any(|s| s.class == class && !s.shattered_only)
                    || statics.contains(hole_type)
            }
            Place::Unknown(_) => spawns.iter().any(|s| s.class == class),
        }
    }
}

/// The class end `i` of `pair` leads into, given or hand-set, and its
/// hand-set class when that is overridden. A known far system's class
/// beats the end's entered type's, which beats a hand-set one.
fn led_into(
    pair: &PairFacts<'_>,
    i: usize,
    data: &(impl HoleTypes + SystemClasses),
) -> (Option<Resolved<TargetClass>>, Option<TargetClass>) {
    let end = &pair.ends[i];
    let far_system = pair.ends[1 - i].system.and_then(|s| data.class_of(s));
    let own_type = end
        .hole_type
        .and_then(|t| data.lookup(t))
        .and_then(|info| info.target);
    let resolved = |value, provenance| Some(Resolved { value, provenance });
    match (far_system.or(own_type), end.hand_set_class) {
        (Some(given), hand_set) => (
            resolved(given, Provenance::Given),
            hand_set.filter(|&h| h != given),
        ),
        (None, Some(hand_set)) => (resolved(hand_set, Provenance::HandSet), None),
        (None, None) => (None, None),
    }
}

/// A possible pair: the end holding a type that isn't a K162, and that
/// type. The other end holds a K162.
type Pair = (usize, HoleType);

/// Every pair that fits the facts, with `size` the hand-set size if it
/// counts.
fn pairs(
    pair: &PairFacts<'_>,
    places: &[Place; 2],
    size: Option<Size>,
    data: &(impl HoleTypes + HoleSpawns),
) -> Vec<Pair> {
    let mut types = data.hole_type_codes();
    // An entered type static data doesn't know is tried too: with no spawn
    // data or target, it sits anywhere and leads anywhere.
    for end in &pair.ends {
        if let Some(t) = end.hole_type
            && !types.contains(t)
        {
            types.push(t.clone());
        }
    }
    // Looked up once, as each is tried at both ends.
    let types: Vec<_> = types
        .into_iter()
        .filter(|t| !t.is_k162())
        .map(|t| (data.lookup(&t), t))
        .collect();
    let entered = |end: usize| pair.ends[end].hole_type;
    let mut pairs = Vec::new();
    for i in [0, 1] {
        let other = 1 - i;
        if entered(other).is_some_and(|t| !t.is_k162()) {
            continue;
        }
        for (info, t) in &types {
            if entered(i).is_some_and(|e| e != t) {
                continue;
            }
            let sized = match (info, size) {
                (Some(info), Some(size)) => info.size() == size,
                _ => true,
            };
            if !sized {
                continue;
            }
            let leads = match (info.and_then(|i| i.target), places[other].class()) {
                (Some(target), Some(class)) => target == class,
                _ => true,
            };
            if leads && places[i].holds(t, data) {
                pairs.push((i, t.clone()));
            }
        }
    }
    pairs
}

/// End `i`'s possible types across `pairs`, ranked.
fn possible(
    pair: &PairFacts<'_>,
    pairs: &[Pair],
    i: usize,
    data: &(impl HoleTypes + HoleSpawns),
) -> Vec<Possible> {
    let statics_of = |end: usize| {
        pair.ends[end]
            .system
            .map(|s| data.statics_of(s))
            .unwrap_or_default()
    };
    // An end in an unknown system has nothing ranked first.
    let known = pair.ends[i].system.is_some();
    let own_statics = statics_of(i);
    let far_statics = if known { statics_of(1 - i) } else { Vec::new() };
    let k162 = HoleType::parse("K162").expect("K162 is a hole type");
    let mut possible: Vec<Possible> = Vec::new();
    for (end, t) in pairs {
        let (hole_type, is_static) = if *end == i {
            (t.clone(), own_statics.contains(t))
        } else {
            (k162.clone(), far_statics.contains(t))
        };
        match possible.iter_mut().find(|p| p.hole_type == hole_type) {
            Some(p) => p.is_static |= is_static,
            None => possible.push(Possible {
                hole_type,
                is_static,
            }),
        }
    }
    possible.sort_by_cached_key(|p| {
        let target = data.lookup(&p.hole_type).and_then(|info| info.target);
        let class = target.map_or(usize::MAX, |c| {
            TargetClass::all()
                .position(|x| x == c)
                .unwrap_or(usize::MAX)
        });
        (
            !p.is_static,
            !p.hole_type.is_k162(),
            class,
            p.hole_type.as_str().to_owned(),
        )
    });
    possible
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::wormhole::{HoleTypeInfo, SpawnClass};

    use TargetClass::{HighSec, LowSec, NullSec, Pochven, Wormhole};

    /// One hole type of the fake: code, where it leads, size, and spawn
    /// classes (`None`: no spawn data) with a shattered-only flag.
    struct Row {
        code: &'static str,
        target: Option<TargetClass>,
        size: Size,
        spawns: Option<Vec<(TargetClass, bool)>>,
    }

    /// A small static data set.
    struct Data {
        types: Vec<Row>,
    }

    const C2: SystemId = SystemId(31_000_002);
    const C5: SystemId = SystemId(31_000_050);
    const SHATTERED_C4: SystemId = SystemId(31_000_004);
    const C13: SystemId = SystemId(31_000_013);
    const HS: SystemId = SystemId(30_000_001);
    const POCHVEN: SystemId = SystemId(30_000_025);
    const LS: SystemId = SystemId(30_000_002);

    fn row(
        code: &'static str,
        target: Option<TargetClass>,
        size: Size,
        spawns: Option<&[(TargetClass, bool)]>,
    ) -> Row {
        Row {
            code,
            target,
            size,
            spawns: spawns.map(<[_]>::to_vec),
        }
    }

    fn data() -> Data {
        Data {
            types: vec![
                row("K162", None, Size::S, None),
                row(
                    "N062",
                    Some(Wormhole(5)),
                    Size::L,
                    Some(&[(Wormhole(2), false)]),
                ),
                row(
                    "E545",
                    Some(NullSec),
                    Size::L,
                    Some(&[(Wormhole(2), false)]),
                ),
                row(
                    "D382",
                    Some(Wormhole(2)),
                    Size::L,
                    Some(&[(Wormhole(2), false)]),
                ),
                row(
                    "H296",
                    Some(Wormhole(5)),
                    Size::Xl,
                    Some(&[(Wormhole(5), false), (Wormhole(6), false)]),
                ),
                row(
                    "B274",
                    Some(HighSec),
                    Size::L,
                    Some(&[(Wormhole(5), false)]),
                ),
                row(
                    "Z647",
                    Some(HighSec),
                    Size::M,
                    Some(&[(Wormhole(2), false)]),
                ),
                row(
                    "A641",
                    Some(HighSec),
                    Size::M,
                    Some(&[(Wormhole(2), false)]),
                ),
                row("U210", Some(LowSec), Size::L, Some(&[(Wormhole(4), true)])),
                row(
                    "E004",
                    Some(Wormhole(1)),
                    Size::S,
                    Some(&[(Wormhole(13), true)]),
                ),
            ],
        }
    }

    impl Data {
        /// With the data gaps: O753 has no spawn data, and C729 no target.
        fn with_gaps(mut self) -> Self {
            self.types.push(row("O753", Some(LowSec), Size::M, None));
            self.types
                .push(row("C729", None, Size::L, Some(&[(Pochven, false)])));
            self
        }

        fn row(&self, hole_type: &HoleType) -> Option<&Row> {
            self.types.iter().find(|r| r.code == hole_type.as_str())
        }
    }

    impl HoleTypes for Data {
        fn lookup(&self, hole_type: &HoleType) -> Option<HoleTypeInfo> {
            let row = self.row(hole_type)?;
            let max_jump_mass_kg = match row.size {
                Size::S => 5_000_000,
                Size::M => 62_000_000,
                Size::L => 375_000_000,
                Size::Xl => 1_000_000_000,
            };
            Some(HoleTypeInfo {
                lifetime: Duration::from_secs(16 * 3600),
                max_mass_kg: 2_000_000_000,
                max_jump_mass_kg,
                target: row.target,
            })
        }

        fn longest_lifetime(&self) -> Duration {
            Duration::from_secs(48 * 3600)
        }
    }

    impl HoleSpawns for Data {
        fn hole_type_codes(&self) -> Vec<HoleType> {
            self.types.iter().map(|r| hole(r.code)).collect()
        }

        fn spawn_classes(&self, hole_type: &HoleType) -> Option<Vec<SpawnClass>> {
            self.row(hole_type)?.spawns.as_ref().map(|s| {
                s.iter()
                    .map(|&(class, shattered_only)| SpawnClass {
                        class,
                        shattered_only,
                    })
                    .collect()
            })
        }

        fn statics_of(&self, system: SystemId) -> Vec<HoleType> {
            let codes: &[&str] = match system {
                C2 => &["N062", "E545"],
                C5 => &["H296"],
                SHATTERED_C4 => &["U210"],
                C13 => &["E004"],
                POCHVEN => &["C729"],
                _ => &[],
            };
            codes.iter().map(|c| hole(c)).collect()
        }
    }

    impl SystemClasses for Data {
        fn class_of(&self, system: SystemId) -> Option<TargetClass> {
            match system {
                C2 => Some(Wormhole(2)),
                C5 => Some(Wormhole(5)),
                SHATTERED_C4 => Some(Wormhole(4)),
                C13 => Some(Wormhole(13)),
                HS => Some(HighSec),
                POCHVEN => Some(Pochven),
                LS => Some(LowSec),
                _ => None,
            }
        }
    }

    fn hole(code: &str) -> HoleType {
        HoleType::parse(code).unwrap()
    }

    /// An end in `system`, with nothing else known.
    fn in_system(system: SystemId) -> EndFacts<'static> {
        EndFacts {
            system: Some(system),
            ..EndFacts::default()
        }
    }

    /// An end in an unknown system, with nothing else known.
    fn unknown() -> EndFacts<'static> {
        EndFacts::default()
    }

    fn pair<'a>(near: EndFacts<'a>, far: EndFacts<'a>) -> PairFacts<'a> {
        PairFacts {
            ends: [near, far],
            hand_set_size: None,
        }
    }

    /// An end's possible types as written in a chip: `★` before a static.
    fn chips(end: &EndNarrowing) -> Vec<String> {
        end.possible
            .iter()
            .map(|p| {
                let star = if p.is_static { "★" } else { "" };
                format!("{star}{}", p.hole_type)
            })
            .collect()
    }

    /// The matches for `prefix` at end `i` of `facts`, as chips.
    fn matches(facts: &PairFacts<'_>, i: usize, prefix: &str) -> Vec<String> {
        hole_type_matches(facts, i, prefix, &data())
            .iter()
            .map(|p| {
                let star = if p.is_static { "★" } else { "" };
                format!("{star}{}", p.hole_type)
            })
            .collect()
    }

    #[test]
    fn a_match_is_a_case_insensitive_prefix_of_the_code() {
        let facts = pair(in_system(C2), unknown());
        assert_eq!(matches(&facts, 0, "n0"), ["★N062"]);
        assert_eq!(matches(&facts, 0, "k1"), ["K162"]);
        assert_eq!(matches(&facts, 0, " N06 "), ["★N062"]);
        assert!(matches(&facts, 0, "X9").is_empty());
    }

    #[test]
    fn fitting_types_come_first_then_the_others_in_code_order() {
        // In a C5, E545 and E004 can't sit: both follow, by code, though
        // static data lists E545 first.
        let c5 = pair(in_system(C5), unknown());
        assert_eq!(matches(&c5, 0, "e"), ["E004", "E545"]);
        // In a C2, the static E545 fits: first, flagged.
        let c2 = pair(in_system(C2), unknown());
        assert_eq!(matches(&c2, 0, "e"), ["★E545", "E004"]);
        // Fitting types keep their ranking, statics first.
        assert_eq!(matches(&c5, 0, "h"), ["★H296"]);
    }

    #[test]
    fn the_type_entered_on_the_end_is_ignored_but_the_other_end_counts() {
        let n062 = hole("N062");
        let entered = EndFacts {
            hole_type: Some(&n062),
            ..in_system(C2)
        };
        // As if nothing were entered here: the static E545 still fits.
        assert_eq!(
            matches(&pair(entered, unknown()), 0, "e"),
            ["★E545", "E004"]
        );
        // A type entered on the far end still counts: this end is a K162.
        let h296 = hole("H296");
        let far = EndFacts {
            hole_type: Some(&h296),
            ..unknown()
        };
        let facts = pair(in_system(C2), far);
        assert_eq!(matches(&facts, 0, "k"), ["K162"]);
        assert_eq!(matches(&facts, 0, "e"), ["E004", "E545"]);
    }

    #[test]
    fn every_known_type_is_reachable() {
        let data = data().with_gaps();
        let facts = pair(in_system(C2), unknown());
        for t in data.hole_type_codes() {
            let found = hole_type_matches(&facts, 0, t.as_str(), &data);
            assert_eq!(found.iter().filter(|p| p.hole_type == t).count(), 1, "{t}");
        }
        assert!(hole_type_matches(&facts, 0, "  ", &data).is_empty());
    }

    #[test]
    fn pairs_come_from_both_directions() {
        let n = narrow(&pair(in_system(C2), unknown()), &data());
        // From this end: each type that can sit in the C2, with a K162 at
        // the far end. From the far end: a K162 here, with each type that
        // can sit anywhere and leads to a C2 (D382).
        assert_eq!(
            chips(&n.ends[0]),
            ["★E545", "★N062", "K162", "A641", "Z647", "D382"]
        );
        assert_eq!(chips(&n.ends[1]), ["K162", "D382"]);
        assert!(!n.no_pair_fits);
    }

    #[test]
    fn statics_come_first_then_k162_then_by_class_then_by_code() {
        let n = narrow(&pair(in_system(C2), unknown()), &data());
        // Statics (NS before C5), K162, then HS (by code), then C2.
        assert_eq!(
            chips(&n.ends[0]),
            ["★E545", "★N062", "K162", "A641", "Z647", "D382"]
        );
    }

    #[test]
    fn a_k162_counts_as_a_static_when_a_static_of_the_known_far_system_fits() {
        // C5 to C2: nothing in a C5 leads to a C2, so this end is a K162,
        // whose other end is the C2's static N062.
        let n = narrow(&pair(in_system(C5), in_system(C2)), &data());
        assert_eq!(chips(&n.ends[0]), ["★K162"]);
        assert_eq!(chips(&n.ends[1]), ["★N062"]);
    }

    #[test]
    fn an_end_in_an_unknown_system_has_nothing_ranked_first() {
        let n = narrow(&pair(in_system(C5), unknown()), &data());
        assert_eq!(chips(&n.ends[0]), ["★H296", "K162", "B274"]);
        // H296 and N062 can be the far end (they lead to a C5), but are no
        // statics there.
        assert_eq!(chips(&n.ends[1]), ["K162", "H296", "N062"]);
    }

    #[test]
    fn statics_bring_in_shattered_only_and_c13_types() {
        let shattered = narrow(&pair(in_system(SHATTERED_C4), unknown()), &data());
        assert_eq!(chips(&shattered.ends[0]), ["★U210"]);
        let c13 = narrow(&pair(in_system(C13), unknown()), &data());
        assert_eq!(chips(&c13.ends[0]), ["★E004"]);
        // A type that spawns only in shattered systems isn't offered
        // anywhere else, even where its class is right.
        let c5 = narrow(&pair(in_system(C5), unknown()), &data());
        assert!(!chips(&c5.ends[0]).contains(&"U210".to_owned()));
    }

    /// An end in `system` whose signature a member marked as leading to
    /// `class`.
    fn leading_to(system: SystemId, class: TargetClass) -> EndFacts<'static> {
        EndFacts {
            hand_set_class: Some(class),
            ..in_system(system)
        }
    }

    #[test]
    fn an_unknown_system_with_no_class_takes_any_type() {
        // Into high-sec, from anywhere: every type that leads there.
        let n = narrow(&pair(in_system(HS), unknown()), &data());
        assert_eq!(chips(&n.ends[0]), ["K162"]);
        assert_eq!(chips(&n.ends[1]), ["A641", "B274", "Z647"]);
    }

    #[test]
    fn an_unknown_system_with_a_hand_set_class_takes_types_of_that_class() {
        // B274 spawns in C5s, A641 and Z647 in C2s.
        let n = narrow(&pair(leading_to(HS, Wormhole(5)), unknown()), &data());
        assert_eq!(chips(&n.ends[0]), ["K162"]);
        assert_eq!(chips(&n.ends[1]), ["B274"]);
        // From this end too: only types leading to that class.
        let n = narrow(&pair(leading_to(C2, Wormhole(5)), unknown()), &data());
        assert_eq!(chips(&n.ends[0]), ["★N062"]);
        assert_eq!(chips(&n.ends[1]), ["K162"]);
    }

    #[test]
    fn an_unknown_system_with_a_hand_set_class_takes_its_shattered_only_types() {
        // U210 spawns only in shattered C4s, any of which the unknown
        // system could be.
        let n = narrow(&pair(leading_to(LS, Wormhole(4)), unknown()), &data());
        assert_eq!(chips(&n.ends[1]), ["U210"]);
        // Nothing in a C2 leads to low-sec.
        let n = narrow(&pair(leading_to(LS, Wormhole(2)), unknown()), &data());
        assert!(chips(&n.ends[1]).is_empty());
    }

    fn given<T>(value: T) -> Option<Resolved<T>> {
        Some(Resolved {
            value,
            provenance: Provenance::Given,
        })
    }

    fn hand_set<T>(value: T) -> Option<Resolved<T>> {
        Some(Resolved {
            value,
            provenance: Provenance::HandSet,
        })
    }

    fn inferred<T>(value: T) -> Option<Resolved<T>> {
        Some(Resolved {
            value,
            provenance: Provenance::Inferred,
        })
    }

    /// `end` with `hole_type` entered.
    fn entered<'a>(end: EndFacts<'a>, hole_type: &'a HoleType) -> EndFacts<'a> {
        EndFacts {
            hole_type: Some(hole_type),
            ..end
        }
    }

    #[test]
    fn a_known_far_systems_class_beats_a_hand_set_one() {
        // A C2 signature marked as leading to a C3, then found to lead to
        // the C5: the C5 counts, and the C3 is overridden.
        let n = narrow(&pair(leading_to(C2, Wormhole(3)), in_system(C5)), &data());
        assert_eq!(n.ends[0].class, given(Wormhole(5)));
        assert_eq!(n.ends[0].overridden_class, Some(Wormhole(3)));
        assert_eq!(chips(&n.ends[0]), ["★N062"]);
        assert!(!n.no_pair_fits);
    }

    #[test]
    fn an_entered_types_class_beats_a_hand_set_one() {
        let h296 = hole("H296");
        let n = narrow(
            &pair(entered(leading_to(C5, Wormhole(3)), &h296), unknown()),
            &data(),
        );
        assert_eq!(n.ends[0].class, given(Wormhole(5)));
        assert_eq!(n.ends[0].overridden_class, Some(Wormhole(3)));
        assert!(!n.no_pair_fits);
    }

    #[test]
    fn a_hand_set_class_counts_while_nothing_gives_one() {
        let k162 = hole("K162");
        let n = narrow(
            &pair(entered(leading_to(HS, Wormhole(5)), &k162), unknown()),
            &data(),
        );
        assert_eq!(n.ends[0].class, hand_set(Wormhole(5)));
        assert_eq!(n.ends[0].overridden_class, None);
        assert_eq!(chips(&n.ends[1]), ["B274"]);
        // The far end leads into the known system.
        assert_eq!(n.ends[1].class, given(HighSec));
    }

    /// `pair` with a size set by hand.
    fn sized(pair: PairFacts<'_>, size: Size) -> PairFacts<'_> {
        PairFacts {
            hand_set_size: Some(size),
            ..pair
        }
    }

    #[test]
    fn a_hand_set_size_narrows_by_the_non_k162_end() {
        // Into high-sec: B274 is L, A641 and Z647 are M.
        let n = narrow(&sized(pair(in_system(HS), unknown()), Size::M), &data());
        assert_eq!(chips(&n.ends[1]), ["A641", "Z647"]);
        assert_eq!(n.size, hand_set(Size::M));
    }

    #[test]
    fn an_entered_types_size_beats_a_hand_set_one() {
        let h296 = hole("H296");
        let n = narrow(
            &sized(pair(entered(in_system(C5), &h296), unknown()), Size::L),
            &data(),
        );
        assert_eq!(n.size, given(Size::Xl));
        assert_eq!(n.overridden_size, Some(Size::L));
        assert!(!n.no_pair_fits, "the overridden size removes no pairs");
    }

    #[test]
    fn a_class_every_pair_agrees_on_is_inferred_while_several_types_are_left() {
        // A641 and Z647 both spawn only in C2s.
        let n = narrow(&sized(pair(in_system(HS), unknown()), Size::M), &data());
        assert_eq!(n.ends[0].class, inferred(Wormhole(2)));
        assert_eq!(n.ends[1].inferred, None, "two types are left");
    }

    #[test]
    fn a_size_every_pair_agrees_on_is_inferred_while_several_types_are_left() {
        // From a C2 into a C2: D382 at either end, both L.
        let n = narrow(&pair(leading_to(C2, Wormhole(2)), unknown()), &data());
        assert_eq!(chips(&n.ends[0]), ["K162", "D382"]);
        assert_eq!(n.size, inferred(Size::L));
    }

    #[test]
    fn the_only_type_left_is_inferred_with_its_class_and_size() {
        // Into high-sec, and L: only B274, which spawns only in C5s.
        let n = narrow(&sized(pair(in_system(HS), unknown()), Size::L), &data());
        assert_eq!(n.ends[0].inferred, Some(hole("K162")));
        assert_eq!(n.ends[1].inferred, Some(hole("B274")));
        assert_eq!(n.ends[0].class, inferred(Wormhole(5)));
        assert_eq!(n.ends[1].class, given(HighSec));
    }

    #[test]
    fn the_far_end_of_an_entered_type_is_an_inferred_k162() {
        let h296 = hole("H296");
        let n = narrow(&pair(entered(in_system(C5), &h296), unknown()), &data());
        assert_eq!(n.ends[1].inferred, Some(hole("K162")));
        assert_eq!(n.size, given(Size::Xl));
    }

    #[test]
    fn an_entered_type_is_never_inferred_even_when_it_is_the_only_one_left() {
        let k162 = hole("K162");
        let n = narrow(
            &sized(pair(entered(in_system(HS), &k162), unknown()), Size::L),
            &data(),
        );
        assert_eq!(chips(&n.ends[0]), ["K162"]);
        assert_eq!(n.ends[0].inferred, None);
    }

    #[test]
    fn no_pair_fits_both_ends_entered_as_k162() {
        let k162 = hole("K162");
        let n = narrow(
            &pair(entered(in_system(C2), &k162), entered(in_system(C5), &k162)),
            &data(),
        );
        assert!(n.no_pair_fits);
        assert!(n.ends.iter().all(|e| e.possible.is_empty()));
    }

    #[test]
    fn no_pair_fits_a_type_entered_where_it_cannot_sit() {
        // H296 spawns only in C5s and C6s.
        let h296 = hole("H296");
        let n = narrow(&pair(entered(in_system(C2), &h296), unknown()), &data());
        assert!(n.no_pair_fits);
    }

    #[test]
    fn no_pair_fits_a_hand_set_class_nothing_leads_to() {
        // Nothing in a C2 leads to low-sec.
        let n = narrow(&pair(leading_to(LS, Wormhole(2)), unknown()), &data());
        assert!(n.no_pair_fits);
    }

    #[test]
    fn an_unknown_entered_type_only_fixes_the_far_end_as_a_k162() {
        let unknown_type = hole("Q999");
        let n = narrow(
            &sized(
                pair(
                    entered(leading_to(C2, Wormhole(3)), &unknown_type),
                    unknown(),
                ),
                Size::S,
            ),
            &data(),
        );
        assert_eq!(chips(&n.ends[0]), ["Q999"]);
        assert_eq!(n.ends[1].inferred, Some(hole("K162")));
        // It gives no class or size, so the hand-set ones count.
        assert_eq!(n.ends[0].class, hand_set(Wormhole(3)));
        assert_eq!(n.size, hand_set(Size::S));
        assert!(!n.no_pair_fits);
    }

    #[test]
    fn a_type_with_no_spawn_data_can_sit_anywhere() {
        // O753 leads to low-sec, from anywhere. (The K162's other end is
        // C729, which has no target class.)
        let n = narrow(&pair(in_system(C13), unknown()), &data().with_gaps());
        assert_eq!(chips(&n.ends[0]), ["★E004", "K162", "O753"]);
        let o753 = hole("O753");
        let n = narrow(
            &pair(entered(in_system(C13), &o753), unknown()),
            &data().with_gaps(),
        );
        assert!(!n.no_pair_fits);
    }

    #[test]
    fn a_type_with_no_target_class_matches_any_far_class() {
        // C729, Pochven's static, could lead to the C2.
        let n = narrow(
            &pair(in_system(POCHVEN), in_system(C2)),
            &data().with_gaps(),
        );
        assert_eq!(chips(&n.ends[0]), ["★C729"]);
        let c729 = hole("C729");
        let n = narrow(
            &pair(entered(in_system(POCHVEN), &c729), in_system(HS)),
            &data().with_gaps(),
        );
        assert!(!n.no_pair_fits);
        assert_eq!(n.ends[0].class, given(HighSec));
        assert_eq!(n.ends[0].overridden_class, None);
    }

    /// A connection from `a` to `b`, with nothing entered.
    fn connection(a: SystemId, b: SystemId) -> Connection {
        Connection::new(a, b, crate::time::Timestamp(0)).unwrap()
    }

    /// A system static data has no class for.
    const NO_CLASS: SystemId = SystemId(30_000_999);

    #[test]
    fn a_claimed_hand_set_class_the_known_far_system_contradicts_is_overridden() {
        // C2 to C5: the C2 end leads into a C5, the C5 end into a C2.
        let c = connection(C2, C5);
        let n = narrow_connection(&c, [Some(Wormhole(3)), Some(Wormhole(2))], &data());
        assert_eq!(n.ends[0].class, given(Wormhole(5)));
        assert_eq!(n.ends[0].overridden_class, Some(Wormhole(3)));
        assert_eq!(n.ends[1].overridden_class, None, "it agrees with the C2");
        assert!(n.has_warning());
        // It narrows nothing: only the warning tells them apart.
        let unclaimed = narrow_connection(&c, [None, None], &data());
        assert_eq!(chips(&n.ends[0]), chips(&unclaimed.ends[0]));
        assert!(!unclaimed.has_warning());
    }

    #[test]
    fn a_claimed_hand_set_class_never_counts_on_a_connection() {
        // Nothing gives the high-sec end a class, yet the hand-set one
        // neither counts nor warns.
        let c = connection(HS, NO_CLASS);
        let claimed = narrow_connection(&c, [Some(Wormhole(5)), None], &data());
        assert_eq!(claimed, narrow_connection(&c, [None, None], &data()));
        assert_eq!(claimed.ends[0].overridden_class, None);
    }
}
