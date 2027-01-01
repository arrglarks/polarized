//! **Routes**: ways from one system to any other over stargates and a map's
//! connections, mixed freely (spec #614).
//!
//! Every rule about which connections a route may use and which route is the
//! best is here and nowhere else; the numbers in the comments (C1 to C6, R1
//! to R11) are the spec's. The rules hold for routes only: what the map
//! shows, [`jumps_from`](crate::jumps_from) and kill warnings know nothing
//! of them (C6).
//!
//! [`Routes::find`] searches once without **doubtful connections** and once
//! with them, from one start to every system, so [`Routes::to`] answers for
//! any number of destinations.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap};

use serde::{Deserialize, Serialize};

use crate::connection::{Connection, EolStage, MassState};
use crate::document::MapState;
use crate::hole::connections_on_map;
use crate::system::SystemId;
use crate::time::Timestamp;
use crate::wormhole::{
    Estimate, GateGraph, HoleSpawns, HoleTypes, LifeStatus, Size, SystemClasses, SystemSecurity,
    dies_at_with, estimate, estimate_and_size,
};

/// No route passes through Zarzakh, as its gates would lock the pilot in
/// (R5).
const ZARZAKH: SystemId = SystemId(30_100_000);

/// Pochven's three Home systems, Kino, Archee and Niarja: entering one by
/// gate needs standing (R6).
const POCHVEN_HOMES: [SystemId; 3] = [
    SystemId(30_001_372),
    SystemId(30_002_702),
    SystemId(30_003_504),
];

/// Which routes a member prefers (R2). None of them refuses a system: a
/// destination has no route only when none exists at all (R3). An installation
/// stores the one its user chose by these names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preference {
    /// The fewest jumps.
    #[default]
    Shorter,
    /// The fewest low-sec and null-sec systems, a null-sec one counting
    /// twice, then the fewest jumps.
    Safer,
    /// The fewest high-sec and null-sec systems, a null-sec one counting
    /// twice, then the fewest jumps.
    LessSecure,
}

impl Preference {
    /// How much entering a system of this security counts against a route.
    fn unwanted(self, security: Security) -> u32 {
        match (self, security) {
            (Self::Shorter, _)
            | (Self::Safer, Security::High)
            | (Self::LessSecure, Security::Low) => 0,
            (Self::Safer, Security::Low) | (Self::LessSecure, Security::High) => 1,
            (Self::Safer | Self::LessSecure, Security::Null) => 2,
        }
    }
}

/// What a member has set for routes. The default is what counts for whoever
/// has chosen nothing (L13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteSettings {
    pub preference: Preference,
    /// The last end-of-life stage still counted on, after which a connection
    /// is doubtful: with EOL 1h both stages are, with `None` neither.
    pub eol: Option<EolStage>,
    /// The worst mass state still counted on, past which a connection is
    /// doubtful: with mass critical both states are, with `None` neither.
    pub mass: Option<MassState>,
    /// The smallest hole the member fits through. A connection known to be
    /// smaller is never used, and one of unknown size is doubtful. With
    /// `None` size plays no part.
    pub smallest_hole: Option<Size>,
}

impl Default for RouteSettings {
    fn default() -> Self {
        Self {
            preference: Preference::default(),
            eol: Some(EolStage::Eol4h),
            mass: Some(MassState::Reduced),
            smallest_hole: None,
        }
    }
}

/// What entering a system counts as (R1), by its unrounded security status
/// and never its class. J-space, Thera and Pochven are therefore null-sec.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Security {
    /// From 0.45.
    High,
    /// Above 0.0.
    Low,
    /// 0.0 or less, or not known.
    Null,
}

impl Security {
    /// What a system of security status `status` counts as.
    pub fn of(status: Option<f64>) -> Self {
        match status {
            Some(status) if status >= 0.45 => Self::High,
            Some(status) if status > 0.0 => Self::Low,
            _ => Self::Null,
        }
    }
}

/// The routes to one destination (R8).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoutesTo<'a> {
    /// The best route without a doubtful connection.
    pub main: Option<Route<'a>>,
    /// The best route with doubtful connections, if it is better than the
    /// main one by the preference or there is no main one.
    pub doubtful: Option<Route<'a>>,
}

/// A way from one system to another, in full.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route<'a> {
    pub start: SystemId,
    /// Every system entered, in order. The last one is the destination; none
    /// if that is the start.
    pub steps: Vec<Step<'a>>,
}

/// A system a route enters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step<'a> {
    pub system: SystemId,
    pub security: Security,
    pub entered: Entered<'a>,
}

/// How a route enters a system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entered<'a> {
    Gate,
    /// Through this connection, the best one between the two systems (R10).
    Connection {
        /// Recorded as two entries, it is the one
        /// [`merged_connection`](crate::merged_connection) of them.
        connection: &'a Connection,
        doubtful: bool,
    },
}

/// Something to know before flying a route.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Note {
    /// It leaves Zarzakh by gate, and the pilot may be locked to the one
    /// they came in by (R5).
    GateLock,
    /// It enters this Pochven Home system by gate, which needs standing (R6).
    PochvenStanding(SystemId),
}

impl Route<'_> {
    /// How many jumps it takes: 0 when the destination is the start (R4).
    pub fn jumps(&self) -> u32 {
        self.steps.len() as u32
    }

    /// The systems whose chains it goes through (D9 of #745): the one it
    /// starts in, and both ends of every connection it takes. A chain that it
    /// only enters and leaves by gate isn't, as it needs nothing of that.
    ///
    /// The start counts whichever way it leaves, as a chain that the route
    /// shows can move the start into it: a character whose jump is held is
    /// shown there then. If that let the chain hide again, the character would
    /// go back, and so on.
    pub fn goes_through(&self) -> BTreeSet<SystemId> {
        let mut systems = BTreeSet::from([self.start]);
        for step in &self.steps {
            if let Entered::Connection { connection, .. } = step.entered {
                systems.extend([connection.id.low(), connection.id.high()]);
            }
        }
        systems
    }

    /// What to know before flying it.
    pub fn notes(&self) -> Vec<Note> {
        let by_gate = |step: &Step| step.entered == Entered::Gate;
        let mut notes = Vec::new();
        if self.start == ZARZAKH && self.steps.first().is_some_and(by_gate) {
            notes.push(Note::GateLock);
        }
        if let Some(last) = self.steps.last()
            && by_gate(last)
            && POCHVEN_HOMES.contains(&last.system)
        {
            notes.push(Note::PochvenStanding(last.system));
        }
        notes
    }
}

/// The best routes from one system to every other, at one time.
#[derive(Debug, Clone)]
pub struct Routes {
    start: SystemId,
    at: Timestamp,
    connections: Vec<Candidate>,
    stops: Vec<Stop>,
    /// Where each of `stops` is.
    index: HashMap<StopKey, usize>,
    /// How each of `stops` is best reached without doubtful connections.
    main: Vec<Option<Reached>>,
    /// How each of `stops` is best reached with any connection.
    any: Vec<Option<Reached>>,
}

impl Routes {
    /// Searches from `start` over the stargates and the connections on the map
    /// `state`, as they stand at `at`. The same input always gives the same
    /// routes (R11).
    pub fn find(
        state: &MapState,
        data: &(impl GateGraph + SystemSecurity + HoleTypes + HoleSpawns + SystemClasses),
        settings: &RouteSettings,
        start: SystemId,
        at: Timestamp,
    ) -> Self {
        let connections: Vec<Candidate> = connections_on_map(state)
            .filter_map(|c| Candidate::new(c, data, settings))
            .collect();
        let leading = best_connections(&connections, at);

        let stop = |key: StopKey| Stop {
            system: key.system,
            security: Security::of(data.security_of(key.system)),
        };
        let first = StopKey {
            system: start,
            pochven_home_by_gate: false,
        };
        let mut stops = vec![stop(first)];
        let mut index = HashMap::from([(first, 0)]);
        let mut queue = vec![first];
        let mut ways: Vec<Vec<Way>> = Vec::new();
        while let Some(&from) = queue.get(ways.len()) {
            let gates = data.gate_neighbours(from.system).map(|to| (to, None));
            let holes = leading.get(&from.system).into_iter().flatten();
            let mut out = Vec::new();
            if from == first || !from.is_end() {
                for (to, through) in gates.chain(holes.map(|&(to, through)| (to, Some(through)))) {
                    let key = StopKey {
                        system: to,
                        pochven_home_by_gate: through.is_none() && POCHVEN_HOMES.contains(&to),
                    };
                    let to = *index.entry(key).or_insert_with(|| {
                        stops.push(stop(key));
                        queue.push(key);
                        stops.len() - 1
                    });
                    out.push(Way { to, through });
                }
            }
            ways.push(out);
        }

        let search = |doubtful| search(&stops, &ways, settings.preference, doubtful);
        Self {
            start,
            at,
            connections,
            main: search(false),
            any: search(true),
            stops,
            index,
        }
    }

    /// Where they start.
    pub fn start(&self) -> SystemId {
        self.start
    }

    /// The routes to `destination`, on the map or not.
    pub fn to(&self, destination: SystemId) -> RoutesTo<'_> {
        let main = self.best(&self.main, destination);
        let any = self.best(&self.any, destination);
        // Only the preference makes a second route, not the ties (R8).
        let better = any.filter(|(_, any)| {
            main.is_none_or(|(_, main)| any.cost.by_preference < main.cost.by_preference)
        });
        RoutesTo {
            main: main.and_then(|(stop, _)| self.route(&self.main, stop)),
            doubtful: better.and_then(|(stop, _)| self.route(&self.any, stop)),
        }
    }

    /// Whether any connection's standing at `at` is another one than when
    /// these routes were found, so that they may no longer be the best. It
    /// takes no search.
    pub fn standing_differs_at(&self, at: Timestamp) -> bool {
        self.connections
            .iter()
            .any(|c| c.standing_at(at) != c.standing_at(self.at))
    }

    /// The best way `search` found into `system`, and the stop it ends at.
    fn best(&self, search: &[Option<Reached>], system: SystemId) -> Option<(usize, Reached)> {
        [false, true]
            .into_iter()
            .filter_map(|pochven_home_by_gate| {
                let stop = *self.index.get(&StopKey {
                    system,
                    pochven_home_by_gate,
                })?;
                Some((stop, search[stop]?))
            })
            .min_by_key(|(_, reached)| reached.rank())
    }

    /// The route `search` found to `stop`.
    fn route(&self, search: &[Option<Reached>], mut stop: usize) -> Option<Route<'_>> {
        let mut steps = Vec::new();
        while let Some(jump) = search[stop]?.last {
            let Stop { system, security } = self.stops[stop];
            steps.push(Step {
                system,
                security,
                entered: match jump.through {
                    None => Entered::Gate,
                    Some(through) => Entered::Connection {
                        connection: &self.connections[through.connection].connection,
                        doubtful: through.doubtful,
                    },
                },
            });
            stop = jump.from;
        }
        steps.reverse();
        Some(Route {
            start: self.start,
            steps,
        })
    }
}

/// How routes may use a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Standing {
    /// On either route.
    CountedOn,
    /// Only on the second one (C3).
    Doubtful,
    /// On neither (C2).
    Unusable,
}

/// A connection on the map that routes could use at some time, with what
/// decides its standing at any time.
#[derive(Debug, Clone)]
struct Candidate {
    connection: Connection,
    /// Whether its mass state or size makes it doubtful, whatever its age.
    doubtful: bool,
    /// The last end-of-life stage counted on.
    eol: Option<EolStage>,
    /// `None` with no EOL report and no known hole type: it then has no
    /// end-of-life stages to go by.
    estimate: Option<Estimate>,
    /// When it is no longer used.
    gone_at: Timestamp,
}

impl Candidate {
    /// `connection`, one hole however it is recorded (C1), or `None` if no
    /// route may use it at any time: it is collapsed, or known to be too small
    /// (C2).
    fn new(
        connection: Connection,
        data: &(impl HoleTypes + HoleSpawns + SystemClasses),
        settings: &RouteSettings,
    ) -> Option<Self> {
        if connection.is_collapsed() {
            return None;
        }
        // The estimate's times don't depend on the time it is made for.
        let made_for = connection.first_seen;
        let (estimate, unknown_size) = match settings.smallest_hole {
            None => (estimate(&connection, data, made_for), false),
            Some(smallest) => match estimate_and_size(&connection, data, made_for) {
                (_, Some(size)) if size < smallest => return None,
                (estimate, size) => (estimate, size.is_none()),
            },
        };
        let mass = connection.mass.as_ref().map(|report| report.value);
        Some(Self {
            doubtful: unknown_size || mass > settings.mass,
            eol: settings.eol,
            gone_at: dies_at_with(&connection, estimate, data),
            estimate,
            connection,
        })
    }

    fn standing_at(&self, at: Timestamp) -> Standing {
        if at >= self.gone_at {
            return Standing::Unusable;
        }
        let stage = self.estimate.and_then(|e| match e.status_at(at) {
            LifeStatus::Eol4h => Some(EolStage::Eol4h),
            LifeStatus::Eol1h => Some(EolStage::Eol1h),
            LifeStatus::Fresh | LifeStatus::Expired => None,
        });
        if self.doubtful || stage > self.eol {
            Standing::Doubtful
        } else {
            Standing::CountedOn
        }
    }
}

/// The connection a jump goes through, by its place among the candidates.
#[derive(Debug, Clone, Copy)]
struct Through {
    connection: usize,
    doubtful: bool,
}

/// From each system, where connections lead at `at`: for every pair of
/// systems the one that isn't doubtful if there is one, then the better mass
/// state, then the one that lasts longest, then the lower ID (R10). The best
/// of all is doubtful only when every one is, so it serves both searches.
fn best_connections(
    connections: &[Candidate],
    at: Timestamp,
) -> HashMap<SystemId, Vec<(SystemId, Through)>> {
    let rank = |through: &Through| {
        let candidate = &connections[through.connection];
        let mass = candidate.connection.mass.as_ref().map(|r| r.value);
        // Candidates are in ID order.
        (
            through.doubtful,
            mass,
            Reverse(candidate.gone_at),
            through.connection,
        )
    };
    let mut best: HashMap<(SystemId, SystemId), Through> = HashMap::new();
    for (connection, candidate) in connections.iter().enumerate() {
        let doubtful = match candidate.standing_at(at) {
            Standing::CountedOn => false,
            Standing::Doubtful => true,
            Standing::Unusable => continue,
        };
        let through = Through {
            connection,
            doubtful,
        };
        let id = candidate.connection.id;
        let so_far = best.entry((id.low(), id.high())).or_insert(through);
        if rank(&through) < rank(so_far) {
            *so_far = through;
        }
    }
    let mut leading: HashMap<SystemId, Vec<(SystemId, Through)>> = HashMap::new();
    for ((low, high), through) in best {
        leading.entry(low).or_default().push((high, through));
        leading.entry(high).or_default().push((low, through));
    }
    leading
}

/// What tells two stops of a search apart: the system, and whether it is a
/// Pochven Home system entered by gate. Going on is only possible from the
/// same system entered through a connection, so that is another stop (R6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct StopKey {
    system: SystemId,
    pochven_home_by_gate: bool,
}

impl StopKey {
    /// Whether a route that comes here ends here.
    fn is_end(self) -> bool {
        self.pochven_home_by_gate || self.system == ZARZAKH
    }
}

/// Where a search can get to. The start is the first one.
#[derive(Debug, Clone, Copy)]
struct Stop {
    system: SystemId,
    security: Security,
}

/// A jump from one stop to another, by gate if it goes through no connection.
#[derive(Debug, Clone, Copy)]
struct Way {
    to: usize,
    through: Option<Through>,
}

/// The best way found to a stop.
#[derive(Debug, Clone, Copy)]
struct Reached {
    cost: Cost,
    /// The jump into it. `None` for the start.
    last: Option<LastJump>,
}

/// The last jump of a way to a stop.
#[derive(Debug, Clone, Copy)]
struct LastJump {
    from: usize,
    from_system: SystemId,
    through: Option<Through>,
}

impl Reached {
    /// What the better of two ways to the same system is lower in. The last
    /// tie-break is the lower ID of the system before it (R9), and so on back
    /// to the start.
    fn rank(&self) -> (Cost, Option<SystemId>) {
        (self.cost, self.last.map(|jump| jump.from_system))
    }
}

/// What a route costs, the lower the better: what the preference compares
/// first, then what settles ties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Cost {
    by_preference: ByPreference,
    ties: Ties,
}

/// What a preference compares, in its order (R2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
struct ByPreference {
    unwanted: u32,
    jumps: u32,
}

/// What settles a tie by the preference, in its order (R9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Ties {
    /// Under Shorter only: what Safer would count.
    unsafe_systems: u32,
    doubtful: u32,
    connections: u32,
}

impl Cost {
    /// The cost with one more jump, into a system of this security.
    fn and_jump(
        self,
        preference: Preference,
        security: Security,
        through: Option<Through>,
    ) -> Self {
        let unsafe_system = match preference {
            Preference::Shorter => Preference::Safer.unwanted(security),
            Preference::Safer | Preference::LessSecure => 0,
        };
        Self {
            by_preference: ByPreference {
                unwanted: self.by_preference.unwanted + preference.unwanted(security),
                jumps: self.by_preference.jumps + 1,
            },
            ties: Ties {
                unsafe_systems: self.ties.unsafe_systems + unsafe_system,
                doubtful: self.ties.doubtful + u32::from(through.is_some_and(|t| t.doubtful)),
                connections: self.ties.connections + u32::from(through.is_some()),
            },
        }
    }
}

/// The best way from the first of `stops` to each of them, over `ways`, those
/// that lead out of each. `doubtful` is whether it may take a doubtful
/// connection.
fn search(
    stops: &[Stop],
    ways: &[Vec<Way>],
    preference: Preference,
    doubtful: bool,
) -> Vec<Option<Reached>> {
    let start = Reached {
        cost: Cost::default(),
        last: None,
    };
    let mut best = vec![None; stops.len()];
    best[0] = Some(start);
    let mut queue = BinaryHeap::from([Reverse((start.cost, 0))]);
    while let Some(Reverse((cost, from))) = queue.pop() {
        // Every jump adds to the cost, so a stop's best way is known by the
        // time it is first taken from the queue, ties included.
        if best[from].is_some_and(|b: Reached| b.cost < cost) {
            continue;
        }
        for way in &ways[from] {
            if !doubtful && way.through.is_some_and(|through| through.doubtful) {
                continue;
            }
            let reached = Reached {
                cost: cost.and_jump(preference, stops[way.to].security, way.through),
                last: Some(LastJump {
                    from,
                    from_system: stops[from].system,
                    through: way.through,
                }),
            };
            let so_far = &mut best[way.to];
            if so_far.is_none_or(|b| reached.rank() < b.rank()) {
                *so_far = Some(reached);
                queue.push(Reverse((reached.cost, way.to)));
            }
        }
    }
    best
}
