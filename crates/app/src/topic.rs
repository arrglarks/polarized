//! What the UI sees: state topics and notices (ADR 0008).
//!
//! Each **topic** is one type that is at once the payload of its typed event
//! and the return value of its `get_*` command, and it always carries the
//! topic's **whole** value. A push replaces the last one, so a missed or
//! reordered push does no harm. The UI starts listening, then calls `get_*`.
//!
//! # Adding a topic
//!
//! 1. Define its type here, or in a file of its own in `topic/`, with
//!    `#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]`. The event
//!    name is the type name in kebab case.
//! 2. Build its value in [`Shell`](crate::Shell) from the model there, add a
//!    `get_*` method, and push it from `shell/changes.rs` for each change
//!    that affects it, as its docs say.
//! 3. Add a `get_*` command in `commands.rs`, and register the command and the
//!    event in [`crate::specta_builder`].
//! 4. Regenerate `ui/src/lib/bindings.ts` (see the crate docs) and subscribe
//!    in the UI with `topic(events.x, commands.getX)` from `ui/src/lib/topic.ts`.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

mod destinations;

pub use destinations::{
    Destination, Destinations, FullRoute, PickedDestination, RouteConnection, RouteCounts,
    RouteEntry, RouteEol, RouteMass, RouteNote, RoutePreference, RouteSettings, RouteSpace,
    RouteStart, RouteSystem, SmallestHole,
};

/// A map ID as the UI sends and sees it: 32 lowercase hex digits, as text.
/// Whatever the UI sends is only checked when a command parses it into a
/// [`polarized_runtime::MapId`]. Named `MapId` in TypeScript.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(transparent, rename = "MapId")]
#[specta(transparent)]
pub struct UiMapId(String);

impl UiMapId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Any string, as the UI might send it. Whether it is a map ID is checked
/// when a command uses it.
impl From<String> for UiMapId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl From<polarized_runtime::MapId> for UiMapId {
    fn from(id: polarized_runtime::MapId) -> Self {
        Self(id.to_string())
    }
}

/// Topic `installation`: installation-wide state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct Installation {
    /// The map shown in the main view, or `null` when there are no maps.
    pub active_map: Option<UiMapId>,
    /// How far Tor has got. Maps work offline whatever it says; peers are
    /// only reached once it is `Ready`.
    pub tor: TorState,
    /// How fresh EVE-Scout's feed is on this installation, for the
    /// Network menu. Local: never stored in a map.
    pub eve_scout: EveScoutFeed,
    /// The check for new versions of Polarized (#474).
    pub updates: Updates,
    /// What this installation does with zKillboard's kills. The kills
    /// themselves are in the [`Kills`] topic.
    pub kills: KillSettings,
    /// The settings routes are chosen by. The routes themselves are in the
    /// [`Destinations`] topic.
    pub routes: RouteSettings,
    /// The setting that has jumps mapped from EVE's logs (#541).
    pub eve_logs: EveLogs,
}

/// The setting that has jumps mapped from EVE's logs, in the
/// [`Installation`] topic.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Type)]
pub struct EveLogs {
    /// Whether they are read, as chosen or by default. Never on a Mac while
    /// no folder is chosen.
    pub read: bool,
    /// What reading them has come to; `null` while they aren't read.
    pub status: Option<LogStatus>,
    /// Whether they could be read in the default folders again: the user has
    /// chosen a folder instead, and this system has some.
    pub can_use_defaults: bool,
    /// Whether this is a Mac, where the user can forbid Polarized to read a
    /// folder.
    pub on_a_mac: bool,
    /// What the user is to be told about them; `null` once dismissed or no
    /// longer true. State rather than a [`Notice`], so that it can't be missed
    /// before the window listens.
    pub notice: Option<LogNotice>,
}

/// A notice about EVE's logs, which offers to choose their folder (N4 of
/// #541), in [`EveLogs`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum LogNotice {
    /// The chosen folder `path` can't be read or is gone. Told once, until
    /// it has worked again.
    CantRead { path: String },
    /// Polarized could read the logs on this Mac, if the user chose their
    /// folder. Told until it is dismissed, once for good.
    MacHint,
}

/// What reading EVE's logs has come to, in [`EveLogs`]. A `path` is that of
/// EVE's `logs` folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum LogStatus {
    /// It isn't known yet whether there is a folder.
    Looking,
    /// None of the default folders is there.
    NotFound,
    /// The logs in `path` are read. Of several folders, it is the one with
    /// the newest Local chat log.
    Reading { path: String },
    /// The folder `path` can't be read, or is the chosen one and is gone.
    CantRead { path: String },
}

impl From<polarized_eve_logs::LogStatus> for LogStatus {
    fn from(status: polarized_eve_logs::LogStatus) -> Self {
        use polarized_eve_logs::LogStatus as Reader;
        let shown = |path: std::path::PathBuf| path.display().to_string();
        match status {
            Reader::Looking => Self::Looking,
            Reader::NotFound => Self::NotFound,
            Reader::Reading(path) => Self::Reading { path: shown(path) },
            Reader::CantRead(path) => Self::CantRead { path: shown(path) },
        }
    }
}

/// The settings for zKillboard's kills, in the [`Installation`] topic
/// (spec #382 §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Type)]
pub struct KillSettings {
    /// What the user chose, or the default until they do.
    pub choice: KillsChoice,
    /// The warning range: the most jumps away from a character a kill can
    /// be and still give a kill warning, from 0, its own system, to 10. As
    /// chosen, or the default, also while `choice` never warns.
    pub warning_range: u32,
    /// The widest warning range there can be.
    pub max_warning_range: u32,
    /// Whether a kill warning that alerts plays a sound, if `choice` warns
    /// at all.
    pub sound: bool,
    /// Whether one also sends a desktop notification while Polarized's
    /// window isn't focused.
    pub desktop_notification: bool,
}

/// What this installation does with zKillboard's kills.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum KillsChoice {
    /// It never contacts zKillboard and shows none. It still passes on what
    /// other members send.
    Off,
    /// It shows them on the map, and never warns.
    Show,
    /// It shows them, and warns of a kill near a character.
    ShowAndWarn,
}

/// What it is until the user chooses, which the settings decide.
impl Default for KillsChoice {
    fn default() -> Self {
        polarized_runtime::KillsChoice::default().into()
    }
}

impl From<polarized_runtime::KillsChoice> for KillsChoice {
    fn from(choice: polarized_runtime::KillsChoice) -> Self {
        use polarized_runtime::KillsChoice as Runtime;
        match choice {
            Runtime::Off => Self::Off,
            Runtime::Show => Self::Show,
            Runtime::ShowAndWarn => Self::ShowAndWarn,
        }
    }
}

impl From<KillsChoice> for polarized_runtime::KillsChoice {
    fn from(choice: KillsChoice) -> Self {
        match choice {
            KillsChoice::Off => Self::Off,
            KillsChoice::Show => Self::Show,
            KillsChoice::ShowAndWarn => Self::ShowAndWarn,
        }
    }
}

/// The check for new versions of Polarized, in the [`Installation`] topic.
/// State, not a [`Notice`], so that what a check finds before the UI
/// listens isn't lost.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Type)]
pub struct Updates {
    /// The setting: whether this installation asks GitHub at all.
    pub check: bool,
    /// The newer version to announce, or `null` when there is none, the
    /// user has dismissed it, or the check is off.
    pub new_version: Option<NewVersion>,
}

/// A published release newer than the version that runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct NewVersion {
    /// Such as `0.11.0`.
    pub version: String,
    /// The version that runs.
    pub running: String,
}

/// EVE-Scout's feed on this installation, in the [`Installation`] topic:
/// how fresh it is, and whether the Network menu shows that as a danger
/// (spec #131 §12.4). On a map with the import off the menu reads "off"
/// and is never a danger, whatever this says.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Type)]
pub struct EveScoutFeed {
    pub state: EveScoutState,
    /// The feed isn't reached: every fetch since launch failed, or the last
    /// good one is 2 or more missed polls ago.
    pub danger: bool,
}

impl From<polarized_eve_scout::Freshness> for EveScoutFeed {
    fn from(freshness: polarized_eve_scout::Freshness) -> Self {
        let state = EveScoutState::from(freshness);
        let danger = matches!(
            state,
            EveScoutState::NotReached { .. } | EveScoutState::Stale { .. }
        );
        Self { state, danger }
    }
}

/// How fresh EVE-Scout's feed is, in [`EveScoutFeed`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Type)]
#[serde(tag = "kind")]
pub enum EveScoutState {
    /// No fetch has finished since launch.
    #[default]
    Checking,
    /// The last good fetch was at `fetched_at`.
    Fresh { fetched_at: UtcMillis },
    /// Every fetch since launch failed; `failure` is the last one's.
    NotReached { failure: FeedFailure },
    /// The last good fetch, at `fetched_at`, is 2 or more missed polls ago.
    /// `failure` is the last one's. Other members may still be importing.
    Stale {
        fetched_at: UtcMillis,
        failure: FeedFailure,
    },
}

/// Why a request to EVE-Scout or zKillboard failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum FeedFailure {
    TimedOut,
    /// The connection failed.
    Unreachable,
    /// A non-2xx status.
    Status {
        code: u16,
    },
    /// Not the entry list.
    Junk,
    /// An empty list.
    Empty,
}

impl From<polarized_eve_scout::PollFailure> for FeedFailure {
    fn from(failure: polarized_eve_scout::PollFailure) -> Self {
        use polarized_eve_scout::PollFailure;
        match failure {
            PollFailure::TimedOut => Self::TimedOut,
            PollFailure::Unreachable => Self::Unreachable,
            PollFailure::Status(code) => Self::Status { code },
            PollFailure::Junk => Self::Junk,
            PollFailure::Empty => Self::Empty,
        }
    }
}

impl From<polarized_zkillboard::Failure> for FeedFailure {
    fn from(failure: polarized_zkillboard::Failure) -> Self {
        use polarized_zkillboard::Failure;
        match failure {
            Failure::TimedOut => Self::TimedOut,
            Failure::Unreachable => Self::Unreachable,
            Failure::Blocked(code) | Failure::Status(code) => Self::Status { code },
            Failure::Junk => Self::Junk,
        }
    }
}

impl From<polarized_eve_scout::Freshness> for EveScoutState {
    fn from(freshness: polarized_eve_scout::Freshness) -> Self {
        use polarized_eve_scout::Freshness;
        match freshness {
            Freshness::Checking => Self::Checking,
            Freshness::Fresh { fetched_at } => Self::Fresh {
                fetched_at: fetched_at.into(),
            },
            Freshness::NotReached { failure } => Self::NotReached {
                failure: failure.into(),
            },
            Freshness::Stale {
                fetched_at,
                failure,
            } => Self::Stale {
                fetched_at: fetched_at.into(),
                failure: failure.into(),
            },
        }
    }
}

/// Tor's progress, in the [`Installation`] topic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum TorState {
    /// Connecting to the Tor network; `percent` is an estimate.
    Bootstrapping { percent: u8 },
    /// Connected: maps' onion services are up and peers are dialed.
    Ready,
    /// The last attempt failed; the next one starts at `retrying_at`.
    Failed { retrying_at: UtcMillis },
}

/// Not started yet.
impl Default for TorState {
    fn default() -> Self {
        Self::Bootstrapping { percent: 0 }
    }
}

impl From<polarized_net_arti::TorStatus> for TorState {
    fn from(status: polarized_net_arti::TorStatus) -> Self {
        use polarized_net_arti::TorStatus;
        match status {
            TorStatus::Bootstrapping { percent } => Self::Bootstrapping { percent },
            TorStatus::Ready => Self::Ready,
            TorStatus::Failed { retrying_at } => Self::Failed {
                retrying_at: UtcMillis::from(retrying_at),
            },
        }
    }
}

/// Topic `maps`: every map this installation is in, ordered by name
/// (ignoring case), with how it stands with its peers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct Maps {
    pub maps: Vec<MapEntry>,
}

/// One map in the [`Maps`] topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct MapEntry {
    pub map_id: UiMapId,
    pub name: String,
    /// Whether this is the active map. Exactly one entry is active when there
    /// are any maps.
    pub active: bool,
    /// Whether the map's document is here. A joined map has none until its
    /// first sync with a peer; until then it can't be shown or edited, and
    /// `name` is the one from the invite.
    pub arrived: bool,
    /// Known peers that are online: those with a sync session running now,
    /// and while there are any, those they say are online.
    pub reachable_peers: u32,
    /// The known peers (see `GLOSSARY.md`), online or not.
    pub known_peers: u32,
    /// When this member last held the same map as some peer, since the app
    /// started.
    pub last_synced_at: Option<UtcMillis>,
    /// Why some peer won't sync with this member, such as being on another
    /// epoch of the map.
    pub refusal: Option<PeerRefusal>,
    /// Whether the map is gated (ADR 0014).
    pub gated: bool,
    /// Whether this member can rename the map. Any member can, except in a
    /// map with an owner key: there, only the owner and the managers (ADR
    /// 0018).
    pub may_rename: bool,
}

/// Topic `active_map_peers`: every peer of the active map, by address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct ActiveMapPeers {
    /// The active map, or `null` when there are no maps.
    pub map_id: Option<UiMapId>,
    pub peers: Vec<PeerEntry>,
    /// How the active map is gated, or `null` for an ungated map.
    pub gate: Option<PeersGate>,
    /// What this member can do about the active map's managers and
    /// ownership, or `null` for a map without an owner key (ungated, or
    /// gated from before ACLs).
    pub ownership: Option<OwnershipControls>,
}

/// The owner's controls for a gated map's managers and ownership, as the
/// Network menu shows them (ADR 0018). Everything here is decided in Rust:
/// the UI shows each part that is there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct OwnershipControls {
    /// Whether this member owns the map: it picks the managers, can hand
    /// ownership over, and is asked before leaving. Never while `frozen`.
    pub is_owner: bool,
    /// The ownership chain forked: owner actions are frozen until the
    /// group moves to a new map. The ACL stays editable.
    pub frozen: bool,
    /// For the owner, the current managers: each can be removed, or be
    /// handed ownership. Empty for anyone else.
    pub managers: Vec<RoleMember>,
    /// For the owner, the members it can make managers: every member with a
    /// signing key bound to its address, but itself and the managers.
    /// Empty for anyone else.
    pub candidates: Vec<RoleMember>,
    /// For a new owner, the member that handed ownership over to it, until
    /// the new owner signs a managers list of its own: making it a manager
    /// ([`add_manager`](crate::Shell::add_manager)) or not
    /// ([`decline_previous_owner`](crate::Shell::decline_previous_owner)).
    pub previous_owner: Option<RoleMember>,
}

/// A member of a gated map named by its signing key, as its characters on
/// the roster show it: the owner, a manager, or a member the owner can make
/// one. Roles belong to a member's signing key, which the member binds to
/// its address in the map (ADR 0018).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RoleMember {
    /// The member's public signing key, as 64 hex digits: what the
    /// ownership commands take.
    pub key: String,
    /// The names of its characters on the roster, ordered by name
    /// (ignoring case). Empty while this member knows none: it hasn't been
    /// heard from, or has no character on the roster yet.
    pub characters: Vec<String>,
    /// The start of its onion address, for showing when it has no
    /// characters on the roster; `null` if its address isn't known.
    pub short_address: Option<String>,
    /// Whether it is this member.
    pub you: bool,
}

/// What [`leave_map`](crate::Shell::leave_map) did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum LeaveOutcome {
    /// The map is left and deleted here.
    Left,
    /// Nothing changed: this member owns the gated map `map` (by name) and
    /// hasn't handed ownership over, so once it leaves nobody can change
    /// the managers. Ask, and on yes call `leave_map_anyway`.
    NeedsOwnerConfirmation { map: String },
}

/// How a gated map is gated, as its Network menu shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PeersGate {
    /// The access policy, corporations first.
    pub policy: Vec<PolicyName>,
    /// The names of this installation's characters switched on for the map:
    /// what every member is shown of this one. Empty while none is.
    pub shown_as: Vec<String>,
    /// The map's owner, managers and ACL (ADR 0018), or `null` for a map
    /// with no owner key, made before ACLs: it shows none of this.
    pub acl: Option<PeersAcl>,
}

/// A gated map's owner, managers and ACL, as the Network menu shows them
/// to every member (ADR 0018).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PeersAcl {
    /// `null` when two handovers from the same owner forked the ownership
    /// chain: nobody owns the map.
    pub owner: Option<RoleMember>,
    /// The managers, or `null` for the owner: its
    /// [`OwnershipControls::managers`] list them, with their controls, so
    /// it doesn't see them twice.
    pub managers: Option<Vec<RoleMember>>,
    /// Whether the ACL is on. While it is off, the map admits everyone in
    /// its access policy.
    pub on: bool,
    /// The characters on it, in character ID order, whether it is on or
    /// not.
    pub characters: Vec<AclCharacter>,
    /// The most characters it can hold.
    pub max: u32,
    /// Whether it holds `max` characters, so none can be added.
    pub full: bool,
    /// Whether this member is the owner or a manager, so it can edit the
    /// ACL with `edit_acl`.
    pub can_edit: bool,
}

/// A character on a gated map's ACL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct AclCharacter {
    pub character_id: CharacterId,
    /// `null` until it is known.
    pub name: Option<String>,
}

/// One change to a gated map's ACL, for `edit_acl`. Each is made on top of
/// the ACL in force.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "kind")]
pub enum UiAclEdit {
    /// Turns the ACL on or off.
    SetOn {
        on: bool,
    },
    /// Adds a character, looked up first with `resolve_acl_character`.
    Add {
        character_id: CharacterId,
    },
    Remove {
        character_id: CharacterId,
    },
}

/// What `edit_acl` did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum AclEditOutcome {
    /// A new ACL was signed and sent to every peer, or the edit changed
    /// nothing.
    Signed,
    /// Nothing changed, for `reason`, which can be shown as is: such as
    /// an ACL that would lock this member out, a full ACL, or a member
    /// that isn't the owner or a manager.
    Refused { reason: String },
}

/// One peer in the [`ActiveMapPeers`] topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PeerEntry {
    /// The peer's onion address in this map.
    pub address: String,
    /// The start of the address, for showing: `abcdefgh…onion`.
    pub short_address: String,
    pub state: PeerLine,
    /// When the two last held the same map, since the app started.
    pub synced_at: Option<UtcMillis>,
    /// In a gated map, the peer's gate characters, each with this member's
    /// last check of it, in character ID order. Empty for an ungated map,
    /// and until the peer has shown any.
    pub characters: Vec<GateCharacterLine>,
}

/// One of a peer's gate characters, named if ESI could say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct GateCharacterLine {
    pub character_id: CharacterId,
    pub name: Option<String>,
    /// `null` when it was never looked up.
    pub corporation: Option<EntityName>,
    pub alliance: Option<EntityName>,
    pub gate: GateStanding,
    /// It doesn't pass, so it is left out of the session (its presence
    /// isn't shown).
    pub left_out: bool,
}

/// Where a peer's gate character stands at the gate, as this member last
/// checked it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum GateStanding {
    /// It is in the access policy, as ESI said at `checked_at`.
    Passes { checked_at: UtcMillis },
    /// ESI can't be reached, so it passes on its check at `checked_at`
    /// until `until`, the end of the grace period.
    Grace {
        checked_at: UtcMillis,
        until: UtcMillis,
    },
    /// It isn't in the access policy: left out of the session.
    NotAllowed,
    /// It couldn't be checked: ESI can't be reached, and no recent check
    /// applies. Left out of the session.
    Unverifiable,
    /// The map's ACL is on and doesn't list it (ADR 0018): left out of the
    /// session.
    NotAdmitted,
}

impl GateStanding {
    /// Whether a character standing so is left out of the session.
    pub fn left_out(&self) -> bool {
        matches!(
            self,
            Self::NotAllowed | Self::Unverifiable | Self::NotAdmitted
        )
    }
}

/// How this member stands with one peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum PeerLine {
    /// Being dialed, or waiting to be (such as while Tor starts).
    Connecting,
    /// A sync session is running.
    Connected,
    /// Online, as other members say, but without a session of its own with
    /// this one: with many members online, not everyone connects to
    /// everyone (ADR 0022). Its changes come through the others.
    OnlineIndirect,
    /// Nobody says it is online, and this member has enough sessions without
    /// dialing it.
    NotOnline,
    /// Couldn't be reached, or the connection dropped, at `since`. It is
    /// dialed again, ever less often.
    Unreachable { since: UtcMillis },
    /// Reachable, but the two won't sync; `reason` says why.
    Refused { reason: PeerRefusal },
    /// In a gated map, none of the peer's gate characters is allowed, so
    /// this member dropped or refused it. It is tried again at `retry_at`,
    /// and forgotten after 7 days of this.
    Dropped { retry_at: UtcMillis },
}

/// Why a peer and this member won't sync. The UI words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum PeerRefusal {
    /// The peer couldn't prove it holds the map's secret: a wrong invite, or
    /// a relay in between.
    NotAMember,
    /// Neither side has the map yet (two members who joined and haven't met
    /// anyone with it).
    NoDocument,
    /// The peer is on a newer epoch of the map than this member.
    NewerEpoch,
    /// The two are on different epochs, and neither is newer.
    OtherEpoch,
    /// The peer speaks a protocol version this member doesn't.
    UnsupportedVersion { peer: PeerVersion },
    /// In a gated map, the peer refused every one of this member's gate
    /// characters (such as a joiner refused on the waiting screen).
    OurCharactersRefused { gate: GateRefusal },
    /// In a gated map, this member refused every one of the peer's gate
    /// characters.
    TheirCharactersRefused { gate: GateRefusal },
    /// In a gated map, none of this member's characters switched on for it
    /// could get a gate token (its login revoked, or EVE SSO out of
    /// reach), so it showed the peer none. Not the peer's doing.
    NoGateToken,
}

/// Why a gated map's member refused all of a peer's gate characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum GateRefusal {
    /// No character is in an allowed corporation or alliance.
    NotAllowed,
    /// No gate token verified.
    BadToken,
    /// The characters couldn't be checked: EVE's servers couldn't be
    /// reached, and no recent check applied.
    Unverifiable,
    /// No character is on the map's ACL (ADR 0018).
    NotAdmitted,
}

impl From<polarized_runtime::GateReason> for GateRefusal {
    fn from(reason: polarized_runtime::GateReason) -> Self {
        use polarized_runtime::GateReason;
        match reason {
            GateReason::NotAllowed => Self::NotAllowed,
            GateReason::BadToken => Self::BadToken,
            GateReason::Unverifiable => Self::Unverifiable,
            GateReason::NotAdmitted => Self::NotAdmitted,
        }
    }
}

/// How a refused peer's version compares with this app's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum PeerVersion {
    /// It runs an older app: it has to update.
    Older,
    /// It runs a newer app: this one has to update.
    Newer,
    /// It speaks another kind of map's version: no update helps.
    OtherKind,
}

impl From<polarized_runtime::RefusalReason> for PeerRefusal {
    fn from(reason: polarized_runtime::RefusalReason) -> Self {
        use polarized_runtime::RefusalReason;
        match reason {
            RefusalReason::NotAMember => Self::NotAMember,
            RefusalReason::NoDocument => Self::NoDocument,
            RefusalReason::EpochMismatch { .. } if reason.we_are_stale() => Self::NewerEpoch,
            RefusalReason::EpochMismatch { .. } => Self::OtherEpoch,
            RefusalReason::UnsupportedVersion(peer) => Self::UnsupportedVersion {
                peer: match peer {
                    polarized_runtime::PeerVersion::Older => PeerVersion::Older,
                    polarized_runtime::PeerVersion::Newer => PeerVersion::Newer,
                    polarized_runtime::PeerVersion::OtherKind => PeerVersion::OtherKind,
                },
            },
            RefusalReason::OurCharactersRefused(r) => Self::OurCharactersRefused { gate: r.into() },
            RefusalReason::TheirCharactersRefused(r) => {
                Self::TheirCharactersRefused { gate: r.into() }
            }
            RefusalReason::NoGateToken => Self::NoGateToken,
        }
    }
}

/// A one-off message for the user, not state: shown once and forgotten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
#[serde(tag = "kind")]
pub enum Notice {
    /// Something that wasn't the direct result of a command went wrong.
    BackgroundFailure { message: String },
    /// A scanner paste went into a system. Added and updated signatures are
    /// on the map already; `missing` are only offered for removal (see
    /// [`SystemCard::offered_for_removal`]).
    PasteAccepted {
        map_id: UiMapId,
        system_id: u32,
        /// Shown so a paste into the wrong system is obvious.
        system_name: String,
        added: u32,
        /// Known signatures whose group or name changed. A higher signal
        /// strength alone doesn't count: the UI doesn't show it.
        updated: u32,
        /// Known sig IDs that weren't in the scan.
        missing: Vec<String>,
    },
    /// A scanner paste waits: `character`'s jump to `system_name` is held,
    /// and that system isn't on the map. A
    /// [`PasteAccepted`](Self::PasteAccepted) or
    /// [`PasteIgnored`](Self::PasteIgnored) says what became of it.
    PasteWaiting {
        character: String,
        system_name: String,
    },
    /// Text that looked like a scanner paste couldn't be used. Nothing
    /// changed. Text that doesn't look like a scan is ignored without one.
    PasteIgnored { reason: String },
    /// This installation did an undoable action (ADR 0016 rules 12–14): the
    /// UI shows the undo toast, worded from `action`. Its Undo calls
    /// `undo(map_id, token)`, and closing it without Undo calls
    /// `forget_undo(map_id, token)`. The token stops working then, or after
    /// a newer undoable action, a switch of the active map, or a new epoch.
    Undoable {
        map_id: UiMapId,
        token: u32,
        action: UndoAction,
    },
    /// A gated map was created. No character is switched on for it, so it
    /// can't sync until the user switches one on in Characters.
    GatedMapCreated { map_id: UiMapId, name: String },
    /// A gated map was joined. It can't arrive until a character that passes
    /// its access policy is switched on for it.
    GatedMapJoined { map_id: UiMapId, name: String },
    /// In gated map `map`, a re-check found that none of a peer's
    /// characters pass any more, so it was dropped (#194).
    PeerDropped {
        map_id: UiMapId,
        map: String,
        /// The start of the peer's address.
        peer: String,
        gate: GateRefusal,
    },
    /// This installation's `character` has left gated map `map`'s allowed
    /// corporations and alliances, so it was switched off for it (#194).
    CharacterSwitchedOff {
        map_id: UiMapId,
        map: String,
        character: String,
    },
    /// As [`CharacterSwitchedOff`](Self::CharacterSwitchedOff), and it was
    /// the last character switched on for `map`: this installation is
    /// disconnected from it, and keeps its copy.
    LastCharacterGone {
        map_id: UiMapId,
        map: String,
        character: String,
    },
    /// EVE's servers couldn't be reached to re-check gated map `map`'s
    /// characters. Those checked in the last 24 h keep passing.
    EsiUnreachableInGrace { map_id: UiMapId, map: String },
    /// A new ACL for gated map `map` left out this installation's
    /// `character`, so it was switched off for it (ADR 0018): "Removed from
    /// this map's ACL". `last` if it was the last character switched on
    /// there: this installation is disconnected from it, and keeps its
    /// copy.
    RemovedFromAcl {
        map_id: UiMapId,
        map: String,
        character: String,
        last: bool,
    },
}

/// What an undoable action did, as its undo toast words it: past tense,
/// verb first (spec #316 §3.1). One variant per kind of toast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum UndoAction {
    /// A confirmed cascade removal marked these removed, the starting
    /// connection included: "Removed 4 systems".
    Removed { systems: u32, connections: u32 },
    /// A founding signature's "Leads to", confirmed: signature `sig_id` now
    /// leads to the system named `to`: "Pointed ABC-123 at J123456".
    Pointed { sig_id: String, to: String },
    /// A connection's founding signature switched from `from` to `to`
    /// (#397): "Switched ABC-123 to XYZ-987". Switching it to none reads as
    /// [`SetUnknown`](Self::SetUnknown).
    Switched { from: String, to: String },
    /// A founding signature's "Unknown", confirmed: "Set ABC-123 back to
    /// unknown".
    SetUnknown { sig_id: String },
    /// A conflict's Keep that un-claimed only plain claims (no founding
    /// one lost): signature `sig_id` is now the hole to the system named
    /// `to`: "Kept ABC-123 as the hole to J123456". Keeping none of them
    /// reads as [`SetUnknown`](Self::SetUnknown).
    Kept { sig_id: String, to: String },
    /// An Unpin took the system named `system` off the view: "Unpinned
    /// Jita".
    Unpinned { system: String },
    /// The system named `system`, which stood alone, was removed by itself
    /// (#582): "Removed Jita".
    RemovedSystem { system: String },
    /// Unclaimed signatures deleted at once, from a row or by a paste
    /// offer's Remove: "Deleted signature ABC-123", "Deleted 3 signatures".
    DeletedSignatures { sig_ids: Vec<String> },
    /// Mass reduced or Mass critical, seen in game (#336), `reported_on`
    /// a connection, by its ends' names ("Jita → J123456"), or on a
    /// signature's wormhole, by the signature's ID ("ABC-123"): "Reported
    /// Jita → J123456 mass critical".
    ReportedMass {
        reported_on: String,
        mass: MassState,
    },
    /// Collapsed, seen in game (#336), on `connection`, by its ends' names
    /// ("Jita → J123456"): "Marked Jita → J123456 collapsed".
    MarkedCollapsed { connection: String },
    /// The system named `system` was taken off this installation's own
    /// destinations, and its line went with it (#619): "Removed private
    /// destination Jita".
    RemovedPrivateDestination { system: String },
    /// The system named `system` was taken off the map-wide destinations,
    /// and its line went with it (#622): "Removed map-wide destination
    /// Jita".
    RemovedMapDestination { system: String },
    /// The web was tidied up, on this installation only (#688 D51): "Tidied
    /// up the map".
    TidiedUp,
}

/// The corporations and alliances of a gated map's access policy, as the UI
/// picks them for [`create_gated_map`](crate::Shell::create_gated_map). In
/// any order; Rust sorts them and checks that there are 1 to 16.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PolicyIds {
    pub corp_ids: Vec<u32>,
    pub alliance_ids: Vec<u32>,
}

/// Whether an access policy's entry is a corporation or an alliance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Type)]
pub enum PolicyKind {
    Corporation,
    Alliance,
}

impl PolicyKind {
    /// What an ESI entity of `kind` is in a policy; `None` for a character.
    pub fn of(kind: polarized_esi::EntityKind) -> Option<Self> {
        match kind {
            polarized_esi::EntityKind::Character => None,
            polarized_esi::EntityKind::Corporation => Some(Self::Corporation),
            polarized_esi::EntityKind::Alliance => Some(Self::Alliance),
        }
    }
}

/// A corporation or alliance with its name, as EVE reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PolicyEntity {
    pub id: u32,
    pub kind: PolicyKind,
    pub name: String,
}

/// What a pasted invite is for, shown in the join dialog before joining.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct InvitePreview {
    /// The map's name, as the invite has it.
    pub name: String,
    /// What a gated map allows, and how this installation's characters fare;
    /// `null` for an ungated map.
    pub gate: Option<GatePreview>,
}

/// A gated invite's access policy and this installation's characters,
/// each checked against it now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct GatePreview {
    /// Corporations first, then alliances.
    pub policy: Vec<PolicyName>,
    /// ESI couldn't be reached for the names, so some are missing.
    pub names_unreachable: bool,
    /// In the `characters` topic's order. Joining isn't blocked by any of
    /// these: they only say which character can be switched on afterwards.
    pub characters: Vec<CharacterCheck>,
}

/// An access policy's entry, named if ESI could say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PolicyName {
    pub id: u32,
    pub kind: PolicyKind,
    pub name: Option<String>,
}

/// A corporation or alliance, named if ESI could say.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct EntityName {
    pub id: u32,
    pub name: Option<String>,
}

/// One of this installation's characters checked against an access policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CharacterCheck {
    pub character_id: CharacterId,
    pub name: String,
    pub verdict: CheckVerdict,
    /// `null` when ESI couldn't say.
    pub corporation: Option<EntityName>,
    pub alliance: Option<EntityName>,
}

/// Whether a character passes an access policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum CheckVerdict {
    Passes,
    /// Neither its corporation nor its alliance is in the policy.
    NotAllowed,
    /// It couldn't be checked: ESI couldn't be reached, or left it out of
    /// its answer.
    Unverifiable,
}

impl From<polarized_runtime::Verdict> for CheckVerdict {
    fn from(verdict: polarized_runtime::Verdict) -> Self {
        match verdict {
            polarized_runtime::Verdict::Passes => Self::Passes,
            polarized_runtime::Verdict::NotAllowed => Self::NotAllowed,
            polarized_runtime::Verdict::Unverifiable => Self::Unverifiable,
            // Only the gate gives this, never a check against the policy,
            // which is all a `CheckVerdict` is about.
            polarized_runtime::Verdict::NotAdmitted => Self::NotAllowed,
        }
    }
}

impl PolicyEntity {
    /// ESI's entity `e` as a policy entry; `None` for a character.
    pub fn of(e: polarized_esi::Entity) -> Option<Self> {
        Some(Self {
            id: e.id,
            kind: PolicyKind::of(e.kind)?,
            name: e.name,
        })
    }
}

/// What [`set_character_switch`](crate::Shell::set_character_switch) did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum SwitchOutcome {
    /// The switch is set.
    Switched,
    /// Nothing changed: switching `character` on would make it a shared
    /// character, on in all of `maps` (by name), and the user hasn't
    /// confirmed that this is all right yet. Anyone in two of those maps
    /// could tell they are the same installation's (ADR 0003). Ask, and on
    /// yes call `confirm_shared_characters` and switch again.
    NeedsConfirmation {
        character: String,
        maps: Vec<String>,
    },
    /// Nothing changed: `character` isn't in a corporation or alliance the
    /// gated map `map` (by name) allows, so it can't be switched on.
    NotAllowed { character: String, map: String },
    /// Nothing changed: the gated map `map`'s ACL is on and doesn't list
    /// `character` (ADR 0018), so it can't be switched on. `reason` says so
    /// as a sentence to show as is.
    NotOnAcl {
        character: String,
        map: String,
        reason: String,
    },
    /// Nothing changed: `character` couldn't be checked against the gated
    /// map `map`'s policy, because ESI can't be reached or left it out of its
    /// answer, and no recent check applies. Trying again later may work.
    Unverifiable { character: String, map: String },
    /// Nothing changed: `character` passes the gated map `map`'s policy, but
    /// its EVE login can't prove it to the map's members: it was made before
    /// Polarized asked for `publicData`, or it has expired. Run
    /// `login_character`, then switch again.
    NeedsLogin { character: String, map: String },
    /// Nothing changed: `character` is the last one switched on for the
    /// gated map `map`, and switching it off disconnects this member from
    /// it (the local copy is kept). Ask, and on yes call
    /// `switch_off_last_character`.
    NeedsLastOffConfirmation { character: String, map: String },
}

/// An EVE character ID. A `number` in TypeScript: IDs are far below 2^53.
///
/// Specta exports 64-bit integers as `bigint` (which JSON can't carry) and
/// `f64` as `number | null`, so the TypeScript shape is borrowed from `u32`,
/// which is a plain `number`. The JSON is the full 64-bit value. `UtcMillis`
/// does the same; reuse the trick for other 64-bit numbers the UI sees.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type,
)]
#[serde(transparent)]
#[specta(transparent = false, type = u32)]
pub struct CharacterId(pub u64);

/// A moment as Unix milliseconds (UTC). A `number` in TypeScript.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type,
)]
#[serde(transparent)]
#[specta(transparent = false, type = u32)]
pub struct UtcMillis(pub i64);

impl From<polarized_runtime::Timestamp> for UtcMillis {
    fn from(t: polarized_runtime::Timestamp) -> Self {
        Self(t.unix_millis())
    }
}

impl From<std::time::SystemTime> for UtcMillis {
    fn from(t: std::time::SystemTime) -> Self {
        let millis = t
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        Self(i64::try_from(millis).unwrap_or(i64::MAX))
    }
}

/// A mass in kilograms. A `number` in TypeScript, like [`UtcMillis`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Type)]
#[serde(transparent)]
#[specta(transparent = false, type = u32)]
pub struct Kilograms(pub u64);

/// The game's ID for a kill. A `number` in TypeScript, like
/// [`CharacterId`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type,
)]
#[serde(transparent)]
#[specta(transparent = false, type = u32)]
pub struct KillmailId(pub u64);

/// A value in whole ISK. A `number` in TypeScript, like [`UtcMillis`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Type)]
#[serde(transparent)]
#[specta(transparent = false, type = u32)]
pub struct Isk(pub u64);

/// Topic `characters`: every character logged in on this installation,
/// ordered by name (ignoring case), with its switch for each map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct Characters {
    pub characters: Vec<CharacterEntry>,
    /// How far the login in progress has got, or `null` when none is
    /// running.
    pub login: Option<LoginPhase>,
    /// Gated maps with no character switched on, in the `maps` topic's
    /// order: they can't sync until one is.
    pub gated_maps_without_character: Vec<UiMapId>,
}

/// How far a character's login has got, in the [`Characters`] topic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum LoginPhase {
    /// EVE SSO is open in the browser, and it hasn't come back yet.
    WaitingForBrowser,
    /// The browser is done, and the login is being saved to the OS
    /// keychain, which may be showing an unlock or allow-access prompt.
    SavingToKeychain,
}

impl From<polarized_esi::LoginPhase> for LoginPhase {
    fn from(phase: polarized_esi::LoginPhase) -> Self {
        match phase {
            polarized_esi::LoginPhase::WaitingForBrowser => Self::WaitingForBrowser,
            polarized_esi::LoginPhase::SavingToKeychain => Self::SavingToKeychain,
        }
    }
}

/// One character in the [`Characters`] topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct CharacterEntry {
    pub character_id: CharacterId,
    pub name: String,
    pub status: CharacterStatus,
    /// One per map, in the `maps` topic's order. While a switch is on, the
    /// character's jumps are auto-mapped into that map.
    pub switches: Vec<MapSwitch>,
    /// Whether the character is switched on for a gated map, but its EVE
    /// login can't prove it to the map's members, though it is tracked as
    /// usual (ADR 0014). Logging it in again helps. `false` while its status
    /// is `TokenExpired`, which asks for the same.
    pub needs_login_for_gating: bool,
    /// What its jumps are taken from, as far as there is something to say:
    /// `null` unless it is known to be online, EVE's logs are read and a
    /// folder with them was found or chosen (N2 of #541).
    pub jump_source: Option<JumpSource>,
}

/// What a character's jumps are taken from, in [`CharacterEntry`]. The logs
/// count only once this character's has shown that it is current (N3 of
/// #541).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum JumpSource {
    /// Its Local chat log.
    Log,
    Esi {
        reason: EsiReason,
    },
}

/// Why a character's jumps aren't taken from its Local chat log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum EsiReason {
    /// It has no current one on this computer.
    NoLog,
    /// The log missed a jump that ESI saw.
    MissedJump,
    /// The log flapped between systems, or ESI contradicted it.
    Mismatch,
    /// The log can't be read.
    Unreadable,
    /// The log doesn't name systems in a way that is understood.
    NotUnderstood,
}

impl From<polarized_eve_logs::Source> for JumpSource {
    fn from(source: polarized_eve_logs::Source) -> Self {
        use polarized_eve_logs::{EsiReason as Reason, Source};
        let reason = match source {
            Source::Log => return Self::Log,
            Source::Esi(Reason::NoLog) => EsiReason::NoLog,
            Source::Esi(Reason::MissedJump) => EsiReason::MissedJump,
            Source::Esi(Reason::Mismatch) => EsiReason::Mismatch,
            Source::Esi(Reason::Unreadable) => EsiReason::Unreadable,
            Source::Esi(Reason::NotUnderstood) => EsiReason::NotUnderstood,
        };
        Self::Esi { reason }
    }
}

/// A character's switch for one map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct MapSwitch {
    pub map_id: UiMapId,
    pub on: bool,
    /// What the map's other members see of the character while it is on.
    /// Kept while it is off, for when it is switched on again.
    pub presence_shown: PresenceShown,
    /// Whether the map is gated: the character is checked against its
    /// access policy before it can be switched on.
    pub gated: bool,
    /// For a gated map, the character's last check against its policy, from
    /// the map's affiliation cache; `null` until it has been checked, and
    /// for an ungated map.
    pub check: Option<CheckVerdict>,
}

/// Which parts of a character's presence the other members of a map see
/// (#401): a setting of this installation, per character per map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PresenceShown {
    /// The system it is in.
    pub location: bool,
    pub ship: ShipShown,
}

/// How much of a character's ship the other members of a map see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum ShipShown {
    WithName,
    WithoutName,
    Hidden,
}

impl From<polarized_runtime::PresenceShown> for PresenceShown {
    fn from(shown: polarized_runtime::PresenceShown) -> Self {
        use polarized_runtime::ShipShown as Runtime;
        Self {
            location: shown.location,
            ship: match shown.ship {
                Runtime::WithName => ShipShown::WithName,
                Runtime::WithoutName => ShipShown::WithoutName,
                Runtime::Hidden => ShipShown::Hidden,
            },
        }
    }
}

impl From<PresenceShown> for polarized_runtime::PresenceShown {
    fn from(shown: PresenceShown) -> Self {
        use polarized_runtime::ShipShown as Runtime;
        Self {
            location: shown.location,
            ship: match shown.ship {
                ShipShown::WithName => Runtime::WithName,
                ShipShown::WithoutName => Runtime::WithoutName,
                ShipShown::Hidden => Runtime::Hidden,
            },
        }
    }
}

/// How a character is doing. Trouble is state, not a notice, so it stays
/// visible until it's fixed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum CharacterStatus {
    Ok,
    /// The login has expired or was revoked: log in again.
    TokenExpired,
    /// ESI or EVE SSO failed; it is tried again at `retry_at`.
    EsiError {
        retry_at: UtcMillis,
    },
    /// The character isn't logged in to the game.
    Offline,
}

impl From<polarized_esi::CharacterStatus> for CharacterStatus {
    fn from(status: polarized_esi::CharacterStatus) -> Self {
        use polarized_esi::CharacterStatus as Esi;
        match status {
            Esi::Ok => Self::Ok,
            Esi::TokenExpired => Self::TokenExpired,
            Esi::EsiError { retry_at } => Self::EsiError {
                retry_at: UtcMillis(retry_at),
            },
            Esi::Offline => Self::Offline,
        }
    }
}

/// Topic `presence`: who is where in the active map. Our own characters
/// switched on for it, from ESI polling, and the characters its peers share
/// with us, from the member's presence stream; and everyone on the map's
/// roster (ADR 0017) who isn't online. Pushed only when it changes, at most
/// once a second. Where characters are is never written to the map.
///
/// The UI never works out staleness itself: each entry's `stale` says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct Presence {
    /// The map this is for (the active map), or `null` when there is none.
    pub map_id: Option<UiMapId>,
    /// Ordered by name, ignoring case.
    pub characters: Vec<PresenceEntry>,
    /// Who isn't online in `characters`: the rest of the map's roster, and
    /// the offline ones in `characters`, which may not be on it (such as a
    /// peer's that runs an older version). Each once, ordered by name,
    /// ignoring case.
    pub offline: Vec<OfflineCharacter>,
}

/// Topic `kills`: zKillboard's recent kills on the active map (ADR 0019).
/// Apart from [`ActiveMapView`], so that a kill never lays the map out
/// again. It gives when kills happened, never how old they are: the UI works
/// that out against its own clock. A kill leaves the topic once it isn't
/// recent any more. Changes are combined as for [`ActiveMapView`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type, Event)]
pub struct Kills {
    /// The map this is for (the active map), or `null` when there is none.
    pub map_id: Option<UiMapId>,
    /// Where the map's kills come from, for the Network menu.
    pub feed: KillFeed,
    /// The systems the map view draws that had recent kills, ordered by ID.
    /// Those folded into a group are here too, each by itself.
    pub systems: Vec<SystemKills>,
    /// The kill warnings whose notices show now, the nearest first: at most
    /// one per system. State rather than a [`Notice`], as it changes while
    /// characters move and kills come in.
    pub warnings: Vec<KillWarning>,
}

/// One system's kill warning, in the [`Kills`] topic: kills near an online
/// character of this installation, at most 15 minutes old and not only by
/// NPCs (spec #382 §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct KillWarning {
    /// As in [`SystemCard::id`].
    pub system_id: u32,
    pub system_name: String,
    /// As in [`SystemCard::class`].
    pub class: Option<String>,
    /// How far the nearest character is: 0 in the system itself.
    pub jumps: u32,
    /// The nearest character's name.
    pub character: String,
    /// How many kills warn: at least 1.
    pub count: u32,
    /// The latest of them.
    pub latest: KillLine,
}

/// How the active map gets its kills from zKillboard's feed, in the
/// [`Kills`] topic, and whether the Network menu shows that as a danger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct KillFeed {
    pub state: KillFeedState,
    /// No kills are coming in, and it takes more than waiting a moment.
    pub danger: bool,
}

/// To add a state: say here whether it is a danger, and give it its words in
/// `ui/src/lib/zkillboard.ts`.
impl From<KillFeedState> for KillFeed {
    fn from(state: KillFeedState) -> Self {
        use KillFeedState::*;
        let danger = match state {
            NoMap
            | Paused
            | FromAnotherMember { .. }
            | NoNews { .. }
            | CatchingUp { .. }
            | Reading { .. }
            | Off => false,
            NotReached { .. } | Blocked { .. } => true,
        };
        Self { state, danger }
    }
}

/// The state in [`KillFeed`]. `latest_at` is when the latest recent kill the
/// map holds happened, on the map or not, or `null` if it holds none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum KillFeedState {
    /// There is no map, so nothing is read.
    NoMap,
    /// The map is gated and no character is switched on for it, so it gets
    /// no kills.
    Paused,
    /// Another member of the map reads the feed and sends the kills.
    FromAnotherMember { latest_at: Option<UtcMillis> },
    /// No other member sends any, and this installation waits a little
    /// before it reads the feed itself.
    NoNews {
        /// When another member last sent some, or `null` if none has since
        /// this installation started, or since a character was switched on in
        /// a gated map that had none.
        since: Option<UtcMillis>,
        /// When this installation starts reading, if nobody else does.
        reads_at: UtcMillis,
    },
    /// This installation reads files from a while ago. The latest kill isn't
    /// given: with every file read there is a later one.
    CatchingUp {
        /// How far behind it is, in minutes, or `null` while it doesn't know
        /// yet.
        minutes_to_go: Option<u32>,
    },
    /// This installation reads the feed as kills come in.
    Reading { latest_at: Option<UtcMillis> },
    /// This installation's last request failed, and no other member sends
    /// kills.
    NotReached {
        latest_at: Option<UtcMillis>,
        failure: FeedFailure,
        retry_at: UtcMillis,
    },
    /// zKillboard refuses this installation's requests: it makes none before
    /// `until`. No other member sends kills either.
    Blocked {
        latest_at: Option<UtcMillis>,
        until: UtcMillis,
        /// Whether zKillboard asked for this wait. If not, it is Polarized's
        /// own choice.
        asked: bool,
    },
    /// Kills are switched off on this installation
    /// ([`KillsChoice::Off`]).
    Off,
}

/// One system's recent kills, in the [`Kills`] topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SystemKills {
    /// As in [`SystemCard::id`].
    pub system_id: u32,
    /// How many: at least 1.
    pub count: u32,
    /// When the latest one happened.
    pub latest_at: UtcMillis,
    /// The newest ones, at most 10, the latest first.
    pub newest: Vec<KillLine>,
}

/// One kill in a system's list, in the [`Kills`] topic. It names no pilot,
/// corporation or alliance (ADR 0019).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct KillLine {
    pub killmail_id: KillmailId,
    /// What was destroyed, such as `Rifter` or `Astrahus`, `null` if static
    /// data doesn't know the type.
    pub type_name: Option<String>,
    /// Whether only NPCs did it.
    pub npc_only: bool,
    /// zKillboard's value of it, `null` if it gave none.
    pub isk: Option<Isk>,
    /// When it happened, which can be long before it arrived.
    pub killed_at: UtcMillis,
}

/// A character of the active map that isn't online.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct OfflineCharacter {
    pub character_id: CharacterId,
    pub name: String,
    /// When it was first switched on in the map, `null` if it isn't on the
    /// roster.
    pub joined_at: Option<UtcMillis>,
    /// When this machine last saw it online in the map, `null` if it hasn't
    /// since the app started. Kept in memory only.
    pub last_seen_at: Option<UtcMillis>,
}

/// One character in the [`Presence`] topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PresenceEntry {
    pub character_id: CharacterId,
    pub name: String,
    /// One of ours (logged in here) rather than a peer's.
    pub ours: bool,
    /// Logged in to the game.
    pub online: bool,
    /// The system it was last seen in, `null` if not known yet or hidden.
    /// While one of ours has a held jump to a system that isn't on the map,
    /// the system it jumped from.
    pub system_id: Option<u32>,
    /// The system's name, for a character listed off the map.
    pub system_name: Option<String>,
    /// Such as `Heron`, `null` if not known yet or hidden.
    pub ship_type_name: Option<String>,
    /// `null` if it has none, isn't known yet, or is hidden.
    pub ship_name: Option<String>,
    /// A peer's character whose member doesn't show its system in this
    /// map (#401): `system_id` is `null`, and it is on no system's card.
    pub location_hidden: bool,
    /// A peer's character whose member doesn't show its ship in this map.
    pub ship_hidden: bool,
    /// For our own characters, when this entry last changed. Rust pushes
    /// presence only when it changes (ADR 0008), so this is not a sign of
    /// life: a character sitting still keeps its old time. For a peer's
    /// character, when its member made its last report (one at least every
    /// minute), whoever passed that on; the UI shows a stale one's age from it.
    pub last_heard_at: UtcMillis,
    /// The entry may be out of date. Ours: polling this character isn't
    /// working (its status is `TokenExpired`, `EsiError` or `Offline`). A
    /// peer's: its last report is 150 s old, or its connection to this
    /// member dropped. A peer's characters are removed 10 min after its last
    /// report.
    pub stale: bool,
}

/// Topic `active_map_view`: the active map's whole view model, rebuilt from
/// the map, and from who is where, on every change. Everything shown is already resolved through
/// static data, so the UI holds none. Changes are combined: the first in a
/// burst is pushed at once and the rest within 100 ms go out as one push.
#[derive(Debug, Clone, PartialEq, Serialize, Type, Event)]
pub struct ActiveMapView {
    /// `null` when there is no active map.
    pub map: Option<MapView>,
}

/// One map as the map view draws it.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
pub struct MapView {
    pub map_id: UiMapId,
    pub name: String,
    /// Home system IDs in the map's home-list order: chains are stacked in
    /// this order.
    pub homes: Vec<u32>,
    /// Whether this member can add and remove homes. Any member can, except
    /// in a map with an owner key: there, only the owner and the managers
    /// (ADR 0018).
    pub may_edit_homes: bool,
    /// The systems showing, ordered by ID: those of every chain that a home,
    /// a pinned system or an online character anchors (#745) or that is one of
    /// [`MapView::kept_chains`], and every J-space system with an online
    /// character in it, whether or not the map has it (#607). Any other chain
    /// is hidden: it stays on the map.
    pub systems: Vec<SystemCard>,
    /// Every connection between them, ordered by ID, collapsed ones included.
    pub connections: Vec<ConnectionLine>,
    /// The unknown systems showing, ordered by system then sig ID: one per
    /// Wormhole-group signature of a system showing that no connection has
    /// claimed (ADR 0009). Worked out here, never stored.
    pub unknowns: Vec<UnknownSystem>,
    /// The selected system: where a scanner paste goes. Only ever one of
    /// [`MapView::systems`], or `null`.
    pub selected: Option<u32>,
    /// How many selections made by hand this view includes, over all maps.
    /// `select_system` returns the count its selection brings it to, so the
    /// UI can tell that a view with fewer is older than the selection.
    pub picks: u32,
    /// The followed character: of our online characters switched on for
    /// the map, the one that jumped most recently, which the selected
    /// system follows. One that has just jumped counts as online even if
    /// `presence` doesn't say so yet. Given whether or not a system has been picked by
    /// hand. `null` when no character is followed or its system isn't one
    /// of [`MapView::systems`].
    pub followed: Option<FollowedCharacter>,
    /// The cascade removal waiting for the user to confirm it, as the map
    /// previews it (#84 §6). `null` when none is. Nothing is written until
    /// the user confirms.
    pub removal: Option<RemovalPreview>,
    /// The signature prompts this installation shows, oldest first (spec
    /// #100 §4.3, §6.5). They are this installation's own, never part of
    /// the map, and none of them blocks anything.
    pub prompts: Vec<SignaturePrompt>,
    /// The classes a member can set by hand on an unknown system (#171),
    /// in the order offered, as in [`SystemCard::class`]: `HS`, `LS`, `NS`,
    /// `Pochven`, `Thera`, then `C1` to `C6` and `C13` to `C18`.
    pub classes: Vec<String>,
    /// The sizes a member can set by hand on an unknown system or a
    /// connection (#256), smallest first: `S`, `M`, `L`, `XL`.
    pub sizes: Vec<Size>,
    /// Each EVE-Scout hub's dead ends, ordered by hub (spec #131 §12.3).
    /// Folded into one group card per hub is the shared default, the same
    /// for every member; a viewer may unfold one on their own screen only,
    /// like pan and zoom, which changes nothing in the map.
    pub dead_ends: Vec<DeadEnds>,
    /// The chains showing that nothing anchors, ordered by lowest system ID.
    /// This installation alone keeps them, for a while.
    pub kept_chains: Vec<KeptChain>,
    /// The map's EVE-Scout import switch (spec #131 §9, §12.6): the Map
    /// menu's checkbox, and the Network menu reads "off" while it is off.
    pub eve_scout_import: EveScoutImport,
}

/// The followed character on the map view (see [`MapView::followed`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FollowedCharacter {
    /// Its system, as in [`SystemCard::id`].
    pub system: u32,
    pub name: String,
}

/// A chain that nothing anchors but that this installation keeps on its own
/// view (D7 to D11 of #745).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct KeptChain {
    /// Its systems, as in [`SystemCard::id`], ordered by ID.
    pub systems: Vec<u32>,
    pub by: KeptBy,
}

/// What keeps a [`KeptChain`]. If several things do, the one to name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum KeptBy {
    /// Its last online character left less than five minutes ago. Rust pushes
    /// a view without it at `hides_at`.
    Wait { hides_at: UtcMillis },
}

/// One hub's dead ends: the import-only systems (see
/// [`SystemCard::import_only`]) whose one connection on the view goes to
/// that hub, but for those with an online character in them, which show
/// as cards of their own (#400). A hub with none has no group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct DeadEnds {
    /// The hub, as in [`SystemCard::id`].
    pub hub: u32,
    /// The dead ends, ordered by ID. Never empty.
    pub systems: Vec<u32>,
    /// How many of them are high-sec, low-sec, null-sec (Pochven counts
    /// as null-sec) and wormhole space (any other class): together, all
    /// of them.
    pub hs: u32,
    pub ls: u32,
    pub ns: u32,
    pub wh: u32,
}

/// Whether the map imports EVE-Scout's feed, shared by every member.
/// `set_eve_scout_import(map_id, on)` flips it for everyone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub struct EveScoutImport {
    pub on: bool,
    /// When a member last flipped it ("Turned off 2 h ago"); `null` if
    /// nobody ever has (it is on).
    pub changed_at: Option<UtcMillis>,
}

/// A non-blocking question about which signature is the hole of a
/// connection's end with no sig claimed. Choosing a candidate calls
/// `claim_signature(map_id, connection, system_id, sig)`; dismissing calls
/// `dismiss_signature_prompt(map_id, connection, system_id)` and claims
/// nothing. It goes by itself once the end has a sig claimed, its
/// connection isn't on the map, or none of its candidates is left unclaimed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SignaturePrompt {
    pub question: PromptQuestion,
    /// The connection, as in [`ConnectionLine::id`].
    pub connection: String,
    /// The end the question is about: the system the candidates are in.
    pub system_id: u32,
    /// The connection's other end.
    pub far_system_id: u32,
    pub far_system_name: String,
    /// The sig IDs to choose from, ordered: unclaimed, not expired
    /// Wormhole-group signatures in `system_id` whose hole type leads to the
    /// far system's class, is a K162, or is unknown. Never empty; it may
    /// hold only one.
    pub candidates: Vec<String>,
}

/// What a [`SignaturePrompt`] asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub enum PromptQuestion {
    /// "Which signature did you jump through?": a jump just mapped the
    /// connection and had several candidates.
    JumpedThrough,
    /// "Which signature is the hole to ‹far system›?": after a paste into
    /// the system, or a jump between systems already connected.
    HoleTo,
}

/// What a cascade removal would take, worked out from the map as it is now.
/// It is re-worked on every push, so it stays true to the map until the
/// user confirms or cancels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RemovalPreview {
    /// The starting connection, as in [`ConnectionLine::id`].
    pub connection: String,
    /// The end of the connection that stays: the one the removal is read
    /// from ("Removing ABC-123 (to `to`)"). In a loop, where both ends
    /// stay, the connection's first end.
    pub from: u32,
    /// The other end.
    pub to: u32,
    /// The sig ID of the connection's wormhole in `from`, if known.
    pub sig_id: Option<String>,
    /// The systems taken, ordered by ID. Empty when only the connection
    /// goes.
    pub systems: Vec<u32>,
    /// The connections taken, ordered by ID: the starting one and every
    /// connection with an end among `systems`.
    pub connections: Vec<String>,
    /// Pinned systems the removal leaves with no connection, ordered by ID.
    pub lone_pins: Vec<u32>,
    /// Set when neither end reaches a home: the user keeps one of `ends`
    /// (Keep ‹A› / Keep ‹B› in place of Remove).
    pub keep: Option<KeepChoice>,
    /// Set when the removal is a paste's offer to remove missing signatures:
    /// the starting connections are those claiming them, `connection` is the
    /// first, and `sig_id` is set only when one signature goes.
    pub paste: Option<PastePreview>,
    /// Set when the removal corrects founding signature `sig_id` in `from`
    /// (spec #100 §8): the signature is kept, and Remove points it at the
    /// new system.
    pub repoint: Option<RepointPreview>,
    /// The control that started it, where the UI asks the question (spec
    /// #316 §13). The chips' previews keep it.
    pub trigger: RemovalTrigger,
}

/// The control that started a cascade removal: its question is attached
/// there, replacing it (spec #316 §13.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum RemovalTrigger {
    /// Remove… in the Connection panel of `connection` (as in
    /// [`ConnectionLine::id`]).
    Connection { connection: String },
    /// Remove in claimed signature `sig_id`'s row in `system`.
    Signature { system: u32, sig_id: String },
    /// Remove in the paste offer of `system`.
    Paste { system: u32 },
    /// "Leads to" on founding signature `sig_id`'s row in `system`: another
    /// system, or Unknown.
    LeadsTo { system: u32, sig_id: String },
    /// Keep on conflicted signature `sig_id`'s row in `system`.
    Conflict { system: u32, sig_id: String },
}

/// Where a founding signature leads once its removal is confirmed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RepointPreview {
    /// The system it will lead to, or `null` for "Unknown": its unknown
    /// system comes back.
    pub to: Option<u32>,
    /// `to`'s name: it may not be on the map yet, so the UI can't look it
    /// up there.
    pub to_name: Option<String>,
}

/// The missing signatures a paste's Remove removes (#84 §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PastePreview {
    /// The missing signatures given to Remove that the system still has,
    /// ordered.
    pub missing: Vec<String>,
    /// When some of `missing` take no systems and others do: the ones that
    /// take none, ordered, for a second button removing only those.
    /// Otherwise `null`.
    pub sparing: Option<Vec<String>>,
    /// The missing signatures the preview removes, ordered: all of
    /// `missing`, or only those that take no systems.
    pub going: Vec<String>,
    /// Which of `missing` the preview removes.
    pub scope: PasteScope,
}

/// Which of a paste's missing signatures its Remove takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum PasteScope {
    /// Every one of them (Remove).
    All,
    /// Only those that take no systems (the second button).
    OnlySparing,
}

impl From<polarized_runtime::PasteScope> for PasteScope {
    fn from(s: polarized_runtime::PasteScope) -> Self {
        match s {
            polarized_runtime::PasteScope::All => Self::All,
            polarized_runtime::PasteScope::OnlySparing => Self::OnlySparing,
        }
    }
}

impl From<PasteScope> for polarized_runtime::PasteScope {
    fn from(s: PasteScope) -> Self {
        match s {
            PasteScope::All => Self::All,
            PasteScope::OnlySparing => Self::OnlySparing,
        }
    }
}

/// The ends to choose from when neither end of the connection reaches a
/// home.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct KeepChoice {
    /// The connection's two ends.
    pub ends: [u32; 2],
    /// The end being previewed, or `null` before one is chosen. Until then
    /// the preview takes nothing.
    pub kept: Option<u32>,
}

/// The alternative a confirmed cascade removal takes (spec #316 §3.5): what
/// the question's chosen chip names. Rust confirms exactly this one, and
/// refuses it, writing nothing, if the map no longer offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Type)]
pub enum RemovalChoice {
    /// The removal as previewed when there is nothing to choose. On a
    /// paste's offer, the same as `Paste("All")`.
    Remove,
    /// "Keep ‹A›": neither end reaches a home, and this end stays.
    Keep(u32),
    /// A paste's offer: "All missing" or "Only the N taking no systems".
    Paste(PasteScope),
}

/// What a system's card shows.
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
pub struct SystemCard {
    /// The EVE solar system ID.
    pub id: u32,
    /// The system's name, or its ID when static data doesn't know it.
    pub name: String,
    /// Short class: `C1` to `C6`, `C13`, `C14` to `C18`, `HS`, `LS`, `NS`,
    /// `Pochven` or `Thera`.
    pub class: Option<String>,
    pub region: Option<String>,
    pub statics: Vec<Static>,
    /// The system effect, such as `Pulsar`.
    pub effect: Option<String>,
    pub label: Option<String>,
    pub notes: Option<String>,
    pub home: bool,
    pub pinned: bool,
    /// Whether an imported connection on the view is founded on one of its
    /// signatures: an EVE-Scout hub, such as Thera or Turnur, or any hub
    /// the feed adds (spec #131 §12.1). Never dimmed, and badged.
    pub hub: bool,
    /// Whether it is on the map only through imports: every connection
    /// on the map at it is imported, and it isn't a home, a pin or a hub.
    /// Dimmed with the imports (spec #131 §12.2).
    pub import_only: bool,
    /// Whether `remove_system` can remove it: it is on the map, isn't a home
    /// or pinned, and has no connection on the map (#582). An online
    /// character in it keeps its card even then (#607).
    pub can_remove: bool,
    /// The system's signatures, ordered by sig ID.
    pub signatures: Vec<SignatureLine>,
    /// The signatures the last scan pasted here didn't contain, offered for
    /// removal until the user removes them, the offer is dismissed or times
    /// out (`dismiss_removal_offer(map_id, system_id, offer)`), or the
    /// system's signatures next change. `null` when there is no offer.
    pub offered_for_removal: Option<RemovalOffer>,
}

/// An offer to remove the signatures a scan of a system didn't contain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RemovalOffer {
    /// Tells it from the system's earlier offers: each scan that misses
    /// signatures makes a new one, even if it misses the same.
    pub id: u32,
    /// Never empty.
    pub sig_ids: Vec<String>,
}

/// A signature in a system.
///
/// A wormhole's row in the System panel takes what is known of the wormhole
/// from its [`ConnectionLine`] or [`UnknownSystem`] (spec #585), not from
/// the copies of it here and in [`FarEnd`].
#[derive(Debug, Clone, PartialEq, Serialize, Type)]
pub struct SignatureLine {
    /// `ABC-123`.
    pub sig_id: String,
    pub scan_group: ScanGroup,
    pub group: SignatureGroup,
    pub name: Option<String>,
    /// Where the wormhole leads, for a claimed signature: one a connection's
    /// wormhole in this system has been matched to. `null` for an unclaimed
    /// signature.
    pub far_end: Option<FarEnd>,
    /// Whether this is an unclaimed Wormhole-group signature, which stands
    /// for an unknown system (ADR 0009): its row offers "Leads to", expired
    /// or not.
    pub unknown: bool,
    /// Whether the row offers "Leads to": an unclaimed Wormhole-group
    /// signature (naming it), or one claimed by a connection on the map
    /// (re-pointing it, spec #100 §6.4, §8). Never on a conflicting claim,
    /// which only its fix settles (§9.5).
    pub can_lead_to: bool,
    /// For an unclaimed Wormhole-group signature, when it expires: from
    /// then on its row is dimmed and marked "expired" and its unknown system
    /// is hidden (spec #100 §2). Like [`EstimateTimes`], the UI compares it
    /// with its clock. `null` for any other signature.
    pub expires_at: Option<UtcMillis>,
    /// For an unclaimed Wormhole-group signature, its EOL report, as
    /// [`UnknownSystem::reported`] has it. `null` otherwise.
    pub eol_reported: Option<EolReport>,
    /// For an unclaimed Wormhole-group signature, its hole type, entered or
    /// else inferred (#260), with nothing to tell which, even once expired.
    /// `null` for any other signature, or when neither is known; a claimed
    /// one has its hole type in [`FarEnd::hole_type`].
    pub hole_type: Option<String>,
    /// For an unclaimed Wormhole-group signature, the short class it leads
    /// into, as [`UnknownSystem::class`]. `null` for any other signature.
    pub class: Option<String>,
    /// For an unclaimed Wormhole-group signature, the biggest ships it lets
    /// through, as [`UnknownSystem::size`] (#260). `null` for any other
    /// signature; a claimed one has its size in [`FarEnd::size`].
    pub size: Option<Size>,
    /// Whether its wormhole has a warning (#261): on an unclaimed
    /// signature, as [`UnknownSystem::warning`]; on a claimed one, as
    /// [`ConnectionLine::warning`]. `false` for any other signature.
    pub warning: bool,
    /// For a conflicting claim (spec #100 §9): every connection on the
    /// map claiming it, ordered by connection ID, a hole the view merges once.
    /// The row asks "Conflict: leads to ‹Y› or ‹Z›?" in place of where it
    /// leads, and offers the fix (`resolve_conflict`). Empty otherwise.
    pub conflict: Vec<Claimant>,
}

/// One of the connections claiming a conflicted signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Claimant {
    /// The connection, as in [`ConnectionLine::id`].
    pub connection_id: String,
    /// The system it leads to from the signature's system.
    pub system: FarSystem,
}

/// The far end of a claimed signature's connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FarEnd {
    /// The connection, as in [`ConnectionLine::id`].
    pub connection_id: String,
    /// The hole type of this signature's wormhole, such as `N062`, if
    /// known: entered, else inferred (#259), with nothing to tell which.
    pub hole_type: Option<String>,
    /// The system the connection leads to.
    pub system: FarSystem,
    /// The biggest ships the connection lets through, as
    /// [`ConnectionLine::size`] (#260). `null` when collapsed or when
    /// nothing gives one.
    pub size: Option<Size>,
    /// The connection is marked collapsed.
    pub collapsed: bool,
    /// The sig ID of the wormhole on the far side, if known.
    pub far_sig_id: Option<String>,
    /// The connection was founded on this signature (ADR 0010). Otherwise
    /// the signature was claimed later, and "Leads to" re-points it.
    pub founding: bool,
}

/// An unknown system: the far side of an unclaimed wormhole signature,
/// identified by that signature's key. It is a leaf of its system on the
/// map and can't be selected as a paste target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct UnknownSystem {
    /// The system the signature is in, one of [`MapView::systems`].
    pub system: u32,
    /// The signature's sig ID, `ABC-123`.
    pub sig_id: String,
    /// The hole type seen on the signature, such as `H296` or `K162`, if
    /// any.
    pub hole_type: Option<String>,
    /// The hole type inferred while none is entered (#258): the only
    /// possible one left. Never written to the map. The panel shows it as
    /// the type field's placeholder, so typing a type overrides it, and
    /// the ghost card in the inferred style.
    pub inferred_hole_type: Option<String>,
    /// The short class it leads into, as in [`SystemCard::class`]: the
    /// hole type's, else one a member set by hand (#171), else one every
    /// possible pair agrees on (#258). `null` when nothing gives one.
    pub class: Option<String>,
    /// Whether `class` is inferred (#258): shown in the inferred style, and
    /// the default option of the panel's class control, which a member can
    /// still set by hand.
    pub class_inferred: bool,
    /// Whether `class` comes from the hole type, so it can't be set by
    /// hand: the panel's class control is disabled.
    pub class_given: bool,
    /// When the signature was first added: the wormhole's first seen.
    pub first_seen: UtcMillis,
    /// When the signature expires: an EOL report's time plus what its stage
    /// allows (four hours or one hour) or, with no report, first seen plus
    /// its hole type's lifetime, entered or inferred (#258) (the longest of
    /// any type when none is known), exactly (spec #100 §2, ADR 0013). From then on
    /// the unknown system is hidden: no ghost card, no line. Like
    /// [`EstimateTimes`], the UI compares it with its clock.
    pub expires_at: UtcMillis,
    /// What members saw of the wormhole in game, on the signature.
    pub reported: SeenReports,
    /// When it should reach end of life and expire, from its hole type,
    /// entered or inferred (#258), and first seen, or a reported end of
    /// life, as for a connection. `null`
    /// when nothing gives anything to go on.
    pub estimate: Option<EstimateTimes>,
    /// The biggest ships it lets through: the signature's hole type's,
    /// else one a member set by hand (#256), else one every possible pair
    /// agrees on (#258). `null` when nothing gives one; a K162 has no size
    /// of its own.
    pub size: Option<Size>,
    /// Whether `size` is inferred (#258), as [`UnknownSystem::class_inferred`].
    pub size_inferred: bool,
    /// Whether `size` comes from the hole type, so it can't be set by
    /// hand: the panel's size control is disabled.
    pub size_given: bool,
    /// The hole types the wormhole can still be, given what is known about
    /// it (#257), ranked: the system's statics first, then `K162`, then by
    /// the class each leads into, then by code. `null` while a type is
    /// entered or inferred (#258); empty when no type fits.
    pub possible_hole_types: Option<Vec<PossibleHoleType>>,
    /// Whether no hole type fits what is known (#261, contradiction a),
    /// such as an `H296` entered in a C3: a warning under the type field.
    /// Gaps in static data never cause it.
    pub no_type_fits: bool,
    /// The class set by hand when it doesn't count because the hole type
    /// gives a different one (#261, contradiction b): a warning under the
    /// class field, with "Clear <class>" (`set_signature_class` with
    /// `null`). `null` otherwise.
    pub overridden_class: Option<String>,
    /// The size set by hand when it doesn't count because the hole type
    /// gives a different one (#261, contradiction b): a warning under the
    /// size field, with "Clear <size>" (`set_signature_size` with `null`).
    /// `null` otherwise.
    pub overridden_size: Option<Size>,
    /// Whether any of the warnings above shows: the line to the unknown
    /// system and the signature's row show a ⚠. A warning never blocks an
    /// edit.
    pub warning: bool,
}

/// One of a wormhole's possible hole types (#257), offered as a chip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PossibleHoleType {
    /// The hole type, such as `N062` or `K162`.
    pub code: String,
    /// Whether it counts as a static of the wormhole's system (★): one of
    /// its statics, or a `K162` a static of the far system could pair with.
    pub is_static: bool,
}

/// The wormhole end whose hole type field asks for suggestions (#311).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "kind")]
pub enum HoleTypeEnd {
    /// The end in `system_id` of `connection` (its ID, as in
    /// [`ConnectionLine::id`]): the Connection panel's Type field.
    Connection { connection: String, system_id: u32 },
    /// The end of unclaimed wormhole signature `sig_id` in `system_id`: its
    /// unknown system's Hole type field.
    Unknown { system_id: u32, sig_id: String },
}

/// What members reported of a wormhole that nobody has jumped through yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SeenReports {
    pub eol: Option<EolReport>,
    pub mass: Option<MassReport>,
}

/// The system at a claimed signature's far end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FarSystem {
    pub id: u32,
    /// As in [`SystemCard::name`].
    pub name: String,
    /// As in [`SystemCard::class`].
    pub class: Option<String>,
    pub label: Option<String>,
    pub home: bool,
}

/// The probe scanner's top-level category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum ScanGroup {
    Signature,
    Anomaly,
}

/// What kind of site a signature is; `Unknown` until scanned far enough.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum SignatureGroup {
    Wormhole,
    Data,
    Relic,
    Gas,
    Combat,
    Ore,
    Unknown,
}

impl From<polarized_runtime::ScanGroup> for ScanGroup {
    fn from(g: polarized_runtime::ScanGroup) -> Self {
        match g {
            polarized_runtime::ScanGroup::CosmicSignature => Self::Signature,
            polarized_runtime::ScanGroup::CosmicAnomaly => Self::Anomaly,
        }
    }
}

impl From<ScanGroup> for polarized_runtime::ScanGroup {
    fn from(g: ScanGroup) -> Self {
        match g {
            ScanGroup::Signature => Self::CosmicSignature,
            ScanGroup::Anomaly => Self::CosmicAnomaly,
        }
    }
}

impl From<polarized_runtime::SignatureGroup> for SignatureGroup {
    fn from(g: polarized_runtime::SignatureGroup) -> Self {
        use polarized_runtime::SignatureGroup as G;
        match g {
            G::Wormhole => Self::Wormhole,
            G::Data => Self::Data,
            G::Relic => Self::Relic,
            G::Gas => Self::Gas,
            G::Combat => Self::Combat,
            G::Ore => Self::Ore,
            G::Unknown => Self::Unknown,
        }
    }
}

impl From<SignatureGroup> for polarized_runtime::SignatureGroup {
    fn from(g: SignatureGroup) -> Self {
        match g {
            SignatureGroup::Wormhole => Self::Wormhole,
            SignatureGroup::Data => Self::Data,
            SignatureGroup::Relic => Self::Relic,
            SignatureGroup::Gas => Self::Gas,
            SignatureGroup::Combat => Self::Combat,
            SignatureGroup::Ore => Self::Ore,
            SignatureGroup::Unknown => Self::Unknown,
        }
    }
}

/// A static wormhole of a system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Static {
    /// The hole type, such as `N062`.
    pub code: String,
    /// The short class it leads into, as in [`SystemCard::class`].
    pub class: Option<String>,
}

/// A connection between two systems on the map.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ConnectionLine {
    /// `"<low>:<high>"`, the same whichever way it was jumped, or
    /// `"<low>:<high>@<system>/<sig ID>"` for a connection created from a
    /// signature (its founding signature). Opaque to the UI: pass it back
    /// as is in commands.
    pub id: String,
    /// The lower system ID.
    pub a: u32,
    /// The higher system ID.
    pub b: u32,
    /// Its wormholes are gone. It still counts for layout until pruned.
    pub collapsed: bool,
    /// The wormhole in system `a`.
    pub a_wormhole: WormholeLine,
    /// The wormhole in system `b`.
    pub b_wormhole: WormholeLine,
    /// When the connection was first seen; members may override it.
    pub first_seen: UtcMillis,
    /// What members saw in game, each with when it was reported.
    pub reported: Reported,
    /// When it should reach end of life and expire, from its hole type,
    /// entered or inferred (#259), and reported state. `null` when
    /// collapsed or when nothing is known to go on. The UI counts down to
    /// these itself: they don't change as time passes, so time passing
    /// never causes a push.
    pub estimate: Option<EstimateTimes>,
    /// The biggest ships it lets through, from the end that isn't a K162,
    /// else one a member set by hand (#256), else one every possible pair
    /// agrees on (#259), such as an inferred type's. `null` when collapsed
    /// or when nothing gives one.
    pub size: Option<Size>,
    /// Whether `size` is inferred (#259): the line's size label is shown
    /// in the inferred style, and it is the default option of the panel's
    /// size control, which a member can still set by hand.
    pub size_inferred: bool,
    /// Whether `size` comes from an entered hole type, so it can't be set
    /// by hand: the panel's size control is disabled.
    pub size_given: bool,
    /// The size set by hand when it doesn't count because an entered hole
    /// type gives a different one (#261, contradiction b): a warning under
    /// the panel's size control, with "Clear <size>"
    /// (`set_connection_size` with `null`). `null` otherwise, and once
    /// collapsed.
    pub overridden_size: Option<Size>,
    /// Whether either end has a warning (#261): the line's label shows a ⚠.
    /// A warning never blocks an edit.
    pub warning: bool,
    /// The EVE-Scout entry an imported connection came from, such as
    /// `"80341"`: set exactly when it is drawn as an import, in EVE-Scout
    /// blue (spec #131 §12.2), with a Source row in its panel (§12.7).
    /// `null` for a member's own connection, including one a member
    /// re-pointed or added again.
    pub eve_scout_entry: Option<String>,
}

/// One end of a connection: the wormhole in one system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct WormholeLine {
    /// The system this wormhole is in.
    pub system: u32,
    /// `ABC-123`, if known.
    pub sig_id: Option<String>,
    /// Such as `H296` or `K162`, if known.
    pub hole_type: Option<String>,
    /// The hole type inferred while none is entered (#259): the only
    /// possible one left, such as the `K162` at the far end of an `H296`.
    /// Never written to the map. The panel shows it as the type field's
    /// placeholder, so typing a type overrides it.
    pub inferred_hole_type: Option<String>,
    /// The hole types this end can still be, given what is known about the
    /// pair (#259), ranked as [`UnknownSystem::possible_hole_types`]. `null`
    /// while a type is entered or inferred; empty when no type fits.
    pub possible_hole_types: Option<Vec<PossibleHoleType>>,
    /// The short class this end leads into, as in [`SystemCard::class`]:
    /// the far system's, which is known. `null` when static data doesn't
    /// know it.
    pub class: Option<String>,
    /// Whether no pair of hole types fits what is known (#261,
    /// contradiction a), such as both ends entered as `K162`: the same at
    /// both ends, a warning under each type field. Gaps in static data
    /// never cause it.
    pub no_type_fits: bool,
    /// The class set by hand on the signature claimed here, when the far
    /// system's class, which is known and beats it, differs (#261,
    /// contradiction b): a warning, with "Clear <class>"
    /// (`set_signature_class` on `sig_id` with `null`). `null` otherwise.
    pub overridden_class: Option<String>,
    /// What static data says about the hole type. A K162 has no data of its
    /// own, so it shows the other end's lifetime and mass once that end's
    /// type is known, entered or inferred (#259), leading to the other end's
    /// system.
    pub details: Option<HoleTypeDetails>,
    /// The sig IDs a claim can pick for this end, in order: the system's
    /// unclaimed Wormhole-group signatures, expired ones included. Never a
    /// sig a connection claims.
    pub claimable: Vec<String>,
    /// Whether `sig_id` is a conflicting claim (spec #100 §9): another
    /// connection on the map claims it too. The line shows a warning, and the
    /// Connection panel this side, pointing to the fix on its row.
    pub conflict: bool,
}

/// A hole type's static data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct HoleTypeDetails {
    /// How long the wormhole lives after it spawns.
    pub lifetime_minutes: u32,
    /// Total mass it can pass before it collapses.
    pub max_mass_kg: Kilograms,
    /// The heaviest ship that fits through.
    pub max_jump_mass_kg: Kilograms,
    /// The short class it leads into, as in [`SystemCard::class`].
    pub class: Option<String>,
    /// The biggest ships it lets through, from `max_jump_mass_kg`.
    pub size: Size,
}

/// The biggest ships a wormhole lets through, bucketed in core from its hole
/// type's max jump mass, or set by hand (#256). Serialized as shown: `S`,
/// `M`, `L` or `XL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum Size {
    S,
    M,
    L,
    #[serde(rename = "XL")]
    Xl,
}

impl From<polarized_runtime::Size> for Size {
    fn from(size: polarized_runtime::Size) -> Self {
        match size {
            polarized_runtime::Size::S => Self::S,
            polarized_runtime::Size::M => Self::M,
            polarized_runtime::Size::L => Self::L,
            polarized_runtime::Size::Xl => Self::Xl,
        }
    }
}

impl From<Size> for polarized_runtime::Size {
    fn from(size: Size) -> Self {
        match size {
            Size::S => Self::S,
            Size::M => Self::M,
            Size::L => Self::L,
            Size::Xl => Self::Xl,
        }
    }
}

/// A connection's reported state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Reported {
    pub eol: Option<EolReport>,
    pub mass: Option<MassReport>,
    /// When the connection was marked collapsed.
    pub collapsed: Option<UtcMillis>,
}

/// A reported end of life: the stage seen, and when (ADR 0012).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub struct EolReport {
    pub stage: EolStage,
    pub at: UtcMillis,
    /// The import wrote it for a scout's EOL on EVE-Scout (spec #131 §5.3),
    /// not a member.
    pub by_eve_scout: bool,
}

/// The stage of end of life a wormhole was seen at in game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum EolStage {
    /// At most four hours left.
    Eol4h,
    /// At most one hour left.
    Eol1h,
}

impl From<polarized_runtime::EolStage> for EolStage {
    fn from(stage: polarized_runtime::EolStage) -> Self {
        match stage {
            polarized_runtime::EolStage::Eol4h => Self::Eol4h,
            polarized_runtime::EolStage::Eol1h => Self::Eol1h,
        }
    }
}

impl From<EolStage> for polarized_runtime::EolStage {
    fn from(stage: EolStage) -> Self {
        match stage {
            EolStage::Eol4h => Self::Eol4h,
            EolStage::Eol1h => Self::Eol1h,
        }
    }
}

/// A reported mass reduction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub struct MassReport {
    pub mass: MassState,
    pub at: UtcMillis,
}

/// How much mass a wormhole has left, as seen in game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub enum MassState {
    /// Under half its mass left.
    Reduced,
    /// Under 10% of its mass left.
    Critical,
}

impl From<polarized_runtime::MassState> for MassState {
    fn from(m: polarized_runtime::MassState) -> Self {
        match m {
            polarized_runtime::MassState::Reduced => Self::Reduced,
            polarized_runtime::MassState::Critical => Self::Critical,
        }
    }
}

impl From<MassState> for polarized_runtime::MassState {
    fn from(m: MassState) -> Self {
        match m {
            MassState::Reduced => Self::Reduced,
            MassState::Critical => Self::Critical,
        }
    }
}

/// A connection's estimate as absolute times. Before `eol4h_at` it is
/// fresh, from `eol4h_at` it is at EOL 4h, from `eol1h_at` at EOL 1h, and
/// from `expires_at` it has likely expired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
pub struct EstimateTimes {
    /// When it reaches EOL 4h, the first stage of end of life.
    pub eol4h_at: UtcMillis,
    /// When it reaches EOL 1h, the second stage of end of life.
    pub eol1h_at: UtcMillis,
    /// When it has likely expired.
    pub expires_at: UtcMillis,
}

/// Which connection "Leads to" writes a signature onto (spec #100 §5.2).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "kind")]
pub enum ConnectionPick {
    /// The one connection to the named system whose end is open, if there
    /// is exactly one, or a new connection if there is none. With several,
    /// nothing is written and the answer is [`LeadsTo::Choose`].
    Decide,
    /// That connection, one of a [`LeadsTo::Choose`]'s connections.
    Existing { connection_id: String },
    /// A new connection, founded on the signature.
    New,
}

/// What "Leads to" did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind")]
pub enum LeadsTo {
    /// The signature was claimed onto a connection, or a new one added.
    Done,
    /// Nothing yet: the signature founded its connection, so pointing it
    /// elsewhere removes that connection (spec #100 §8). The map previews
    /// the removal in [`MapView::removal`]; Remove writes it all.
    Previewing,
    /// Nothing yet: several connections to the named system have their end
    /// open. Ask again with one of them, or a new connection.
    Choose { connections: Vec<OpenConnection> },
}

/// A connection whose end in a signature's system is still open, offered
/// by [`LeadsTo::Choose`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct OpenConnection {
    /// The connection, as in [`ConnectionLine::id`].
    pub connection_id: String,
    pub first_seen: UtcMillis,
    /// The hole type seen on its end in the signature's system, if known.
    pub hole_type: Option<String>,
    /// The sig ID claimed on its far end, if any.
    pub far_sig_id: Option<String>,
}

/// A system found by [`search_systems`](crate::Shell::search_systems).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SystemHit {
    pub id: u32,
    pub name: String,
    pub class: Option<String>,
    pub region: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gate_character_that_does_not_pass_is_left_out_of_the_session() {
        let at = UtcMillis(1);
        assert!(!GateStanding::Passes { checked_at: at }.left_out());
        let grace = GateStanding::Grace {
            checked_at: at,
            until: at,
        };
        assert!(!grace.left_out(), "it passes on its last check");
        assert!(GateStanding::NotAllowed.left_out());
        assert!(GateStanding::Unverifiable.left_out());
    }
}
