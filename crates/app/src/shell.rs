//! The app's Rust side without Tauri: the installation, the UI model built
//! from it, the commands, and the topic pushes they cause.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_esi::{
    Browser, CharacterStatus, Characters, EsiConfig, Keychain, OsKeychain, Poller, SsoConfig,
    SystemBrowser,
};
use polarized_runtime::{
    Character, ConnectionId, DEFAULT_EOL_THRESHOLD, EditError, Installation, MapName, MapState,
    Member, MemberError, OpenError, SigId, Signature, Status, SystemId, Timestamp, Wormhole,
    looks_like_scanner_paste,
};
use polarized_sde::Sde;
use serde::Serialize;
use tokio::sync::{Notify, broadcast};
use tokio::task::JoinHandle;

use crate::clipboard::{CLIPBOARD_POLL, Clipboard, Seen};
use crate::error::{CommandError, ErrorKind};
use crate::map_view;
use crate::topic::{
    self, CharacterEntry, CharacterId, MapEntry, MapId, MapSwitch, Notice, PresenceEntry,
    SwitchOutcome, SystemHit, UtcMillis,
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

/// The EOL threshold unless the user changes it: 4 h.
const DEFAULT_EOL_THRESHOLD_MINUTES: u32 = (DEFAULT_EOL_THRESHOLD.as_secs() / 60) as u32;

/// The longest EOL threshold the user can set: 24 h.
pub const MAX_EOL_THRESHOLD_MINUTES: u32 = 24 * 60;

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
    /// The view pusher and one status watcher per map.
    tasks: Mutex<Vec<JoinHandle<()>>>,
    /// Wakes the clipboard thread to read now; dropping it stops the thread.
    clipboard: Mutex<Option<std::sync::mpsc::Sender<()>>>,
}

/// What the background tasks share with the commands.
struct Shared<S> {
    installation: Installation,
    characters: Characters,
    poller: Poller,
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
}

#[derive(Debug, Default)]
struct Model {
    names: BTreeMap<polarized_runtime::MapId, String>,
    active: Option<polarized_runtime::MapId>,
    /// The installation's EOL threshold, in minutes.
    eol_threshold_minutes: u32,
    /// Each map's selected system, where it was picked by hand: where
    /// scanner pastes go. A map that isn't here follows its characters (see
    /// [`Shared::followed_system`]). A UI idea, not part of the map, so it
    /// isn't saved.
    selected: BTreeMap<polarized_runtime::MapId, Selection>,
    /// What each of our characters was last seen doing, from ESI.
    heard: BTreeMap<u64, Heard>,
    /// When each character last jumped, as a count of jumps seen: higher is
    /// more recent.
    last_jump: BTreeMap<u64, u64>,
    jumps_seen: u64,
    /// The `presence` topic as last pushed.
    pushed_presence: Option<topic::Presence>,
    /// Signatures a paste didn't contain, offered for removal, by map and
    /// system.
    offers: BTreeMap<(polarized_runtime::MapId, SystemId), Offer>,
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

/// The signatures of `system` in `state`, ordered by sig ID.
fn signatures_of(state: &MapState, system: SystemId) -> Vec<Signature> {
    state
        .signatures
        .values()
        .filter(|s| s.system_id == system)
        .cloned()
        .collect()
}

impl Model {
    fn installation(&self) -> topic::Installation {
        topic::Installation {
            active_map: self.active.map(MapId::from),
            eol_threshold_minutes: self.eol_threshold_minutes,
        }
    }

    fn maps(&self) -> topic::Maps {
        let maps = self
            .in_order()
            .into_iter()
            .map(|(id, name)| MapEntry {
                map_id: id.into(),
                name: name.to_owned(),
                active: self.active == Some(id),
            })
            .collect();
        topic::Maps { maps }
    }

    /// Every map's ID and name, in the map switcher's order: by name,
    /// ignoring case.
    fn in_order(&self) -> Vec<(polarized_runtime::MapId, &str)> {
        let mut maps: Vec<_> = self.names.iter().map(|(id, n)| (*id, n.as_str())).collect();
        maps.sort_by_key(|(id, name)| (name.to_lowercase(), *name, id.to_string()));
        maps
    }

    fn first_map(&self) -> Option<polarized_runtime::MapId> {
        self.in_order().first().map(|(id, _)| *id)
    }
}

impl<S: Sink> Shell<S> {
    /// Opens the installation in `data_dir` and works out the active map: the
    /// one remembered in the settings if it still exists, otherwise the first
    /// in the switcher. Characters are listed as `Ok` until
    /// [`check_characters`](Self::check_characters) runs.
    pub async fn open(
        data_dir: impl Into<PathBuf>,
        sink: S,
        login: Login,
    ) -> Result<Self, OpenError> {
        Self::open_with_window(data_dir, sink, login, COMBINE_WINDOW).await
    }

    /// [`Shell::open`] with `active_map_view` changes combined over `window`
    /// instead of [`COMBINE_WINDOW`], for tests that can't rely on timing.
    pub async fn open_with_window(
        data_dir: impl Into<PathBuf>,
        sink: S,
        login: Login,
        window: Duration,
    ) -> Result<Self, OpenError> {
        let installation = Installation::open(data_dir).await?;
        let characters = Characters::new(
            login.config,
            login.keychain,
            login.browser,
            installation
                .characters()
                .into_iter()
                .map(|c| (c.id, c.name)),
        );
        let mut model = Model {
            eol_threshold_minutes: installation
                .settings()
                .eol_threshold_minutes
                .unwrap_or(DEFAULT_EOL_THRESHOLD_MINUTES),
            ..Model::default()
        };
        let members = installation.members();
        for member in &members {
            match member.state().await {
                Ok(state) => {
                    model
                        .names
                        .insert(member.map_id(), state.meta.name.to_string());
                }
                Err(e) => sink.emit(&Notice::BackgroundFailure {
                    message: format!("map {} can't be read: {e}", member.map_id()),
                }),
            }
        }
        model.active = installation
            .settings()
            .active_map
            .filter(|id| model.names.contains_key(id))
            .or_else(|| model.first_map());
        let sharing_confirmed =
            AtomicBool::new(installation.settings().shared_characters_confirmed);
        let shared = Arc::new(Shared {
            installation,
            characters,
            poller: Poller::new(login.esi),
            sharing_confirmed,
            sink,
            model: Mutex::new(model),
            view_changed: Notify::new(),
            clipboard_seen: Mutex::default(),
            presence_changed: Notify::new(),
        });
        {
            let mut model = shared.model();
            model.pushed_presence = Some(shared.presence_topic(&model));
        }
        let mut tasks = vec![
            tokio::spawn(push_views(shared.clone(), window)),
            tokio::spawn(push_presence(shared.clone())),
        ];
        tasks.extend(members.into_iter().map(|m| watch(shared.clone(), m)));
        Ok(Self {
            shared,
            switching: tokio::sync::Mutex::new(()),
            tasks: Mutex::new(tasks),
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
        self.model().maps()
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
    pub async fn create_map(&self, name: String) -> Result<MapId, CommandError> {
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
        let id = member.map_id();
        self.tasks()
            .push(watch(self.shared.clone(), member.clone()));
        if let Err(e) = self.remember_active(id).await {
            // The map exists and is shown; only remembering it failed.
            self.sink().emit(&Notice::BackgroundFailure {
                message: format!("the new map couldn't be remembered as active: {e}"),
            });
        }
        {
            let mut model = self.model();
            model.names.insert(id, name.to_string());
            model.active = Some(id);
            self.push_installation(&model);
            self.push_maps(&model);
            self.shared.push_characters(&model);
        }
        self.shared.view_changed.notify_one();
        self.shared.presence_changed.notify_one();
        Ok(id.into())
    }

    /// Makes `map_id` the active map and remembers it across restarts.
    pub async fn set_active_map(&self, map_id: MapId) -> Result<(), CommandError> {
        let id = self.known_map(&map_id)?;
        let _switching = self.switching.lock().await;
        self.remember_active(id).await?;
        let mut model = self.model();
        if !model.names.contains_key(&id) {
            return Err(unknown_map(&map_id));
        }
        model.active = Some(id);
        self.push_installation(&model);
        self.push_maps(&model);
        self.shared.view_changed.notify_one();
        self.shared.presence_changed.notify_one();
        Ok(())
    }

    /// Renames the map `map_id`. Any member can rename a map.
    pub async fn rename_map(&self, map_id: MapId, name: String) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let name = MapName::new(name)?;
        member.rename(name.clone()).await?;
        let mut model = self.model();
        model.names.insert(member.map_id(), name.to_string());
        self.push_maps(&model);
        Ok(())
    }

    /// Adds `system` to the end of the map's home list, adding it to the map
    /// if needed.
    pub async fn add_home(&self, map_id: MapId, system: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = map_view::known_system(system)?;
        member.add_home(system, now()).await?;
        Ok(())
    }

    /// Takes `system` off the map's home list. The map's only home can't be
    /// removed.
    pub async fn remove_home(&self, map_id: MapId, system: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member
            .remove_home(map_view::known_system(system)?)
            .await?
            .map_err(|last| {
                CommandError::new(
                    ErrorKind::InvalidArgument,
                    format!(
                        "{} is the map's only home; add another home first",
                        map_view::system_name(last.0)
                    ),
                )
            })
    }

    /// Pins `system`, adding it to the map if needed.
    pub async fn pin_system(&self, map_id: MapId, system: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = map_view::known_system(system)?;
        member.pin_system(system, now()).await?;
        Ok(())
    }

    /// Unpins `system`. It leaves the view unless it is a home or connected.
    pub async fn unpin_system(&self, map_id: MapId, system: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member
            .set_pinned(map_view::known_system(system)?, false)
            .await?;
        Ok(())
    }

    /// Sets the label and notes of `system`, which must be on the map. Blank
    /// text clears them.
    pub async fn edit_system(
        &self,
        map_id: MapId,
        system: u32,
        label: Option<String>,
        notes: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let blank_to_none = |s: Option<String>| s.filter(|s| !s.trim().is_empty());
        member
            .set_label_and_notes(
                map_view::known_system(system)?,
                blank_to_none(label),
                blank_to_none(notes),
            )
            .await?;
        Ok(())
    }

    /// Connects systems `a` and `b`, adding either to the map if needed.
    pub async fn add_connection(&self, map_id: MapId, a: u32, b: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let a = map_view::known_system(a)?;
        let b = map_view::known_system(b)?;
        member.connect(a, b, now()).await?;
        Ok(())
    }

    /// Selects `system` in map `map_id`, or clears the selection. The
    /// system must be on the map. One system per map is selected at a time.
    /// The choice lasts until a character switched on for the map jumps;
    /// the selection then follows that character again.
    pub async fn select_system(
        &self,
        map_id: MapId,
        system: Option<u32>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = system.map(map_view::known_system).transpose()?;
        if let Some(system) = system
            && !member.state().await?.systems.contains_key(&system)
        {
            return Err(not_on_map(system));
        }
        let id = member.map_id();
        let mut model = self.model();
        let selection = system.map_or(Selection::Cleared, Selection::Picked);
        model.selected.insert(id, selection);
        if model.active == Some(id) {
            self.shared.view_changed.notify_one();
        }
        Ok(())
    }

    /// Handles a paste of `text` while `system` is selected in map
    /// `map_id`.
    ///
    /// Text that doesn't look like a probe-scanner paste is ignored
    /// silently. Otherwise the scan is merged into `system`: added and
    /// updated signatures are written, and the ones it didn't contain are
    /// offered for removal. The outcome is a [`Notice::PasteAccepted`], or a
    /// [`Notice::PasteIgnored`] saying why it couldn't be used (such as no
    /// system being selected).
    ///
    /// With no system given, the scan goes into the map's selected system:
    /// the one picked by hand or, unless the selection was cleared, the
    /// system of the character it follows.
    pub async fn paste_scan(
        &self,
        map_id: MapId,
        system: Option<u32>,
        text: String,
    ) -> Result<(), CommandError> {
        self.shared.clipboard_seen().handled(&text);
        if !looks_like_scanner_paste(&text) {
            return Ok(());
        }
        let member = self.member(&map_id)?;
        self.shared.paste(&member, system.map(SystemId), text).await
    }

    /// Reads the clipboard every [`CLIPBOARD_POLL`] on a thread of its own
    /// and handles each new scanner paste on it like
    /// [`paste_scan`](Self::paste_scan) into the active map's selected
    /// system. Text is new if it isn't what was last read or pasted; the
    /// text the clipboard holds at the first read counts as old. Must be
    /// called within a Tokio runtime.
    pub fn watch_clipboard(&self, clipboard: impl Clipboard) {
        self.watch_clipboard_every(clipboard, CLIPBOARD_POLL)
    }

    /// [`watch_clipboard`](Self::watch_clipboard) reading every `interval`
    /// instead of [`CLIPBOARD_POLL`], for tests.
    pub fn watch_clipboard_every(&self, clipboard: impl Clipboard, interval: Duration) {
        let (wake, woken) = std::sync::mpsc::channel();
        let shared = self.shared.clone();
        let runtime = tokio::runtime::Handle::current();
        let started = std::thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || poll_clipboard(&shared, &runtime, clipboard, interval, &woken));
        match started {
            // Replacing the sender stops an earlier thread.
            Ok(_) => *self.clipboard_waker() = Some(wake),
            Err(e) => eprintln!("couldn't start reading the clipboard: {e}"),
        }
    }

    /// Reads the clipboard now, such as when the window gains focus.
    pub fn read_clipboard(&self) {
        if let Some(wake) = &*self.clipboard_waker() {
            let _ = wake.send(());
        }
    }

    /// Adds signature `sig_id` to `system` by hand, or sets the scan group,
    /// group and name of the one it has. A blank name clears it.
    pub async fn set_signature(
        &self,
        map_id: MapId,
        system: u32,
        sig_id: String,
        scan_group: topic::ScanGroup,
        group: topic::SignatureGroup,
        name: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let sig_id = SigId::parse(sig_id.trim())?;
        let name = name.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
        member
            .set_signature(
                map_view::known_system(system)?,
                sig_id,
                scan_group.into(),
                group.into(),
                name,
                now(),
            )
            .await?;
        Ok(())
    }

    /// Removes the signatures `sig_ids` from `system`, such as the ones a
    /// paste offered for removal. IDs the system doesn't have are skipped.
    pub async fn remove_signatures(
        &self,
        map_id: MapId,
        system: u32,
        sig_ids: Vec<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let sig_ids = sig_ids
            .iter()
            .map(|id| SigId::parse(id))
            .collect::<Result<Vec<_>, _>>()?;
        member
            .remove_signatures(map_view::known_system(system)?, sig_ids)
            .await?;
        Ok(())
    }

    /// Sets the sig ID and hole type of the wormhole in `system` at one end of
    /// `connection` (`"low:high"`). Blank values clear them. The hole type
    /// must be one static data knows.
    pub async fn set_wormhole(
        &self,
        map_id: MapId,
        connection: String,
        system: u32,
        sig_id: Option<String>,
        hole_type: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let id = connection_id(&connection)?;
        let blank_to_none =
            |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
        let sig_id = blank_to_none(sig_id)
            .map(|s| SigId::parse(&s))
            .transpose()?;
        let hole_type = blank_to_none(hole_type)
            .map(|t| map_view::known_hole_type(&t))
            .transpose()?;
        member
            .set_wormhole(
                id,
                map_view::known_system(system)?,
                Wormhole { sig_id, hole_type },
            )
            .await?;
        Ok(())
    }

    /// Records that `connection` was seen at end of life just now.
    pub async fn report_eol(&self, map_id: MapId, connection: String) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member
            .report_eol(connection_id(&connection)?, now())
            .await?;
        Ok(())
    }

    /// Records that `connection`'s mass was seen reduced or critical just now.
    pub async fn report_mass(
        &self,
        map_id: MapId,
        connection: String,
        mass: topic::MassState,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member
            .report_mass(connection_id(&connection)?, mass.into(), now())
            .await?;
        Ok(())
    }

    /// Marks `connection` collapsed. It stays on the map, with no estimate.
    pub async fn mark_collapsed(
        &self,
        map_id: MapId,
        connection: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member
            .mark_collapsed(connection_id(&connection)?, now())
            .await?;
        Ok(())
    }

    /// Overrides when `connection` was first seen.
    pub async fn set_first_seen(
        &self,
        map_id: MapId,
        connection: String,
        at: topic::UtcMillis,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member
            .set_first_seen(connection_id(&connection)?, Timestamp(at.0))
            .await?;
        Ok(())
    }

    /// Sets how long before expiry a wormhole counts as end of life, from 1
    /// minute to 24 hours, and remembers it across restarts.
    pub async fn set_eol_threshold(&self, minutes: u32) -> Result<(), CommandError> {
        if !(1..=MAX_EOL_THRESHOLD_MINUTES).contains(&minutes) {
            return Err(CommandError::new(
                ErrorKind::InvalidArgument,
                format!(
                    "the EOL threshold must be from 1 minute to 24 hours, not {minutes} minutes"
                ),
            ));
        }
        let _switching = self.switching.lock().await;
        self.shared
            .installation
            .update_settings(move |s| s.eol_threshold_minutes = Some(minutes))
            .await?;
        let mut model = self.model();
        if model.eol_threshold_minutes != minutes {
            model.eol_threshold_minutes = minutes;
            self.push_installation(&model);
            self.shared.view_changed.notify_one();
        }
        Ok(())
    }

    /// Up to 20 solar systems whose name starts with `query`, ignoring case.
    pub fn search_systems(&self, query: String) -> Vec<SystemHit> {
        map_view::search(&query)
    }

    /// The `characters` topic's current value.
    pub fn get_characters(&self) -> topic::Characters {
        self.shared.characters_topic(&self.model())
    }

    /// The `presence` topic's current value.
    pub fn get_presence(&self) -> topic::Presence {
        self.shared.presence_topic(&self.model())
    }

    /// Switches `character_id` on or off for map `map_id`. While on, its
    /// jumps are auto-mapped into that map. The switch is kept in the map's
    /// `map.json`.
    ///
    /// Switching a character on in a second map would make it a shared
    /// character (ADR 0003): until the user has confirmed that once (see
    /// [`confirm_shared_characters`](Self::confirm_shared_characters)),
    /// nothing changes and [`SwitchOutcome::NeedsConfirmation`] says which
    /// maps it would be on in.
    pub async fn set_character_switch(
        &self,
        character_id: CharacterId,
        map_id: MapId,
        on: bool,
    ) -> Result<SwitchOutcome, CommandError> {
        let CharacterId(id) = character_id;
        let member = self.member(&map_id)?;
        let Some(character) = self
            .shared
            .characters
            .list()
            .into_iter()
            .find(|c| c.id == id)
        else {
            return Err(unknown_character(id));
        };
        if on && !self.shared.sharing_confirmed.load(Ordering::SeqCst) {
            let maps: Vec<String> = self
                .model()
                .in_order()
                .into_iter()
                .filter(|(map, _)| {
                    *map == member.map_id()
                        || self
                            .shared
                            .installation
                            .member(*map)
                            .is_some_and(|m| m.is_switched_on(id))
                })
                .map(|(_, name)| name.to_owned())
                .collect();
            if maps.len() >= 2 {
                return Ok(SwitchOutcome::NeedsConfirmation {
                    character: character.name,
                    maps,
                });
            }
        }
        member.set_switch(id, on).await?;
        self.push_characters();
        self.shared.view_changed.notify_one();
        self.shared.presence_changed.notify_one();
        Ok(SwitchOutcome::Switched)
    }

    /// Records, for good, that the user is fine with characters switched on
    /// in more than one map (shared characters). Asked for once, by
    /// [`SwitchOutcome::NeedsConfirmation`].
    pub async fn confirm_shared_characters(&self) -> Result<(), CommandError> {
        self.shared
            .installation
            .update_settings(|s| s.shared_characters_confirmed = true)
            .await?;
        self.shared.sharing_confirmed.store(true, Ordering::SeqCst);
        Ok(())
    }

    /// Polls ESI once for every character and auto-maps their jumps.
    /// [`start_polling`](Self::start_polling) does this every [`POLL_TICK`].
    pub async fn poll_characters(&self) {
        self.poll_characters_at(SystemTime::now()).await
    }

    /// [`poll_characters`](Self::poll_characters) as if it were `at`, for
    /// tests that step through time.
    pub async fn poll_characters_at(&self, at: SystemTime) {
        self.shared.poll(at).await
    }

    /// Polls ESI every [`POLL_TICK`] until shutdown.
    pub fn start_polling(&self) {
        let shared = self.shared.clone();
        self.tasks().push(tokio::spawn(async move {
            loop {
                shared.poll(SystemTime::now()).await;
                tokio::time::sleep(POLL_TICK).await;
            }
        }));
    }

    /// Logs a character in through EVE SSO in the system browser. Its refresh
    /// token goes in the OS keychain, its ID and name in installation data.
    /// Logging in a character that is already listed renews its login.
    ///
    /// A character new to this installation is left switched on in exactly
    /// one map: the first it is on in (active map first), or else the active
    /// map. It never becomes a shared character by logging in.
    pub async fn login_character(&self) -> Result<CharacterEntry, CommandError> {
        let logged_in = self.shared.characters.login().await?;
        let listed = self
            .shared
            .installation
            .characters()
            .iter()
            .any(|c| c.id == logged_in.id);
        let character = Character {
            id: logged_in.id,
            name: logged_in.name.clone(),
        };
        let saved = self
            .shared
            .installation
            .update_characters(
                move |list| match list.iter_mut().find(|c| c.id == character.id) {
                    Some(known) => known.name = character.name,
                    None => list.push(character),
                },
            )
            .await;
        if let Err(e) = saved {
            // It isn't listed, so don't keep its token either.
            let _ = self.shared.characters.logout(logged_in.id).await;
            self.push_characters();
            return Err(e.into());
        }
        if !listed {
            self.switch_on_in_one_map(logged_in.id).await?;
        }
        let entry = {
            let model = self.model();
            self.shared.push_characters(&model);
            self.shared.entry(&model, logged_in)
        };
        self.shared.view_changed.notify_one();
        self.shared.presence_changed.notify_one();
        Ok(entry)
    }

    /// Logs `character_id` out: removes its refresh token from the OS
    /// keychain and the character from installation data.
    pub async fn logout_character(&self, character_id: CharacterId) -> Result<(), CommandError> {
        let CharacterId(id) = character_id;
        if !self.shared.characters.logout(id).await? {
            return Err(unknown_character(id));
        }
        let saved = self
            .shared
            .installation
            .update_characters(move |list| list.retain(|c| c.id != id))
            .await;
        {
            let mut model = self.model();
            model.heard.remove(&id);
            model.last_jump.remove(&id);
            self.shared.push_characters(&model);
        }
        self.shared.view_changed.notify_one();
        self.shared.presence_changed.notify_one();
        saved?;
        Ok(())
    }

    /// Checks every character's login with EVE SSO and pushes their statuses.
    /// The app runs this once at start-up.
    pub async fn check_characters(&self) {
        for (id, e) in self.shared.characters.check_all().await {
            self.sink().emit(&Notice::BackgroundFailure {
                message: format!("character {id}: {e}"),
            });
        }
        self.push_characters();
    }

    /// Stops every map, saving each one. Commands fail with
    /// [`ErrorKind::ShutDown`] afterwards.
    pub async fn shutdown(&self) {
        self.stop_tasks();
        if let Err(e) = self.shared.installation.shutdown().await {
            eprintln!("{e}; their changes are applied again on the next start");
        }
    }

    /// Leaves `character` switched on in exactly one map, if there are any:
    /// the first it is on in, active map first, or else the active map.
    async fn switch_on_in_one_map(&self, character: u64) -> Result<(), CommandError> {
        let maps: Vec<Member> = {
            let model = self.model();
            let mut order: Vec<_> = model.in_order().into_iter().map(|(id, _)| id).collect();
            order.sort_by_key(|id| model.active != Some(*id));
            order
                .into_iter()
                .filter_map(|id| self.shared.installation.member(id))
                .collect()
        };
        let keep = maps
            .iter()
            .position(|m| m.is_switched_on(character))
            .unwrap_or(0);
        for (i, member) in maps.iter().enumerate() {
            let on = i == keep;
            if member.is_switched_on(character) != on {
                member.set_switch(character, on).await?;
            }
        }
        Ok(())
    }

    async fn remember_active(&self, id: polarized_runtime::MapId) -> Result<(), CommandError> {
        self.shared
            .installation
            .update_settings(move |s| s.active_map = Some(id))
            .await?;
        Ok(())
    }

    fn known_map(&self, map_id: &MapId) -> Result<polarized_runtime::MapId, CommandError> {
        let id = map_id.as_str().parse()?;
        if self.model().names.contains_key(&id) {
            Ok(id)
        } else {
            Err(unknown_map(map_id))
        }
    }

    fn member(&self, map_id: &MapId) -> Result<Member, CommandError> {
        let id = self.known_map(map_id)?;
        self.shared
            .installation
            .member(id)
            .ok_or_else(|| unknown_map(map_id))
    }

    fn push_installation(&self, model: &Model) {
        self.sink().emit(&model.installation());
    }

    fn push_maps(&self, model: &Model) {
        self.sink().emit(&model.maps());
    }

    fn push_characters(&self) {
        self.shared.push_characters(&self.model());
    }

    fn model(&self) -> MutexGuard<'_, Model> {
        self.shared.model()
    }

    fn clipboard_waker(&self) -> MutexGuard<'_, Option<std::sync::mpsc::Sender<()>>> {
        self.clipboard.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn tasks(&self) -> MutexGuard<'_, Vec<JoinHandle<()>>> {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stop_tasks(&self) {
        self.clipboard_waker().take();
        for task in self.tasks().drain(..) {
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
    }
}

impl<S: Sink> Shared<S> {
    fn model(&self) -> MutexGuard<'_, Model> {
        self.model.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn clipboard_seen(&self) -> MutexGuard<'_, Seen> {
        self.clipboard_seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// Merges the scanner paste `text` into `system` of `member`'s map, or
    /// with no system into the map's selected system (see
    /// [`Shell::paste_scan`]). A selection cleared by hand takes no pastes.
    async fn paste(
        &self,
        member: &Member,
        system: Option<SystemId>,
        text: String,
    ) -> Result<(), CommandError> {
        let system = system.or_else(|| self.selected(&self.model(), member));
        let Some(system) = system else {
            self.ignore_paste("select a system first");
            return Ok(());
        };
        let applied = match member.apply_scan(system, text, now()).await {
            Ok(Ok(applied)) => applied,
            Ok(Err(unusable)) => {
                self.ignore_paste(unusable);
                return Ok(());
            }
            Err(MemberError::Edit(EditError::UnknownSystem(_))) => {
                self.ignore_paste(not_on_map(system));
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        // The offer is measured against the signatures just written; any
        // later change to them withdraws it.
        let signatures = signatures_of(&member.state().await?, system);
        let id = member.map_id();
        let mut model = self.model();
        if applied.missing.is_empty() {
            model.offers.remove(&(id, system));
        } else {
            let offer = Offer {
                sig_ids: applied.missing.clone(),
                signatures,
            };
            model.offers.insert((id, system), offer);
        }
        let count = |ids: &[SigId]| u32::try_from(ids.len()).unwrap_or(u32::MAX);
        self.sink.emit(&Notice::PasteAccepted {
            map_id: id.into(),
            system_id: system.0,
            system_name: map_view::system_name(system),
            added: count(&applied.added),
            updated: count(&applied.updated),
            missing: applied.missing.iter().map(SigId::to_string).collect(),
        });
        if model.active == Some(id) {
            self.view_changed.notify_one();
        }
        Ok(())
    }

    /// Handles a scanner paste from the clipboard: into the active map's
    /// selected system, as Ctrl+V would. Without an active map it is
    /// dropped.
    async fn paste_from_clipboard(&self, text: String) {
        let (member, system) = {
            let model = self.model();
            let Some(member) = model.active.and_then(|id| self.installation.member(id)) else {
                return;
            };
            let system = self.selected(&model, &member);
            (member, system)
        };
        if let Err(e) = self.paste(&member, system, text).await {
            self.sink.emit(&Notice::BackgroundFailure {
                message: format!("a scan from the clipboard couldn't be added: {}", e.message),
            });
        }
    }

    fn ignore_paste(&self, reason: impl ToString) {
        self.sink.emit(&Notice::PasteIgnored {
            reason: reason.to_string(),
        });
    }

    /// The `characters` topic, with switches in the order of `model`'s maps.
    fn characters_topic(&self, model: &Model) -> topic::Characters {
        topic::Characters {
            characters: self
                .characters
                .list()
                .into_iter()
                .map(|c| self.entry(model, c))
                .collect(),
        }
    }

    fn entry(&self, model: &Model, c: polarized_esi::CharacterState) -> CharacterEntry {
        let switches = model
            .in_order()
            .into_iter()
            .filter_map(|(id, _)| {
                let member = self.installation.member(id)?;
                Some(MapSwitch {
                    map_id: id.into(),
                    on: member.is_switched_on(c.id),
                })
            })
            .collect();
        CharacterEntry {
            character_id: CharacterId(c.id),
            name: c.name,
            status: c.status.into(),
            switches,
        }
    }

    /// Pushes the `characters` topic. Takes the model lock's guard, so
    /// pushes keep their order.
    fn push_characters(&self, model: &Model) {
        self.sink.emit(&self.characters_topic(model));
    }

    /// Polls ESI as at `at`, records each jump in every map its character
    /// is switched on for, and pushes the `characters` topic if a status
    /// changed.
    async fn poll(&self, at: SystemTime) {
        let polled = self.poller.poll(&self.characters, at).await;
        for jump in &polled.jumps {
            for member in self.installation.members() {
                if !member.is_switched_on(jump.character_id) {
                    continue;
                }
                let recorded = member
                    .record_jump(
                        SystemId(jump.from),
                        SystemId(jump.to),
                        timestamp(at),
                        Sde::embedded(),
                    )
                    .await;
                if let Err(e) = recorded {
                    self.sink.emit(&Notice::BackgroundFailure {
                        message: format!("a jump couldn't be added to the map: {e}"),
                    });
                }
            }
        }
        let list = self.characters.list();
        let moved = {
            let mut model = self.model();
            for jump in &polled.jumps {
                model.jumps_seen += 1;
                let seen = model.jumps_seen;
                model.last_jump.insert(jump.character_id, seen);
                // The selection follows the jump again.
                for member in self.installation.members() {
                    if member.is_switched_on(jump.character_id) {
                        model.selected.remove(&member.map_id());
                    }
                }
            }
            model.heard.retain(|id, _| list.iter().any(|c| c.id == *id));
            model
                .last_jump
                .retain(|id, _| list.iter().any(|c| c.id == *id));
            let mut moved = !polled.jumps.is_empty();
            for c in &list {
                let Some(presence) = self.poller.presence(c.id) else {
                    continue;
                };
                if model
                    .heard
                    .get(&c.id)
                    .is_none_or(|h| h.presence != presence)
                {
                    model.heard.insert(c.id, Heard { presence, at });
                    moved = true;
                }
            }
            if polled.changed {
                self.push_characters(&model);
            }
            moved
        };
        if moved {
            self.view_changed.notify_one();
        }
        // The pusher compares with what it last pushed.
        self.presence_changed.notify_one();
    }

    /// The `presence` topic for `model`'s active map: our characters that
    /// are switched on for it and have been polled.
    fn presence_topic(&self, model: &Model) -> topic::Presence {
        let Some(member) = model.active.and_then(|id| self.installation.member(id)) else {
            return topic::Presence {
                map_id: None,
                characters: Vec::new(),
            };
        };
        let characters = self
            .characters
            .list()
            .into_iter()
            .filter(|c| member.is_switched_on(c.id))
            .filter_map(|c| {
                let Heard { presence, at } = model.heard.get(&c.id)?;
                Some(PresenceEntry {
                    character_id: CharacterId(c.id),
                    name: c.name,
                    ours: true,
                    online: presence.online,
                    system_id: presence.solar_system_id,
                    system_name: presence
                        .solar_system_id
                        .map(|s| map_view::system_name(SystemId(s))),
                    ship_type_name: presence
                        .ship_type_id
                        .and_then(|t| Sde::embedded().ship_type_name(t))
                        .map(str::to_owned),
                    ship_name: presence.ship_name.clone(),
                    last_heard_at: UtcMillis(timestamp(*at).0),
                    stale: c.status != CharacterStatus::Ok,
                })
            })
            .collect();
        topic::Presence {
            map_id: Some(member.map_id().into()),
            characters,
        }
    }

    /// The system of the character `member`'s selection follows: of our
    /// online characters switched on for the map, the one that jumped most
    /// recently.
    fn followed_system(&self, model: &Model, member: &Member) -> Option<SystemId> {
        model
            .heard
            .iter()
            .filter(|(id, heard)| heard.presence.online && member.is_switched_on(**id))
            .filter_map(|(id, heard)| {
                let system = heard.presence.solar_system_id?;
                Some((model.last_jump.get(id), Reverse(*id), system))
            })
            .max()
            .map(|(_, _, system)| SystemId(system))
    }

    /// The selected system of `member`'s map: the one picked by hand, or
    /// else the system of the character it follows.
    fn selected(&self, model: &Model, member: &Member) -> Option<SystemId> {
        match model.selected.get(&member.map_id()) {
            Some(Selection::Picked(system)) => Some(*system),
            Some(Selection::Cleared) => None,
            None => self.followed_system(model, member),
        }
    }

    /// The view of map `active`, read now.
    async fn view(
        &self,
        active: Option<polarized_runtime::MapId>,
    ) -> Result<topic::ActiveMapView, polarized_runtime::MemberError> {
        let Some(member) = active.and_then(|id| self.installation.member(id)) else {
            return Ok(topic::ActiveMapView { map: None });
        };
        let id = member.map_id();
        let state = member.state().await?;
        let mut model = self.model();
        // An offer lasts until its system's signatures change.
        model.offers.retain(|(map, system), offer| {
            *map != id || offer.signatures == signatures_of(&state, *system)
        });
        let offers = model
            .offers
            .iter()
            .filter(|((map, _), _)| *map == id)
            .map(|((_, system), offer)| (*system, offer.sig_ids.clone()))
            .collect();
        let selected = self.selected(&model, &member);
        let eol_threshold = Duration::from_secs(u64::from(model.eol_threshold_minutes) * 60);
        Ok(topic::ActiveMapView {
            map: Some(map_view::build(
                id,
                &state,
                selected,
                &offers,
                eol_threshold,
            )),
        })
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
        if model.names.get(&id) != Some(&name) {
            model.names.insert(id, name);
            self.sink.emit(&model.maps());
        }
        if model.active == Some(id) {
            self.view_changed.notify_one();
        }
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

/// Reads `clipboard` every `interval`, or when woken, until the waker is
/// dropped, and pastes each new scanner paste. Read errors are logged when
/// they change, never shown, and the read is retried.
fn poll_clipboard<S: Sink>(
    shared: &Shared<S>,
    runtime: &tokio::runtime::Handle,
    mut clipboard: impl Clipboard,
    interval: Duration,
    woken: &std::sync::mpsc::Receiver<()>,
) {
    let mut primed = false;
    let mut last_error = None;
    loop {
        match clipboard.read_text() {
            Ok(text) => {
                last_error = None;
                let new = shared.clipboard_seen().read(text);
                if let Some(text) = new
                    && primed
                    && looks_like_scanner_paste(&text)
                {
                    runtime.block_on(shared.paste_from_clipboard(text));
                }
                primed = true;
            }
            Err(e) => {
                if last_error.as_ref() != Some(&e) {
                    eprintln!("couldn't read the clipboard (retrying): {e}");
                    last_error = Some(e);
                }
            }
        }
        match woken.recv_timeout(interval) {
            Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// Pushes `presence` whenever it differs from the last push, at most once
/// every [`PRESENCE_INTERVAL`].
async fn push_presence<S: Sink>(shared: Arc<Shared<S>>) {
    loop {
        shared.presence_changed.notified().await;
        let pushed = {
            let mut model = shared.model();
            let presence = shared.presence_topic(&model);
            let changed = model.pushed_presence.as_ref() != Some(&presence);
            if changed {
                shared.sink.emit(&presence);
                model.pushed_presence = Some(presence);
            }
            changed
        };
        if pushed {
            // A change during the sleep leaves a permit, so the next
            // `notified()` returns at once.
            tokio::time::sleep(PRESENCE_INTERVAL).await;
        }
    }
}

/// Follows `member`'s status stream until it closes.
fn watch<S: Sink>(shared: Arc<Shared<S>>, member: Member) -> JoinHandle<()> {
    let mut status = member.status();
    tokio::spawn(async move {
        loop {
            match status.recv().await {
                Ok(Status::Changed { .. }) | Err(broadcast::error::RecvError::Lagged(_)) => {
                    shared.map_changed(&member).await
                }
                Ok(_) => {}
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

fn connection_id(text: &str) -> Result<ConnectionId, CommandError> {
    text.parse()
        .map_err(|e| CommandError::new(ErrorKind::InvalidArgument, e))
}

fn unknown_character(id: u64) -> CommandError {
    CommandError::new(
        ErrorKind::UnknownCharacter,
        format!("character {id} isn't logged in"),
    )
}

fn not_on_map(system: SystemId) -> CommandError {
    CommandError::new(
        ErrorKind::InvalidArgument,
        format!("{} isn't on the map", map_view::system_name(system)),
    )
}

fn unknown_map(map_id: &MapId) -> CommandError {
    CommandError::new(
        ErrorKind::UnknownMap,
        format!("this installation isn't in map {}", map_id.as_str()),
    )
}
