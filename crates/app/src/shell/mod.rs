//! The app's Rust side without Tauri: the installation, the UI model built
//! from it, the commands, and the topic pushes they cause.
//!
//! This module holds the shell itself, the maps and the active map view.
//! The rest is split by concern: map edits (`edits`), the selected system,
//! scanner pastes and the clipboard (`paste`), cascade removals and their
//! preview (`removal`), characters, their logins and
//! switches (`characters`), gated maps' policy picker and invite preview
//! (`gate`), names from ESI for the Network menu (`names`), ESI polling and the `presence` topic
//! (`presence`), EVE-Scout's feed (`eve_scout`), signature prompts (`prompts`), and sharing maps: Tor status, invites, joining, leaving and
//! peers (`sharing`).

mod acl;
mod characters;
mod edits;
mod eve_scout;
mod gate;
mod names;
mod ownership;
mod paste;
mod presence;
mod prompts;
mod recheck;
mod removal;
mod sharing;
mod undo;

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
    /// How often gated maps re-check their characters and their peers'.
    /// [`RecheckTiming::Standard`] unless given; only the end-to-end tests
    /// shorten it.
    pub recheck: RecheckTiming,
    /// Where EVE-Scout's feed is. The real one unless given; it is only
    /// fetched once [`Shell::start_polling`] runs, or a test polls it.
    pub eve_scout: EveScoutConfig,
}

impl Default for OpenOptions {
    fn default() -> Self {
        Self {
            network: Network::offline(),
            combine_window: COMBINE_WINDOW,
            recheck: RecheckTiming::Standard,
            eve_scout: EveScoutConfig::eve_scout(),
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
use polarized_eve_scout::{EveScoutConfig, Feed};
use polarized_gate::EsiAffiliations;
use polarized_gate::EsiGate;
use polarized_runtime::{
    Character, ConnectionChoice, EditError, Installation, LedTo, MapId, MapName, MapState, Member,
    MemberError, OffReason, OpenError, RecheckTiming, SigId, Signature, Status, SwitchError,
    SystemId, Timestamp, looks_like_scanner_paste,
};
use polarized_sde::Sde;
use serde::Serialize;
use tokio::sync::{Notify, broadcast};
use tokio::task::JoinHandle;

use crate::args;
use crate::clipboard::{CLIPBOARD_POLL, Clipboard, Seen};
use crate::error::{CommandError, ErrorKind};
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

/// The `presence` topic is pushed at most this often (ADR 0008).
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
    /// Held while the active map is being changed, so the order settings are
    /// written in is the order the model changes in.
    switching: tokio::sync::Mutex<()>,
    /// The view, presence and Tor status pushers.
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
    /// EVE-Scout's feed: one for the installation, whatever its maps.
    eve_scout: Feed,
    /// What retiring imports needs to remember locally (see [`eve_scout`]).
    retiring: Mutex<eve_scout::Retiring>,
    /// When other members' fetches of the feed were first seen here (see
    /// [`eve_scout`]).
    peer_fetches: Mutex<eve_scout::PeerFetches>,
    /// The user has confirmed that characters may be switched on in more
    /// than one map (shared characters).
    sharing_confirmed: AtomicBool,
    sink: S,
    /// What the topics are built from. Pushes happen while it is locked, so
    /// they reach the sink in the order the model changed.
    model: Mutex<Model>,
    /// Wakes the view pusher: the active map or its contents changed.
    view_changed: Notify,
    /// The clipboard text last read or pasted.
    clipboard_seen: Mutex<Seen>,
    /// Wakes the presence pusher: the `presence` topic may have changed.
    presence_changed: Notify,
    /// Names from ESI that topics show (see [`names`]).
    esi_names: Mutex<names::EsiNames>,
    /// Wakes the name resolver: a topic is waiting for names.
    names_wanted: Notify,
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
    /// Each map's selected system, where it was picked by hand: where
    /// scanner pastes go. A map that isn't here follows its characters (see
    /// [`Shared::followed`]). A UI idea, not part of the map, so it
    /// isn't saved.
    selected: BTreeMap<MapId, Selection>,
    /// How many selections have been made by hand, in any map. See
    /// [`topic::MapView::picks`].
    picks: u32,
    /// What each of our characters was last seen doing, from ESI.
    heard: BTreeMap<u64, Heard>,
    /// When each character last jumped, as a count of jumps seen: higher is
    /// more recent.
    last_jump: BTreeMap<u64, u64>,
    jumps_seen: u64,
    /// Each map as last read, for its roster (ADR 0017) and to tell what a
    /// change to it changed.
    maps: BTreeMap<MapId, MapState>,
    /// When each character was last seen online in each map, ours or a
    /// peer's. In memory only: it never goes in the map (ADR 0017).
    last_seen: BTreeMap<(MapId, u64), Timestamp>,
    /// The `presence` topic as last pushed.
    pushed_presence: Option<topic::Presence>,
    /// The dead ends of the view last built, to tell when presence changes
    /// which of them have cards of their own (#400).
    folding: Option<Folding>,
    /// Signatures a paste didn't contain, offered for removal, by map and
    /// system.
    offers: BTreeMap<(MapId, SystemId), Offer>,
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
    /// The characters known to hold a gate login.
    gate_logins: BTreeSet<u64>,
}

/// A map view's dead ends (spec #131 §12.3), as it was built.
#[derive(Debug)]
struct Folding {
    map: MapId,
    /// Each dead end, grouped or not.
    dead_ends: BTreeSet<SystemId>,
    /// The dead ends kept out of their group by an online character.
    unfolded: BTreeSet<SystemId>,
}

impl Folding {
    fn new(map: MapId, dead_ends: BTreeSet<SystemId>, present: &BTreeSet<SystemId>) -> Self {
        let unfolded = dead_ends.intersection(present).copied().collect();
        Self {
            map,
            dead_ends,
            unfolded,
        }
    }

    /// Whether the view of the active map `active` keeps other dead ends
    /// out of their groups than online characters in `present` do now.
    fn is_outdated(&self, active: Option<MapId>, present: &BTreeSet<SystemId>) -> bool {
        active == Some(self.map) && !self.dead_ends.intersection(present).eq(&self.unfolded)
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
#[derive(Debug)]
struct Heard {
    presence: polarized_esi::Presence,
    at: SystemTime,
}

/// An offer to remove the signatures a scan didn't contain. It lasts until
/// the system's signatures change.
#[derive(Debug)]
struct Offer {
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
            selected,
            picks: _,
            heard: _,
            last_jump: _,
            jumps_seen: _,
            maps,
            last_seen,
            pushed_presence: _,
            folding,
            offers,
            removals,
            prompts,
            undo,
            undo_tokens: _,
            gate_checks,
            gate_logins: _,
        } = self;
        names.remove(&id);
        waiting.remove(&id);
        selected.remove(&id);
        maps.remove(&id);
        last_seen.retain(|(map, _), _| *map != id);
        folding.take_if(|folding| folding.map == id);
        offers.retain(|(map, _), _| *map != id);
        removals.remove(&id);
        prompts.remove(&id);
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
            recheck,
            eve_scout,
        } = options;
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
            eve_scout: Feed::new(eve_scout, Sde::embedded()),
            retiring: Mutex::default(),
            peer_fetches: Mutex::default(),
            sharing_confirmed,
            sink,
            model: Mutex::new(model),
            view_changed: Notify::new(),
            clipboard_seen: Mutex::default(),
            presence_changed: Notify::new(),
            esi_names: Mutex::default(),
            names_wanted: Notify::new(),
        });
        {
            let mut model = shared.model();
            model.pushed_presence = Some(shared.presence_topic(&model));
        }
        let tasks = vec![
            tokio::spawn(push_views(shared.clone(), combine_window)),
            tokio::spawn(presence::push_presence(shared.clone())),
            tokio::spawn(sharing::push_tor(shared.clone(), network.tor)),
            tokio::spawn(characters::push_login_phase(shared.clone())),
            tokio::spawn(characters::forget_revoked_gate_logins(shared.clone())),
            tokio::spawn(names::resolve_names(shared.clone())),
        ];
        let watchers = members
            .into_iter()
            .map(|m| (m.map_id(), watch(shared.clone(), m)))
            .collect();
        Ok(Self {
            shared,
            switching: tokio::sync::Mutex::new(()),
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
        let _switching = self.switching.lock().await;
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
        let _switching = self.switching.lock().await;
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
        self.watch(member);
        if let Err(e) = self.remember_active(id).await {
            // The map exists and is shown; only remembering it failed.
            self.sink().emit(&Notice::BackgroundFailure {
                message: format!("the new map couldn't be remembered as active: {e}"),
            });
        }
        {
            let mut model = self.model();
            model.names.insert(id, name.to_string());
            model.set_active(Some(id));
            self.push_installation(&model);
            self.push_maps(&model);
            self.shared.push_characters(&model);
        }
        self.shared.view_changed.notify_one();
        self.shared.presence_may_have_changed();
        id.into()
    }

    /// Makes `map_id` the active map and remembers it across restarts.
    pub async fn set_active_map(&self, map_id: UiMapId) -> Result<(), CommandError> {
        let id = self.known_map(&map_id)?;
        let _switching = self.switching.lock().await;
        self.remember_active(id).await?;
        let mut model = self.model();
        if !model.names.contains_key(&id) {
            return Err(unknown_map(&map_id));
        }
        model.set_active(Some(id));
        self.push_installation(&model);
        self.push_maps(&model);
        self.shared.view_changed.notify_one();
        // What is shared with peers doesn't change, only what is shown.
        self.shared.presence_changed.notify_one();
        Ok(())
    }

    /// Renames the map `map_id`. Any member can rename a map.
    pub async fn rename_map(&self, map_id: UiMapId, name: String) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let name = MapName::new(name)?;
        member.rename(name.clone()).await?;
        let mut model = self.model();
        model.names.insert(member.map_id(), name.to_string());
        self.push_maps(&model);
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

    async fn remember_active(&self, id: MapId) -> Result<(), CommandError> {
        self.shared
            .installation
            .update_settings(move |s| s.active_map = Some(id))
            .await?;
        Ok(())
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

    fn push_installation(&self, model: &Model) {
        self.sink().emit(&model.installation());
    }

    /// Pushes the `maps` topic, and with it the active map's peers, since
    /// both change with the active map.
    fn push_maps(&self, model: &Model) {
        self.sink().emit(&self.shared.maps_topic(model));
        self.sink().emit(&self.shared.peers_topic(model));
    }

    /// Follows `member`'s status stream until the map is left or the shell
    /// stops.
    fn watch(&self, member: &Member) {
        let task = watch(self.shared.clone(), member.clone());
        if let Some(old) = self.watchers().insert(member.map_id(), task) {
            old.abort();
        }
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
        let state = member.state().await?;
        let mut model = self.model();
        // An offer lasts until its system's signatures change.
        model.offers.retain(|(map, system), offer| {
            *map != id || offer.signatures == paste::signatures_of(&state, *system)
        });
        let offers = model
            .offers
            .iter()
            .filter(|((map, _), _)| *map == id)
            .map(|((_, system), offer)| (*system, offer.sig_ids.clone()))
            .collect();
        let selected = self.selected(&model, &member);
        let followed = self.followed_character(&model, &member);
        let present = presence::present(&self.presence_characters(&model, &member));
        let (mut view, dead_ends) =
            map_view::build(id, &state, selected, followed, &offers, &present);
        model.folding = Some(Folding::new(id, dead_ends, &present));
        view.picks = model.picks;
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
        Ok(topic::ActiveMapView { map: Some(view) })
    }

    /// Pushes the active map's view, unless the active map changed while it
    /// was being read (a newer push follows then).
    async fn push_view(&self) {
        let active = self.model().active;
        let Ok(view) = self.view(active).await else {
            return;
        };
        let model = self.model();
        if model.active == active {
            self.sink.emit(&view);
        }
    }

    /// Map `member` changed: refresh its name and, if it is the active map,
    /// its view.
    async fn map_changed(&self, member: &Member) {
        let Ok(state) = member.state().await else {
            return;
        };
        let id = member.map_id();
        let mut model = self.model();
        let name = state.meta.name.to_string();
        let roster_was = model.maps.get(&id).map(|m| m.roster.clone());
        let new_roster = roster_was.as_ref() != Some(&state.roster);
        let only_roster = self.keep_map(&mut model, id, state);
        // The Network menu names the owner and managers by their
        // characters on the roster (ADR 0018), and the owner's controls
        // name members the same way.
        if new_roster && model.active == Some(id) && member.owner_key().is_some() {
            self.sink.emit(&self.peers_topic(&model));
        }
        let arrived = model.waiting.remove(&id);
        if arrived || model.names.get(&id) != Some(&name) {
            model.names.insert(id, name);
            self.sink.emit(&self.maps_topic(&model));
            if arrived {
                // Its characters' switches are listed under its name.
                self.push_characters(&model);
            }
        }
        // The view doesn't show the roster, and the UI lays the map out on
        // every push of it.
        if model.active == Some(id) && (arrived || !only_roster) {
            self.view_changed.notify_one();
        }
    }

    /// Map `id` was read as `state`: keeps it, and wakes the `presence`
    /// pusher if its roster is new. Returns whether the roster
    /// is all that changed.
    fn keep_map(&self, model: &mut Model, id: MapId, state: MapState) -> bool {
        let Some(was) = model.maps.get_mut(&id) else {
            model.maps.insert(id, state);
            self.presence_changed.notify_one();
            return false;
        };
        let roster_was = std::mem::replace(&mut was.roster, state.roster.clone());
        let new_roster = roster_was != state.roster;
        let only_roster = new_roster && *was == state;
        *was = state;
        if new_roster {
            self.presence_changed.notify_one();
        }
        only_roster
    }
}

/// Pushes `active_map_view` whenever it may have changed. The first change
/// is pushed at once; changes in the `window` after a push are combined into
/// one push at its end.
async fn push_views<S: Sink>(shared: Arc<Shared<S>>, window: Duration) {
    loop {
        shared.view_changed.notified().await;
        shared.push_view().await;
        // A change during the sleep leaves a permit, so the next
        // `notified()` returns at once.
        tokio::time::sleep(window).await;
    }
}

/// Follows `member`'s status stream until it closes, and its peers'
/// presence for the `presence` topic.
fn watch<S: Sink>(shared: Arc<Shared<S>>, member: Member) -> JoinHandle<()> {
    let mut status = member.status();
    let mut presence = member.presence();
    tokio::spawn(async move {
        // The member adds its own characters to the roster as soon as it runs,
        // perhaps before its status was watched.
        if let Ok(state) = member.state().await {
            shared.keep_map(&mut shared.model(), member.map_id(), state);
        }
        let mut presence_open = true;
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
            };
            match received {
                Ok(Status::Changed { .. }) => shared.map_changed(&member).await,
                Ok(status @ Status::CharacterSwitchedOff { .. }) => {
                    shared.switches_changed(&member);
                    shared.gate_status(&member, &status);
                }
                Ok(
                    status @ (Status::PeerDropped { .. }
                    | Status::CharacterNotSwitchedOff { .. }
                    | Status::EsiUnreachableInGrace { .. }),
                ) => {
                    shared.gate_status(&member, &status);
                    shared.peers_changed(&member);
                }
                // Anything may have been missed, a character switched off
                // included.
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    shared.map_changed(&member).await;
                    shared.switches_changed(&member);
                }
                Ok(_) => shared.peers_changed(&member),
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    })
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
