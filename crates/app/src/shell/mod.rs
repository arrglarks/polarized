//! The app's Rust side without Tauri: the installation, the UI model built
//! from it, the commands, and the topic pushes they cause.
//!
//! This module holds the shell itself, the maps and the active map view.
//! The rest is split by concern: which topics each change pushes
//! (`changes`), map edits (`edits`), the selected system, scanner pastes and
//! the clipboard (`paste`), the scans that wait for a held jump
//! (`waiting_scans`), cascade removals and their preview (`removal`),
//! characters, their logins and switches (`characters`), gated maps' policy
//! picker and invite preview (`gate`), names from ESI for the Network menu
//! (`names`), ESI polling and the `presence` topic (`presence`), reading
//! EVE's logs (`logs`), what the characters' logs and ESI come to
//! (`jump_sources`), EVE-Scout's feed (`eve_scout`), zKillboard's kills
//! (`kills`), the alerts for kill warnings (`alerts`), the Destinations list
//! and its routes (`destinations`), signature prompts (`prompts`), sharing
//! maps: Tor status, invites, joining, leaving and peers (`sharing`), and the
//! check for new versions (`updates`), and the pictures of the web layout that
//! it keeps for the UI (`web_picture`).

mod acl;
mod alerts;
mod changes;
mod characters;
mod destinations;
mod edits;
mod eve_scout;
mod gate;
mod jump_sources;
mod kills;
mod log_notices;
mod logs;
mod names;
mod ownership;
mod paste;
mod presence;
mod prompts;
mod recheck;
mod removal;
mod sharing;
mod undo;
mod updates;
mod waiting_scans;
mod web_picture;

pub use alerts::ALERT_WINDOW;
pub use log_notices::LOG_NOTICE_AFTER;
pub use logs::LOG_TICK;
pub use sharing::{INVITE_TIMEOUT, Network};

/// What [`Shell::open_with`] can change from [`Shell::open`].
pub struct OpenOptions {
    /// How the maps reach peers. Offline unless given: maps never reach a
    /// peer.
    pub network: Network,
    /// How long after an `active_map_view` push further changes are
    /// combined. [`COMBINE_WINDOW`] unless given; tests that can't rely on
    /// timing lengthen it.
    pub combine_window: Duration,
    /// How often `presence` is pushed at most. [`PRESENCE_INTERVAL`] unless
    /// given, and lengthened by tests in the same way.
    pub presence_interval: Duration,
    /// How often gated maps re-check their characters and their peers'.
    /// [`RecheckTiming::Standard`] unless given; only the end-to-end tests
    /// shorten it.
    pub recheck: RecheckTiming,
    /// Where EVE-Scout's feed is. The real one unless given; it is only
    /// fetched once [`Shell::start_polling`] runs, or a test polls it.
    pub eve_scout: EveScoutConfig,
    /// Where to look for new versions. The real GitHub unless given; it is
    /// only asked once [`Shell::start_update_checks`] runs, or a test
    /// checks.
    pub releases: ReleasesConfig,
    /// Where zKillboard's feed is. Nowhere unless given: no kills are read.
    pub zkillboard: Option<ZkillboardConfig>,
    /// How much longer than [`NO_NEWS_AFTER`](polarized_runtime::NO_NEWS_AFTER)
    /// the maps wait for another member's kills before this installation
    /// reads them. At random unless given; tests fix it.
    pub kill_spread: Option<Duration>,
    /// Where to look for EVE's `logs` folders, which the characters' Local
    /// chat logs are read from. Nowhere unless given, as if on Linux: so no
    /// test reads the developer's own logs.
    pub log_places: LogPlaces,
    /// How the files in them are read. From the disk unless given; tests
    /// give trouble with it.
    pub log_files: Arc<dyn LogFiles>,
    /// Asks the user for the folder of EVE's logs. Always cancelled unless
    /// given.
    pub folder_picker: Arc<dyn FolderPicker>,
    /// What to use for [`LOG_NOTICE_AFTER`]. Only the end-to-end tests shorten
    /// it.
    pub log_notice_after: Duration,
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self {
            network: Network::offline(),
            combine_window: COMBINE_WINDOW,
            presence_interval: PRESENCE_INTERVAL,
            recheck: RecheckTiming::Standard,
            eve_scout: EveScoutConfig::eve_scout(),
            releases: ReleasesConfig::github(),
            zkillboard: None,
            kill_spread: None,
            log_places: LogPlaces {
                os: Os::Linux,
                home: None,
                documents: None,
            },
            log_files: Arc::new(Disk),
            folder_picker: Arc::new(NoFolderPicker),
            log_notice_after: LOG_NOTICE_AFTER,
        }
    }
}

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_esi::{
    Browser, CharacterStatus, Characters, EsiConfig, Keychain, OsKeychain, Poller, SsoConfig,
    SystemBrowser,
};
use polarized_eve_logs::{Disk, JumpSource, LogFiles, LogPlaces, LogReader, LogStatus, Os, Source};
use polarized_eve_scout::{EveScoutConfig, Feed};
use polarized_gate::EsiAffiliations;
use polarized_gate::EsiGate;
use polarized_releases::{Releases, ReleasesConfig, Version};
use polarized_runtime::{
    Chains, Character, ConnectionChoice, EditError, FeedTurns, Installation, LedTo, MapId, MapName,
    MapState, Member, MemberError, OffReason, OpenError, RecheckTiming, SigId, Signature,
    SigningPublicKey, Status, SwitchError, SystemId, Timestamp, chains, looks_like_scanner_paste,
};
use polarized_sde::Sde;
use polarized_zkillboard::ZkillboardConfig;
use serde::Serialize;
use tokio::sync::{Notify, broadcast, oneshot};
use tokio::task::JoinHandle;

use self::changes::{Change, PartsChanged, Reread};
use self::jump_sources::{HeldJump, LastJump};
use crate::args;
use crate::clipboard::{CLIPBOARD_POLL, Clipboard, Seen};
use crate::error::{CommandError, ErrorKind};
use crate::folder_picker::{FolderPicker, NoFolderPicker};
use crate::kill_warnings::KillWarnings;
use crate::map_view;
use crate::topic::{
    self, CharacterEntry, CharacterId, HoleTypeEnd, MapEntry, MapSwitch, Notice, OfflineCharacter,
    PolicyIds, PossibleHoleType, PresenceEntry, SwitchOutcome, SystemHit, TorState, UiMapId,
    UtcMillis,
};

/// How often [`Shell::start_polling`] polls ESI. Each poll asks only what
/// is due (see `polarized_esi::Poller`), so this is the finest step, not the
/// request rate.
pub const POLL_TICK: Duration = Duration::from_secs(1);

/// How long after an `active_map_view` push further changes are held back
/// and combined into one push (ADR 0008).
pub const COMBINE_WINDOW: Duration = Duration::from_millis(100);

/// The `presence` topic is pushed at most this often, unless a held jump was
/// settled (ADR 0008).
pub const PRESENCE_INTERVAL: Duration = Duration::from_secs(1);

/// An event the UI receives: a topic or a [`Notice`].
pub trait UiEvent: tauri_specta::Event + Serialize + Clone + Send + 'static {}

impl<T: tauri_specta::Event + Serialize + Clone + Send + 'static> UiEvent for T {}

/// Where pushes go: the Tauri app handle in the app, a recorder in tests.
pub trait Sink: Send + Sync + 'static {
    fn emit<E: UiEvent>(&self, event: &E);
}

impl<R: tauri::Runtime> Sink for tauri::AppHandle<R> {
    fn emit<E: UiEvent>(&self, event: &E) {
        if let Err(e) = event.emit(self) {
            eprintln!("couldn't push {} to the UI: {e}", E::NAME);
        }
    }
}

/// What logging characters in needs: where EVE SSO and ESI are, where
/// refresh tokens go, and which browser to open.
pub struct Login {
    pub config: SsoConfig,
    pub esi: EsiConfig,
    pub keychain: Arc<dyn Keychain>,
    pub browser: Arc<dyn Browser>,
}

impl Login {
    /// The real EVE SSO (client ID from [`SsoConfig::from_env`]), the OS
    /// keychain and the system browser.
    pub fn system() -> Self {
        Self {
            config: SsoConfig::from_env(),
            esi: EsiConfig::eve(),
            keychain: Arc::new(OsKeychain::default()),
            browser: Arc::new(SystemBrowser),
        }
    }
}

/// The open installation plus the UI's view of it.
///
/// Every command takes `&self`, so a `Shell` lives in Tauri's managed state.
/// Background tasks watch each map's status stream: a change refreshes the
/// map's name in the `maps` topic and, for the active map, the
/// `active_map_view` topic.
pub struct Shell<S> {
    shared: Arc<Shared<S>>,
    /// Held while a map is created, joined or left, one at a time. Switching to
    /// another map doesn't wait for it.
    adding_or_leaving: tokio::sync::Mutex<()>,
    /// The view, presence, kill, destination and Tor status pushers, and what
    /// else runs until shutdown.
    tasks: Mutex<Vec<JoinHandle<()>>>,
    /// One status watcher per map, stopped when the map is left.
    watchers: Mutex<BTreeMap<MapId, JoinHandle<()>>>,
    /// Asks the clipboard thread to read or write now; dropping it stops the
    /// thread.
    clipboard: Mutex<Option<std::sync::mpsc::Sender<paste::ClipboardRequest>>>,
}

/// What the background tasks share with the commands.
struct Shared<S> {
    installation: Installation,
    /// Shared with the gated maps' gate services (`polarized_gate::EsiGate`), which
    /// hand out the characters' gate tokens.
    characters: Arc<Characters>,
    /// Shared with the gated maps' gate services, for affiliation lookups.
    poller: Arc<Poller>,
    /// Where EVE keeps its logs on this computer.
    log_places: LogPlaces,
    log_files: Arc<dyn LogFiles>,
    folder_picker: Arc<dyn FolderPicker>,
    /// Held while the user is asked for a folder.
    picking_folder: tokio::sync::Mutex<()>,
    /// See [`OpenOptions::log_notice_after`].
    log_notice_after: Duration,
    /// Reads the characters' Local chat logs. Held from reading until the
    /// outcomes are applied, and only by who reads (see [`logs`]). Taken
    /// before `jump_sources`.
    log_reader: Arc<tokio::sync::Mutex<LogReader>>,
    /// Each character's jump source, by ID. Whoever learns something about
    /// a character holds this from telling the jump source until the
    /// outcomes are applied, so that they are applied in order (see
    /// [`presence`]). Never held while waiting for ESI or a file. Taken before
    /// `rereading` and the model's lock.
    jump_sources: tokio::sync::Mutex<BTreeMap<u64, JumpSource>>,
    /// EVE-Scout's feed: one for the installation, whatever its maps.
    eve_scout: Feed,
    /// What retiring imports needs to remember locally (see [`eve_scout`]).
    retiring: Mutex<eve_scout::Retiring>,
    /// When other members' fetches of the feed were first seen here (see
    /// [`eve_scout`]).
    peer_fetches: Mutex<eve_scout::PeerFetches>,
    /// The check for new versions.
    releases: Releases,
    /// When zKillboard's feed is read for the maps, if there is one to read.
    feed_turns: Option<FeedTurns>,
    /// The user has confirmed that characters may be switched on in more
    /// than one map (shared characters).
    sharing_confirmed: AtomicBool,
    sink: S,
    /// What the topics are built from. Pushes happen while it is locked, so
    /// they reach the sink in the order the model changed.
    model: Mutex<Model>,
    /// Held while a map is read again for the model, so that an older read
    /// never replaces a newer one. Taken before the model's lock.
    rereading: tokio::sync::Mutex<()>,
    /// Held while a scan goes into a map, or while it is decided that it
    /// waits, so that scans go in in the order they were pasted. Taken before
    /// `rereading` and the model's lock, and never while `jump_sources` is
    /// held.
    pasting: tokio::sync::Mutex<()>,
    /// Held while a setting that `destinations` is made from is written and
    /// the model takes it over. Taken before the model's lock.
    changing_destination_settings: tokio::sync::Mutex<()>,
    /// Wakes the view, presence, kill and destination pushers, and lets
    /// waiting scans go.
    wakes: changes::Wakes,
    /// The clipboard text last read or pasted.
    clipboard_seen: Mutex<Seen>,
    /// Names from ESI that topics show (see [`names`]).
    esi_names: Mutex<names::EsiNames>,
    /// Wakes the name resolver: a topic is waiting for names.
    names_wanted: Notify,
    /// Wakes what raises alerts: a system alerted.
    alerts_wanted: Notify,
}

#[derive(Debug, Default)]
struct Model {
    names: BTreeMap<MapId, String>,
    /// Joined maps whose document hasn't arrived yet.
    waiting: BTreeSet<MapId>,
    active: Option<MapId>,
    tor: TorState,
    /// How fresh EVE-Scout's feed is, as last pushed.
    eve_scout: topic::EveScoutFeed,
    /// The newer version the last check that got an answer found, if any,
    /// dismissed or not.
    newer: Option<Version>,
    /// The check for new versions, as last pushed.
    updates: topic::Updates,
    /// The settings for kills, as last pushed.
    kill_settings: topic::KillSettings,
    /// The settings routes are chosen by, as last pushed.
    route_settings: topic::RouteSettings,
    /// What the last read of EVE's logs came to; `None` before the first
    /// and while they aren't read.
    log_status: Option<LogStatus>,
    /// What the notices about EVE's logs depend on.
    log_notices: log_notices::LogNotices,
    /// The setting for EVE's logs, as last pushed.
    eve_logs: topic::EveLogs,
    /// Each map's selected system, where it was picked by hand: where
    /// scanner pastes go. A map that isn't here follows its characters (see
    /// [`Shared::followed`]). A UI idea, not part of the map, so it
    /// isn't saved.
    selected: BTreeMap<MapId, Selection>,
    /// How many selections have been made by hand, in any map. See
    /// [`topic::MapView::picks`].
    picks: u32,
    /// What each of our characters was last seen doing: from ESI, and in
    /// the system its jump source gives. A map may show it elsewhere: read
    /// it through [`Model::heard_on`].
    heard: BTreeMap<u64, Heard>,
    /// What to show that each of our characters' jumps are taken from, as
    /// its jump source last had it.
    shown_sources: BTreeMap<u64, Source>,
    /// The held jump of each character that has one, from when it was read
    /// until it is settled. In memory only (H7 of #541).
    held: BTreeMap<u64, HeldJump>,
    /// The scans that wait for a held jump, in the order they were pasted
    /// (see [`waiting_scans`]).
    waiting_scans: Vec<waiting_scans::WaitingScan>,
    /// How many scans have had to wait, in any map.
    scans_waited: u64,
    /// When each character last jumped or respawned.
    last_jump: BTreeMap<u64, LastJump>,
    /// How many times any did.
    jumps_seen: u64,
    /// Each map as last read, for its roster (ADR 0017) and to tell what a
    /// change to it changed.
    maps: BTreeMap<MapId, MapState>,
    /// When each character was last seen online in each map, ours or a
    /// peer's. In memory only: it never goes in the map (ADR 0017).
    last_seen: BTreeMap<(MapId, u64), Timestamp>,
    /// The `presence` topic as last pushed.
    pushed_presence: Option<topic::Presence>,
    /// The time now, for kills: when they were last aged or read, if ever.
    kills_at: Option<Timestamp>,
    /// The `kills` topic as last pushed.
    pushed_kills: Option<topic::Kills>,
    /// Which kills have warned and which systems alerted, on any map.
    kill_warnings: KillWarnings,
    /// The systems that alerted since the last sound and desktop
    /// notification, by ID (see [`alerts`]).
    alerting: BTreeMap<u32, topic::KillWarning>,
    /// What the Destinations list needs to remember.
    destinations: destinations::Kept,
    /// The cards that the view last built has only from presence, to tell
    /// when presence changes which those are (#400, #607).
    presence_cards: Option<PresenceCards>,
    /// What the view last built took from its map's signed snapshots, to
    /// tell when a change to them changes the view.
    homes_shown: Option<(MapId, HomesShown)>,
    /// Signatures a paste didn't contain, offered for removal, by map and
    /// system.
    offers: BTreeMap<(MapId, SystemId), Offer>,
    /// The last offer ID handed out.
    offer_ids: u32,
    /// The cascade removal each map previews, waiting for the user to
    /// confirm or cancel it.
    removals: BTreeMap<MapId, removal::PendingRemoval>,
    /// The signature prompts each map shows on this installation, oldest
    /// first. Never part of the map.
    prompts: BTreeMap<MapId, Vec<prompts::Prompt>>,
    /// What the latest confirmed cascade removal wrote, for its undo
    /// toast. In memory only; see [`undo`].
    undo: Option<undo::UndoRecord>,
    /// The last undo token handed out.
    undo_tokens: u32,
    /// Each character's last check against each gated map's access policy,
    /// by map and character.
    gate_checks: BTreeMap<(MapId, u64), topic::CheckVerdict>,
    /// The characters found to have no login that can prove them to members
    /// of gated maps. Only looked for once one is switched on, or about to
    /// be, for a gated map.
    unproven: BTreeSet<u64>,
}

/// What a map view takes from the map's signed snapshots (ADR 0018).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HomesShown {
    may_edit: bool,
    /// The version and signer of the home list in force; `None` if the
    /// homes are the document's.
    list: Option<(u64, SigningPublicKey)>,
}

impl HomesShown {
    fn of(member: &Member) -> Self {
        let roles = member.roles();
        let list = roles.as_ref().and_then(|roles| roles.homes());
        Self {
            may_edit: member.may_edit_homes(),
            list: list.map(|list| (list.version(), list.signer())),
        }
    }
}

/// The cards a map view has only because an online character is in the
/// system, as it was built.
#[derive(Debug)]
struct PresenceCards {
    map: MapId,
    /// The map the view was built from.
    state: MapState,
    without_presence: map_view::WithoutPresence,
    cards: BTreeSet<SystemId>,
}

impl PresenceCards {
    fn new(
        map: MapId,
        state: MapState,
        without_presence: map_view::WithoutPresence,
        present: &BTreeSet<SystemId>,
    ) -> Self {
        let cards = without_presence.cards_from(&state, present);
        Self {
            map,
            state,
            without_presence,
            cards,
        }
    }

    /// Whether the view of the active map `active` has other such cards
    /// than online characters in `present` give it now.
    fn is_outdated(&self, active: Option<MapId>, present: &BTreeSet<SystemId>) -> bool {
        active == Some(self.map)
            && self.without_presence.cards_from(&self.state, present) != self.cards
    }
}

/// A selection picked by hand. It lasts until a character switched on for
/// the map jumps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Selection {
    Picked(SystemId),
    /// Nothing is selected.
    Cleared,
}

/// A character's presence and when it last changed.
#[derive(Debug, Clone)]
struct Heard {
    presence: polarized_esi::Presence,
    at: SystemTime,
    /// Whether the selection can follow it and scans can be its: it is
    /// online, or has jumped since ESI last said that it isn't. That answer
    /// can be 60 s old, and no offline character jumps (J6 of #541).
    is_playing: bool,
}

/// An offer to remove the signatures a scan didn't contain. It lasts until
/// it is dismissed or the system's signatures change.
#[derive(Debug)]
struct Offer {
    /// Tells it from the system's earlier offers.
    id: u32,
    sig_ids: Vec<SigId>,
    /// The system's signatures when the offer was made.
    signatures: Vec<Signature>,
}

impl Model {
    fn installation(&self) -> topic::Installation {
        topic::Installation {
            active_map: self.active.map(UiMapId::from),
            tor: self.tor,
            eve_scout: self.eve_scout.clone(),
            updates: self.updates.clone(),
            kills: self.kill_settings,
            routes: self.route_settings,
            eve_logs: self.eve_logs.clone(),
        }
    }

    /// Every map's ID and name, in the map switcher's order: by name,
    /// ignoring case.
    fn in_order(&self) -> Vec<(MapId, &str)> {
        let mut maps: Vec<_> = self.names.iter().map(|(id, n)| (*id, n.as_str())).collect();
        maps.sort_by_key(|(id, name)| (name.to_lowercase(), *name, id.to_string()));
        maps
    }

    fn first_map(&self) -> Option<MapId> {
        self.in_order().first().map(|(id, _)| *id)
    }

    /// Keeps map `id`, just read as `state`, and says what of it is new.
    fn keep_map(&mut self, id: MapId, state: MapState) -> PartsChanged {
        let Some(was) = self.maps.get_mut(&id) else {
            self.maps.insert(id, state);
            return PartsChanged {
                roster: true,
                map_destinations: true,
                rest: true,
            };
        };
        let roster = was.roster != state.roster;
        let map_destinations = was.map_destinations != state.map_destinations;
        // What is left to differ is the rest.
        was.roster.clone_from(&state.roster);
        was.map_destinations.clone_from(&state.map_destinations);
        let rest = *was != state || !(roster || map_destinations);
        *was = state;
        PartsChanged {
            roster,
            map_destinations,
            rest,
        }
    }

    /// Drops everything kept for map `id`, which was left. Only `active` is
    /// the caller's to change, through [`Model::set_active`].
    fn forget_map(&mut self, id: MapId) {
        // Every field is named, so that a new one can't be missed here.
        let Self {
            names,
            waiting,
            active: _,
            tor: _,
            eve_scout: _,
            newer: _,
            updates: _,
            kill_settings: _,
            route_settings: _,
            log_status: _,
            log_notices: _,
            eve_logs: _,
            selected,
            picks: _,
            heard: _,
            shown_sources: _,
            held: _,
            waiting_scans,
            scans_waited: _,
            last_jump: _,
            jumps_seen: _,
            maps,
            last_seen,
            pushed_presence: _,
            kills_at: _,
            pushed_kills: _,
            kill_warnings: _,
            alerting: _,
            destinations: _,
            presence_cards,
            homes_shown,
            offers,
            offer_ids: _,
            removals,
            prompts,
            undo,
            undo_tokens: _,
            gate_checks,
            unproven: _,
        } = self;
        names.remove(&id);
        waiting.remove(&id);
        selected.remove(&id);
        maps.remove(&id);
        last_seen.retain(|(map, _), _| *map != id);
        presence_cards.take_if(|cards| cards.map == id);
        homes_shown.take_if(|(map, _)| *map == id);
        offers.retain(|(map, _), _| *map != id);
        removals.remove(&id);
        prompts.remove(&id);
        waiting_scans.retain(|scan| !scan.is_for(id));
        undo.take_if(|record| record.is_for(id));
        gate_checks.retain(|(map, _), _| *map != id);
    }
}

impl<S: Sink> Shell<S> {
    /// Opens the installation in `data_dir` and works out the active map: the
    /// one remembered in the settings if it still exists, otherwise the first
    /// in the switcher. Characters are listed as `Ok` until
    /// [`check_characters`](Self::check_characters) runs.
    ///
    /// The maps never reach a peer: see [`open_with`](Self::open_with).
    pub async fn open(
        data_dir: impl Into<PathBuf>,
        sink: S,
        login: Login,
    ) -> Result<Self, OpenError> {
        Self::open_with(data_dir, sink, login, OpenOptions::default()).await
    }

    /// [`Shell::open`] with `options`, such as the maps shared over Tor in
    /// the app.
    pub async fn open_with(
        data_dir: impl Into<PathBuf>,
        sink: S,
        login: Login,
        options: OpenOptions,
    ) -> Result<Self, OpenError> {
        let OpenOptions {
            network,
            combine_window,
            presence_interval,
            recheck,
            eve_scout,
            releases,
            zkillboard,
            kill_spread,
            log_places,
            log_files,
            folder_picker,
            log_notice_after,
        } = options;
        let log_reader = LogReader::new(log_files.clone());
        let poller = Arc::new(Poller::new(login.esi));
        // The characters are listed in installation data, so they can only
        // be handed to the gate services once the installation is open.
        let (gate, gate_characters) = EsiGate::new(&login.config, poller.clone(), recheck);
        let installation = Installation::open_with_gate(data_dir, network.transport, gate).await?;
        let characters =
            gate_characters.fill(login.config, login.keychain, login.browser, &installation);
        let mut model = Model {
            tor: TorState::from(*network.tor.borrow()),
            ..Model::default()
        };
        let members = installation.members();
        for member in &members {
            match member.state().await {
                Ok(state) => {
                    model
                        .names
                        .insert(member.map_id(), state.meta.name.to_string());
                    model.maps.insert(member.map_id(), state);
                }
                // A joined map that hasn't arrived. Its invite's name isn't
                // kept, so it is shown under its ID until it arrives.
                Err(MemberError::Read(_)) => {
                    model
                        .names
                        .insert(member.map_id(), sharing::unnamed(member.map_id()));
                    model.waiting.insert(member.map_id());
                }
                Err(e) => sink.emit(&Notice::BackgroundFailure {
                    message: format!("map {} can't be read: {e}", member.map_id()),
                }),
            }
        }
        let active = installation
            .settings()
            .active_map
            .filter(|id| model.names.contains_key(id))
            .or_else(|| model.first_map());
        model.set_active(active);
        let sharing_confirmed =
            AtomicBool::new(installation.settings().shared_characters_confirmed);
        let shared = Arc::new(Shared {
            installation,
            characters,
            poller,
            log_places,
            log_files,
            folder_picker,
            picking_folder: tokio::sync::Mutex::new(()),
            log_notice_after,
            log_reader: Arc::new(tokio::sync::Mutex::new(log_reader)),
            jump_sources: tokio::sync::Mutex::default(),
            eve_scout: Feed::new(eve_scout, Sde::embedded()),
            releases: Releases::new(releases, SystemTime::now()),
            feed_turns: zkillboard.map(|config| {
                let turns = FeedTurns::new(polarized_zkillboard::Feed::new(config));
                match kill_spread {
                    Some(spread) => turns.with_spread(spread),
                    None => turns,
                }
            }),
            retiring: Mutex::default(),
            peer_fetches: Mutex::default(),
            sharing_confirmed,
            sink,
            model: Mutex::new(model),
            rereading: tokio::sync::Mutex::new(()),
            pasting: tokio::sync::Mutex::new(()),
            changing_destination_settings: tokio::sync::Mutex::new(()),
            wakes: changes::Wakes::default(),
            clipboard_seen: Mutex::default(),
            esi_names: Mutex::default(),
            names_wanted: Notify::new(),
            alerts_wanted: Notify::new(),
        });
        {
            let mut model = shared.model();
            model.pushed_presence = Some(shared.presence_topic(&model));
            model.pushed_kills = Some(shared.kills_topic(&model));
            model.keep_destination_settings(&shared.installation.settings());
            shared.renew_destinations(&mut model);
            model.updates = shared.updates_topic(&model);
            model.kill_settings = shared.kill_settings();
            model.eve_logs = shared.eve_logs_topic(&model);
        }
        let tasks = vec![
            tokio::spawn(push_views(shared.clone(), combine_window)),
            tokio::spawn(presence::push_presence(shared.clone(), presence_interval)),
            tokio::spawn(kills::push_kills(shared.clone(), combine_window)),
            tokio::spawn(destinations::push_destinations(
                shared.clone(),
                combine_window,
            )),
            tokio::spawn(waiting_scans::release_waiting_scans(shared.clone())),
            tokio::spawn(sharing::push_tor(shared.clone(), network.tor)),
            tokio::spawn(characters::push_login_phase(shared.clone())),
            tokio::spawn(characters::note_proof(shared.clone())),
            tokio::spawn(names::resolve_names(shared.clone())),
        ];
        let watchers = members
            .into_iter()
            .map(|m| (m.map_id(), watch(shared.clone(), m).0))
            .collect();
        Ok(Self {
            shared,
            adding_or_leaving: tokio::sync::Mutex::new(()),
            tasks: Mutex::new(tasks),
            watchers: Mutex::new(watchers),
            clipboard: Mutex::default(),
        })
    }

    pub fn sink(&self) -> &S {
        &self.shared.sink
    }

    /// The `installation` topic's current value.
    pub fn get_installation(&self) -> topic::Installation {
        self.model().installation()
    }

    /// The `maps` topic's current value.
    pub fn get_maps(&self) -> topic::Maps {
        self.shared.maps_topic(&self.model())
    }

    /// Every map, as in the `maps` topic.
    pub fn list_maps(&self) -> Vec<MapEntry> {
        self.get_maps().maps
    }

    /// The `active_map_view` topic's current value.
    pub async fn get_active_map_view(&self) -> Result<topic::ActiveMapView, CommandError> {
        let active = self.model().active;
        Ok(self.shared.view(active).await?)
    }

    /// Creates a map named `name` and makes it the active map.
    pub async fn create_map(&self, name: String) -> Result<UiMapId, CommandError> {
        let name = MapName::new(name)?;
        let _adding = self.adding_or_leaving.lock().await;
        // A character starts switched on only if it is on in no other map,
        // so none becomes a shared character unasked.
        let others = self.shared.installation.members();
        let switched_on: Vec<u64> = self
            .shared
            .characters
            .list()
            .iter()
            .map(|c| c.id)
            .filter(|&c| !others.iter().any(|m| m.is_switched_on(c)))
            .collect();
        let member = self
            .shared
            .installation
            .create_map_for(name.clone(), &switched_on)
            .await?;
        Ok(self.created(&member, &name).await)
    }

    /// Creates a gated map named `name` (ADR 0014) whose access policy is
    /// `policy`, and makes it the active map. No character is switched on
    /// for it: each one is checked against the policy first. A
    /// [`Notice::GatedMapCreated`] says so.
    pub async fn create_gated_map(
        &self,
        name: String,
        policy: PolicyIds,
    ) -> Result<UiMapId, CommandError> {
        let name = MapName::new(name)?;
        let policy = gate::access_policy(policy)?;
        let _adding = self.adding_or_leaving.lock().await;
        let member = self
            .shared
            .installation
            .create_gated_map_for(name.clone(), policy, &[])
            .await?;
        let id = self.created(&member, &name).await;
        self.check_gate_characters(&member, &self.character_ids())
            .await;
        self.sink().emit(&Notice::GatedMapCreated {
            map_id: id.clone(),
            name: name.to_string(),
        });
        Ok(id)
    }

    /// Shows the map `member` just created as the active map.
    async fn created(&self, member: &Member, name: &MapName) -> UiMapId {
        let id = member.map_id();
        // What the topics show of a map that hasn't been read is empty.
        let _ = self.watch(member).await;
        {
            let mut model = self.model();
            model.names.insert(id, name.to_string());
            model.set_active(Some(id));
            self.shared.changed(&model, Change::MapAddedOrLeft);
        }
        self.remember_active_or_say("the new map").await;
        id.into()
    }

    /// Makes `map_id` the active map at once, then remembers it across
    /// restarts: the disk can take seconds, and nothing may go to the
    /// previous map meanwhile (#638).
    pub async fn set_active_map(&self, map_id: UiMapId) -> Result<(), CommandError> {
        let id = map_id.as_str().parse()?;
        {
            let mut model = self.model();
            // A map that is being left is still listed, but has no member.
            let has_member = self.shared.installation.member(id).is_some();
            if !model.names.contains_key(&id) || !has_member {
                return Err(unknown_map(&map_id));
            }
            model.set_active(Some(id));
            self.shared.changed(&model, Change::ActiveMap);
        }
        self.remember_active_or_say("the map you switched to").await;
        Ok(())
    }

    /// Test fixture: holds up every later save of the settings, as a slow disk
    /// does, until what it returns is dropped. Built only with the `fixtures`
    /// feature.
    #[cfg(feature = "fixtures")]
    pub async fn hold_saves(&self) -> std::sync::mpsc::Sender<()> {
        let (release, released) = std::sync::mpsc::channel();
        let (begin, begun) = oneshot::channel();
        let shared = self.shared.clone();
        tokio::spawn(async move {
            // The save that others wait for. It changes nothing itself.
            let held = shared.installation.update_settings(move |_| {
                let _ = begin.send(());
                let _ = released.recv();
            });
            let _ = held.await;
        });
        begun.await.expect("the save to begin");
        release
    }

    /// Test fixture: holds up everything that needs the files of the map
    /// `map_id`, as a slow disk does, until what it returns is dropped. Built
    /// only with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn stall_map_files(&self, map_id: &UiMapId) -> std::sync::mpsc::Sender<()> {
        let member = self.member(map_id).expect("a map of this installation");
        member.stall_files().await
    }

    /// Renames the map `map_id`. Any member can, except in a map with an
    /// owner key: there it is refused unless this member is the owner or a
    /// manager (ADR 0018).
    pub async fn rename_map(&self, map_id: UiMapId, name: String) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let name = MapName::new(name)?;
        member.rename(name.clone()).await?;
        let mut model = self.model();
        model.names.insert(member.map_id(), name.to_string());
        self.shared.changed(&model, Change::Renamed);
        Ok(())
    }

    /// Turns the EVE-Scout import on or off for every member of `map_id`
    /// (spec #131 §9). Turning it off retires every import on the map in
    /// the same edit; turning it on again restores them on the next good
    /// fetch. Any member can flip it.
    pub async fn set_eve_scout_import(
        &self,
        map_id: UiMapId,
        on: bool,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member
            .set_eve_scout_import(on, timestamp(SystemTime::now()))
            .await?;
        Ok(())
    }

    /// Up to 20 solar systems whose name starts with `query`, ignoring case.
    pub fn search_systems(&self, query: String) -> Vec<SystemHit> {
        map_view::search(&query)
    }

    /// Solar systems that a wormhole signature in `system` can lead to
    /// ("Leads to"), never `system` itself and never an Abyssal system:
    /// first, as quick picks, its neighbours in map `map_id` whose
    /// connection's end in `system` is still open (all of them for an empty
    /// `query`), then up to 20 others whose name starts with `query`.
    pub async fn search_leads_to(
        &self,
        map_id: UiMapId,
        system: u32,
        query: String,
    ) -> Result<Vec<SystemHit>, CommandError> {
        let state = self.member(&map_id)?.state().await?;
        Ok(map_view::search_leads_to(&state, SystemId(system), &query))
    }

    /// The hole types the hole type field at `end` of map `map_id`
    /// suggests for `prefix` (#311): the end's possible hole types first,
    /// worked out as if no type were entered on it, statics flagged, then
    /// every other known type whose code starts with `prefix`, in code
    /// order. Nothing for a blank `prefix`, or an end no longer on the map.
    pub async fn search_hole_types(
        &self,
        map_id: UiMapId,
        end: HoleTypeEnd,
        prefix: String,
    ) -> Result<Vec<PossibleHoleType>, CommandError> {
        let end = match end {
            HoleTypeEnd::Connection {
                connection,
                system_id,
            } => map_view::WormholeEnd::Connection {
                id: args::connection_id(&connection)?,
                system: args::known_system(system_id)?,
            },
            HoleTypeEnd::Unknown { system_id, sig_id } => {
                map_view::WormholeEnd::Unknown(args::signature_key(system_id, &sig_id)?)
            }
        };
        let state = self.member(&map_id)?.state().await?;
        Ok(map_view::search_hole_types(&state, &end, &prefix))
    }

    /// Stops every map, saving each one. Commands fail with
    /// [`ErrorKind::ShutDown`] afterwards.
    pub async fn shutdown(&self) {
        self.stop_tasks();
        if let Err(e) = self.shared.installation.shutdown().await {
            eprintln!("{e}; their changes are applied again on the next start");
        }
    }

    /// Saves which map is active: the one that is when it is written, not
    /// when this is called. So once every change to the active map is followed
    /// by this, the last one written is the active map, in whatever order
    /// they are.
    async fn remember_active(&self) -> Result<(), CommandError> {
        let shared = self.shared.clone();
        self.shared
            .installation
            .update_settings(move |s| s.active_map = shared.model().active)
            .await?;
        Ok(())
    }

    /// [`remember_active`](Self::remember_active) for a map that is shown,
    /// whether or not this works. `which` map that is, for the notice that it
    /// didn't.
    async fn remember_active_or_say(&self, which: &str) {
        if let Err(e) = self.remember_active().await {
            self.sink().emit(&Notice::BackgroundFailure {
                message: format!("{which} couldn't be remembered as active: {e}"),
            });
        }
    }

    fn known_map(&self, map_id: &UiMapId) -> Result<MapId, CommandError> {
        let id = map_id.as_str().parse()?;
        if self.model().names.contains_key(&id) {
            Ok(id)
        } else {
            Err(unknown_map(map_id))
        }
    }

    fn member(&self, map_id: &UiMapId) -> Result<Member, CommandError> {
        let id = self.known_map(map_id)?;
        self.shared
            .installation
            .member(id)
            .ok_or_else(|| unknown_map(map_id))
    }

    /// Follows `member`'s status stream until the map is left or the shell
    /// stops. What it returns is done once the map has been read.
    fn watch(&self, member: &Member) -> oneshot::Receiver<()> {
        let (task, read) = watch(self.shared.clone(), member.clone());
        if let Some(old) = self.watchers().insert(member.map_id(), task) {
            old.abort();
        }
        read
    }

    fn watchers(&self) -> MutexGuard<'_, BTreeMap<MapId, JoinHandle<()>>> {
        self.watchers.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn model(&self) -> MutexGuard<'_, Model> {
        self.shared.model()
    }

    fn tasks(&self) -> MutexGuard<'_, Vec<JoinHandle<()>>> {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stop_tasks(&self) {
        self.clipboard_waker().take();
        for task in self.tasks().drain(..) {
            task.abort();
        }
        for (_, task) in std::mem::take(&mut *self.watchers()) {
            task.abort();
        }
    }
}

impl<S> Drop for Shell<S> {
    fn drop(&mut self) {
        let tasks = self.tasks.get_mut().unwrap_or_else(|e| e.into_inner());
        for task in tasks.drain(..) {
            task.abort();
        }
        let watchers = self.watchers.get_mut().unwrap_or_else(|e| e.into_inner());
        for (_, task) in std::mem::take(watchers) {
            task.abort();
        }
    }
}

impl<S: Sink> Shared<S> {
    fn model(&self) -> MutexGuard<'_, Model> {
        self.model.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Never held while taking the model's lock.
    fn esi_names(&self) -> MutexGuard<'_, names::EsiNames> {
        self.esi_names.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn active_member(&self, model: &Model) -> Option<Member> {
        self.installation.member(model.active?)
    }

    /// `model`'s active map as last read; `None` until it has arrived.
    fn active_map<'m>(&self, model: &'m Model) -> Option<(Member, &'m MapState)> {
        let state = model.maps.get(&model.active?)?;
        Some((self.active_member(model)?, state))
    }

    /// The view of map `active`, read now.
    async fn view(
        &self,
        active: Option<MapId>,
    ) -> Result<topic::ActiveMapView, polarized_runtime::MemberError> {
        let Some(member) = active.and_then(|id| self.installation.member(id)) else {
            return Ok(topic::ActiveMapView { map: None });
        };
        if self.model().waiting.contains(&member.map_id()) {
            // Nothing to show or edit until the document arrives.
            return Ok(topic::ActiveMapView { map: None });
        }
        let id = member.map_id();
        // Before the map: a change in between then wakes the view again.
        let homes_shown = HomesShown::of(&member);
        let state = member.state().await?;
        let mut model = self.model();
        self.wakes.view_came();
        // A change to its system's signatures withdraws an offer.
        model.offers.retain(|(map, system), offer| {
            *map != id || offer.signatures == paste::signatures_of(&state, *system)
        });
        let offers = model
            .offers
            .iter()
            .filter(|((map, _), _)| *map == id)
            .map(|((_, system), offer)| {
                let shown = topic::RemovalOffer {
                    id: offer.id,
                    sig_ids: offer.sig_ids.iter().map(SigId::to_string).collect(),
                };
                (*system, shown)
            })
            .collect();
        // From the map as just read, so that a system and who is in it are
        // always in the same push.
        let selected = model.selected(&member, Some(&state));
        let followed = self.followed_character(&model, &member, Some(&state));
        let present = self.present(&model, &member, Some(&state));
        let (mut view, without_presence) =
            map_view::build(id, &state, selected, followed, &offers, &present);
        view.picks = model.picks;
        view.may_edit_homes = homes_shown.may_edit;
        model.homes_shown = Some((id, homes_shown));
        if let Some(pending) = model.removals.get(&id) {
            match pending.preview(&state) {
                Ok(preview) => view.removal = Some(preview),
                // Its connection is gone, such as removed by another member.
                Err(_) => {
                    model.removals.remove(&id);
                }
            }
        }
        view.prompts = prompts::current(&mut model, id, &state);
        model.presence_cards = Some(PresenceCards::new(id, state, without_presence, &present));
        Ok(topic::ActiveMapView { map: Some(view) })
    }

    /// Pushes the active map's view, unless the active map changed while it
    /// was being read (a newer push follows then).
    async fn push_view(&self) {
        let active = self.model().active;
        let view = self.view(active).await;
        if !matches!(view, Ok(topic::ActiveMapView { map: Some(_) })) {
            self.wakes.view_came();
        }
        let Ok(view) = view else {
            return;
        };
        let model = self.model();
        if model.active == active {
            self.sink.emit(&view);
        }
    }

    /// Map `member`'s document changed: reads it again.
    async fn map_changed(&self, member: &Member) {
        let _rereading = self.rereading.lock().await;
        let Ok(state) = member.state().await else {
            return;
        };
        let id = member.map_id();
        let mut model = self.model();
        let name = state.meta.name.to_string();
        let reread = Reread {
            parts: model.keep_map(id, state),
            arrived: model.waiting.remove(&id),
            renamed: model.names.get(&id) != Some(&name),
        };
        model.names.insert(id, name);
        self.changed(&model, Change::Document(id, reread));
    }

    /// `member`'s signed snapshots changed, and with them the homes may
    /// have, which the document needn't say (ADR 0018): keeps them. With them
    /// go the map-wide destinations, as an edit to the homes clears theirs in
    /// the same step (spec #614, D6), and this may be read before
    /// [`map_changed`](Self::map_changed) hears of it.
    async fn signed_homes_changed(&self, member: &Member) {
        let _rereading = self.rereading.lock().await;
        let Ok(state) = member.state().await else {
            return;
        };
        let id = member.map_id();
        let mut model = self.model();
        // Nothing more: what else is new is for `map_changed` to find.
        if let Some(kept) = model.maps.get_mut(&id)
            && kept.homes != state.homes
        {
            kept.homes = state.homes;
            kept.map_destinations = state.map_destinations;
            self.changed(&model, Change::SignedHomes(id));
        }
    }
}

/// Pushes `active_map_view` whenever it may have changed. The first change
/// is pushed at once; changes in the `window` after a push are combined into
/// one push at its end.
async fn push_views<S: Sink>(shared: Arc<Shared<S>>, window: Duration) {
    loop {
        shared.wakes.view_changed().await;
        shared.push_view().await;
        // A change during the sleep leaves a permit, so the next
        // `view_changed()` returns at once.
        tokio::time::sleep(window).await;
    }
}

/// Follows `member`'s status stream until it closes, its peers' presence
/// for the `presence` topic and its kills for the `kills` topic. It reads the
/// map first: the receiver is done once it has.
fn watch<S: Sink>(
    shared: Arc<Shared<S>>,
    member: Member,
) -> (JoinHandle<()>, oneshot::Receiver<()>) {
    let mut status = member.status();
    let mut presence = member.presence();
    let mut kills = member.kills();
    let id = member.map_id();
    let switched = Change::Characters { map: Some(id) };
    let (tell_read, read) = oneshot::channel();
    let task = tokio::spawn(async move {
        // The member adds its own characters to the roster as soon as it runs,
        // perhaps before its status was watched.
        let rereading = shared.rereading.lock().await;
        if let Ok(state) = member.state().await {
            let mut model = shared.model();
            if model.keep_map(id, state).roster {
                shared.changed(&model, Change::Roster);
            }
        }
        drop(rereading);
        let _ = tell_read.send(());
        let mut presence_open = true;
        let mut kills_open = true;
        loop {
            let received = tokio::select! {
                received = status.recv() => received,
                changed = presence.changed(), if presence_open => {
                    match changed {
                        // The pusher compares with what it last pushed.
                        Ok(()) => shared.peer_presence_changed(&member),
                        Err(_) => presence_open = false,
                    }
                    continue;
                }
                changed = kills.changed(), if kills_open => {
                    match changed {
                        Ok(()) => shared.changed(&shared.model(), Change::Kills(id)),
                        Err(_) => kills_open = false,
                    }
                    continue;
                }
            };
            match received {
                Ok(Status::Changed { .. }) => shared.map_changed(&member).await,
                Ok(status @ Status::CharacterSwitchedOff { .. }) => {
                    shared.changed(&shared.model(), switched);
                    shared.gate_status(&member, &status);
                }
                Ok(
                    status @ (Status::PeerDropped { .. }
                    | Status::CharacterNotSwitchedOff { .. }
                    | Status::EsiUnreachableInGrace { .. }),
                ) => {
                    shared.gate_status(&member, &status);
                    shared.changed(&shared.model(), Change::Peers(id));
                }
                // Anything may have been missed, a character switched off
                // included.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    shared.map_changed(&member).await;
                    shared.changed(&shared.model(), switched);
                }
                Ok(Status::RolesChanged) => {
                    shared.signed_homes_changed(&member).await;
                    shared.changed(&shared.model(), Change::Roles(id));
                }
                Ok(_) => shared.changed(&shared.model(), Change::Peers(id)),
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });
    (task, read)
}

/// The current time, as the map stores it.
fn now() -> Timestamp {
    timestamp(SystemTime::now())
}

/// `at`, as the map stores it.
fn timestamp(at: SystemTime) -> Timestamp {
    let millis = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    Timestamp(i64::try_from(millis).unwrap_or(i64::MAX))
}

fn unknown_map(map_id: &UiMapId) -> CommandError {
    CommandError::new(
        ErrorKind::UnknownMap,
        format!("this installation isn't in map {}", map_id.as_str()),
    )
}
