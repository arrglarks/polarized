//! Topic `destinations`: how far the systems on the Destinations list are
//! from where the member is looking (spec #614).

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use super::{EstimateTimes, MassState, Size, UiMapId};

/// Topic `destinations`: the active map's Destinations list, with the routes
/// to each from the selected system. Apart from
/// [`ActiveMapView`](super::ActiveMapView), so that a route never lays the
/// map out again. Pushed only when it changes; changes are combined as for
/// `ActiveMapView`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct Destinations {
    /// The map this is for (the active map), or `null` when there is none.
    pub map_id: Option<UiMapId>,
    /// Where the routes start, or `null` when nowhere: the destinations then
    /// have no routes. It can differ for a moment from
    /// [`MapView::selected`](super::MapView::selected), as the two topics
    /// are pushed apart: the counts are for this one.
    pub start: Option<RouteStart>,
    /// The preference the routes were chosen by.
    pub preference: RoutePreference,
    /// Whether this member may add and remove map-wide destinations: as for
    /// the map's homes.
    pub may_edit_map_wide: bool,
    /// The destinations in the order they are shown: the start, the others
    /// by the main route's jumps, those with only a doubtful route by its
    /// jumps, then those with none. Ties by name.
    pub list: Vec<Destination>,
    /// The destination whose route is shown, one of `list`, or `null`. The
    /// only one with its routes in full.
    pub picked: Option<PickedDestination>,
}

/// Where routes start, in the [`Destinations`] topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RouteStart {
    /// As in [`SystemCard::id`](super::SystemCard::id).
    pub system_id: u32,
    pub system_name: String,
    /// The followed character's name, if the start is its system because no
    /// system shows as selected. The start can be on the map then, or not.
    pub character: Option<String>,
}

/// The settings routes are chosen by, in the
/// [`Installation`](super::Installation) topic: what the user chose, or the
/// default until they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub struct RouteSettings {
    /// As [`Destinations::preference`], which is the one its counts are for.
    pub preference: RoutePreference,
    pub eol: RouteEol,
    pub mass: RouteMass,
    pub smallest_hole: SmallestHole,
}

impl From<&polarized_runtime::Settings> for RouteSettings {
    fn from(settings: &polarized_runtime::Settings) -> Self {
        Self {
            preference: settings.route_preference.unwrap_or_default().into(),
            eol: settings.route_eol.unwrap_or_default().into(),
            mass: settings.route_mass.unwrap_or_default().into(),
            smallest_hole: settings.route_smallest_hole.unwrap_or_default().into(),
        }
    }
}

/// What they are until the user chooses, which the settings decide.
impl Default for RouteSettings {
    fn default() -> Self {
        (&polarized_runtime::Settings::default()).into()
    }
}

/// Which routes the member prefers. None of them refuses a system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum RoutePreference {
    /// The fewest jumps.
    Shorter,
    /// Through as little low-sec and null-sec as there can be.
    Safer,
    /// Through as little high-sec and null-sec as there can be.
    LessSecure,
}

impl From<polarized_runtime::Preference> for RoutePreference {
    fn from(preference: polarized_runtime::Preference) -> Self {
        match preference {
            polarized_runtime::Preference::Shorter => Self::Shorter,
            polarized_runtime::Preference::Safer => Self::Safer,
            polarized_runtime::Preference::LessSecure => Self::LessSecure,
        }
    }
}

impl From<RoutePreference> for polarized_runtime::Preference {
    fn from(preference: RoutePreference) -> Self {
        match preference {
            RoutePreference::Shorter => Self::Shorter,
            RoutePreference::Safer => Self::Safer,
            RoutePreference::LessSecure => Self::LessSecure,
        }
    }
}

/// Which connections near their end of life routes count on. The others are
/// doubtful.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum RouteEol {
    None,
    /// Those at EOL 4h.
    Eol4h,
    /// Those at EOL 1h too.
    Eol1h,
}

impl From<polarized_runtime::RouteEol> for RouteEol {
    fn from(choice: polarized_runtime::RouteEol) -> Self {
        use polarized_runtime::RouteEol as Runtime;
        match choice {
            Runtime::None => Self::None,
            Runtime::Eol4h => Self::Eol4h,
            Runtime::Eol1h => Self::Eol1h,
        }
    }
}

impl From<RouteEol> for polarized_runtime::RouteEol {
    fn from(choice: RouteEol) -> Self {
        match choice {
            RouteEol::None => Self::None,
            RouteEol::Eol4h => Self::Eol4h,
            RouteEol::Eol1h => Self::Eol1h,
        }
    }
}

/// Which connections low on mass routes count on. The others are doubtful.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum RouteMass {
    None,
    /// Those with reduced mass.
    Reduced,
    /// Those with critical mass too.
    Critical,
}

impl From<polarized_runtime::RouteMass> for RouteMass {
    fn from(choice: polarized_runtime::RouteMass) -> Self {
        use polarized_runtime::RouteMass as Runtime;
        match choice {
            Runtime::None => Self::None,
            Runtime::Reduced => Self::Reduced,
            Runtime::Critical => Self::Critical,
        }
    }
}

impl From<RouteMass> for polarized_runtime::RouteMass {
    fn from(choice: RouteMass) -> Self {
        match choice {
            RouteMass::None => Self::None,
            RouteMass::Reduced => Self::Reduced,
            RouteMass::Critical => Self::Critical,
        }
    }
}

/// The smallest hole routes may go through. A connection known to be smaller
/// is never used, and one of unknown size is doubtful.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum SmallestHole {
    /// Size plays no part, known or not.
    Any,
    M,
    L,
    #[serde(rename = "XL")]
    Xl,
}

impl From<polarized_runtime::SmallestHole> for SmallestHole {
    fn from(choice: polarized_runtime::SmallestHole) -> Self {
        use polarized_runtime::SmallestHole as Runtime;
        match choice {
            Runtime::Any => Self::Any,
            Runtime::M => Self::M,
            Runtime::L => Self::L,
            Runtime::Xl => Self::Xl,
        }
    }
}

impl From<SmallestHole> for polarized_runtime::SmallestHole {
    fn from(choice: SmallestHole) -> Self {
        match choice {
            SmallestHole::Any => Self::Any,
            SmallestHole::M => Self::M,
            SmallestHole::L => Self::L,
            SmallestHole::Xl => Self::Xl,
        }
    }
}

/// One line of the list, in the [`Destinations`] topic. A system that is a
/// destination for several reasons has one line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Destination {
    /// As in [`SystemCard::id`](super::SystemCard::id).
    pub system_id: u32,
    pub system_name: String,
    /// Its label on the map, if it is `showing`.
    pub label: Option<String>,
    /// Whether it is showing on the map's view, with a card of its own or
    /// folded into a group's.
    pub showing: bool,
    /// Whether it is one of the map's homes.
    pub home: bool,
    /// Whether it is on the map's own list, for every member.
    pub map_wide: bool,
    /// Whether it is on this installation's list, for every map.
    pub private: bool,
    /// Whether the routes start here.
    pub is_start: bool,
    /// The best route without a doubtful connection, or `null` if there is
    /// none.
    pub main: Option<RouteCounts>,
    /// The best route with doubtful connections, only if it is better than
    /// the main one or there is no main one.
    pub doubtful: Option<RouteCounts>,
}

/// How long a route is, and through which space it goes. The start isn't
/// counted, the destination is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Type)]
pub struct RouteCounts {
    pub jumps: u32,
    /// How many systems of each it enters: `jumps` in all.
    pub high_sec: u32,
    pub low_sec: u32,
    /// Without J-space.
    pub null_sec: u32,
    /// Thera included.
    pub j_space: u32,
}

/// The destination the member picked, in the [`Destinations`] topic. It stays
/// picked while the start moves, without a route too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PickedDestination {
    /// As in [`Destination::system_id`].
    pub system_id: u32,
    /// The route [`Destination::main`] counts.
    pub main: Option<FullRoute>,
    /// The route [`Destination::doubtful`] counts.
    pub doubtful: Option<FullRoute>,
}

/// A route, system by system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FullRoute {
    /// The start, then every system entered, the destination last. Only the
    /// start when that is the destination.
    pub systems: Vec<RouteSystem>,
    /// What to know before flying it.
    pub notes: Vec<RouteNote>,
}

/// Something to know before flying a [`FullRoute`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum RouteNote {
    /// It leaves Zarzakh by gate, and the pilot may be locked to the one
    /// they came in by.
    GateLock,
    /// It ends by entering this Pochven Home system by gate, which needs
    /// standing.
    Standing { system_name: String },
}

/// A system on a [`FullRoute`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RouteSystem {
    /// As in [`SystemCard::id`](super::SystemCard::id).
    pub system_id: u32,
    pub system_name: String,
    pub region: Option<String>,
    /// Its security status as EVE shows it, such as `0.9` or `-1.0`. `null`
    /// when static data doesn't know the system.
    pub security: Option<String>,
    /// As in [`SystemCard::class`](super::SystemCard::class).
    pub class: Option<String>,
    /// What it counts as in [`RouteCounts`], where the route enters it.
    pub space: RouteSpace,
    /// How the route enters it, or `null` for the start.
    pub entered: Option<RouteEntry>,
}

/// The kind of space a system on a route is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum RouteSpace {
    HighSec,
    LowSec,
    NullSec,
    /// Thera included.
    JSpace,
}

/// How a route enters a system from the one before it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum RouteEntry {
    Gate,
    Connection(RouteConnection),
}

/// A connection a route goes through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RouteConnection {
    /// As in [`ConnectionLine::id`](super::ConnectionLine::id).
    pub id: String,
    /// The signature to warp to, in the system before, if known.
    pub sig_id: Option<String>,
    /// As in [`ConnectionLine::size`](super::ConnectionLine::size).
    pub size: Option<Size>,
    /// The reported mass state.
    pub mass: Option<MassState>,
    /// Whether this member's settings would rather not count on it.
    pub doubtful: bool,
    /// As in [`ConnectionLine::estimate`](super::ConnectionLine::estimate).
    pub estimate: Option<EstimateTimes>,
}
