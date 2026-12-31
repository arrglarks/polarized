//! Which topics each change pushes or wakes (#439).
//!
//! Whoever changes something says what happened, as a [`Change`], and
//! [`Shared::changed`] does all the pushing for it. It takes the locked
//! model, so what it pushes at once reaches the sink in the order the model
//! changed, and it never takes that lock itself. `active_map_view`,
//! `presence`, `kills` and `destinations` aren't pushed at once: their
//! pushers ([`push_views`], [`push_presence`](presence::push_presence),
//! [`push_kills`](kills::push_kills) and
//! [`push_destinations`](destinations::push_destinations)) are woken, combine
//! changes and read the model later (ADR 0008).
//!
//! To add a change: give [`Change`] a variant that says what happened, not
//! what to push, give it an arm in [`Shared::changed`], and name it where
//! it happens, once the model is up to date. If an existing variant's
//! description fits, use that one.
//!
//! To add a topic: give it a `push_*` function here (or, if it is pushed by
//! a task of its own, a [`Notify`] in [`Wakes`]) and go through every arm of
//! [`Shared::changed`], adding it to each change that affects it.
//!
//! A change that is noticed in one place and affects one topic may push it
//! there instead: Tor's status, EVE-Scout's freshness, the check for new
//! versions, reading EVE's logs and names arriving from ESI do.

use super::*;

use tokio::sync::futures::Notified;

/// Something that happened, which topics may show.
#[derive(Debug, Clone, Copy)]
pub(super) enum Change {
    /// A map was created, joined or left. The active map changed with it,
    /// or may have.
    MapAddedOrLeft,
    /// Another map was made the active map.
    ActiveMap,
    /// A map was renamed here. Its view follows once the map's document
    /// says so ([`Change::Document`]).
    Renamed,
    /// What this installation shows on the map changed, but not the map
    /// itself: its selection, an offer, a prompt, or which chains show
    /// because a character is in them.
    Shown(MapId),
    /// The map's document was read again after an edit, made here or
    /// synced. A character whose jump is held moves if its new system is
    /// showing now.
    Document(MapId, Reread),
    /// A map's roster turned out to be new when its status began to be
    /// watched. Any other edit gets a [`Change::Document`] of its own.
    Roster,
    /// How the map stands with its peers changed.
    Peers(MapId),
    /// The signed snapshots of the map changed, here or from a peer: its
    /// owner, managers, ACL or homes.
    Roles(MapId),
    /// The signed snapshots gave the map other homes. Comes besides
    /// [`Change::Roles`].
    SignedHomes(MapId),
    /// The recent kills the map holds changed.
    Kills(MapId),
    /// Where the active map's kills come from changed, or how this
    /// installation's reading of zKillboard's feed is going.
    KillFeed,
    /// The user changed the settings for kills.
    KillSettings,
    /// A kill warning was dismissed, or is over just because time passed.
    KillWarnings,
    /// The user changed a setting that routes are chosen by.
    RouteSettings,
    /// What is on the Destinations list changed, which of them is picked, or
    /// how a connection stands just because time passed: what no topic but
    /// `destinations` shows.
    Destinations,
    /// What peers share about their characters may have changed.
    PeersPresence,
    /// A character was logged in or out, or switched on or off for a map.
    Characters {
        /// The only map it can matter to; `None` if that is every map.
        map: Option<MapId>,
    },
    /// It turned out whether a character can be proven to peers, it was
    /// checked against a gated map's policy or had its presence shown set, or
    /// a login got further or failed, or its jump source is shown now or
    /// isn't any more, by whether EVE's logs are read. Who is logged in and
    /// switched on stays the same.
    CharacterDetails,
    /// The time that a chain on the map stays after its last character left is
    /// over, so it is hidden, or a part of it (D7 of #745).
    WaitOver(MapId),
    /// What the UI has on screen in the map changed, an open panel or a route,
    /// and with it which chains without an anchor show, or why (D8 and D9 of
    /// #745).
    OnScreen(MapId),
    /// Our characters were polled, their Local chat logs told something, or
    /// their logins were checked, at start-up or for a gated map.
    Polled {
        /// A character's status changed, or may have, or what is said of its
        /// jump source did.
        statuses: bool,
        /// A character jumped, or where it is, what it flies or whether it
        /// is online changed.
        moved: bool,
        /// A held jump was settled.
        settled: bool,
    },
}

impl Change {
    /// Characters' logins were checked. One found expired is no longer
    /// shared with peers (#61).
    pub const LOGINS_CHECKED: Self = Self::Polled {
        statuses: true,
        moved: false,
        settled: false,
    };
}

/// What reading a map's document again found.
#[derive(Debug, Clone, Copy)]
pub(super) struct Reread {
    /// The map has another name.
    pub renamed: bool,
    /// The map, joined earlier, has only now arrived.
    pub arrived: bool,
    pub parts: PartsChanged,
}

/// Which parts of a map differ from when it was last read. The roster and
/// the map-wide destinations are apart from the rest because the view shows
/// neither, and the UI lays the map out on every push of it.
#[derive(Debug, Clone, Copy)]
pub(super) struct PartsChanged {
    pub roster: bool,
    pub map_destinations: bool,
    /// Something else differs. Also if nothing does: an earlier read may have
    /// found what the change was.
    pub rest: bool,
}

/// Wakes the tasks that push `active_map_view`, `presence`, `kills` and
/// `destinations`, and the one that lets waiting scans go. Only
/// [`Shared::changed`] does, except for a scan that has just begun to wait;
/// the tasks wait here.
#[derive(Default)]
pub(super) struct Wakes {
    view: Notify,
    /// The view pusher was woken, and hasn't read the model since. The
    /// presence pusher then doesn't wake it for the same change, which would
    /// push the view twice. It may be false while a view is coming, at the
    /// cost of such a second push, but never true while none is.
    view_coming: AtomicBool,
    presence: Notify,
    presence_at_once: Notify,
    kills: Notify,
    destinations: Notify,
    waiting_scans: Notify,
}

impl Wakes {
    /// Waits until the active map or its contents may have changed.
    pub(super) async fn view_changed(&self) {
        self.view.notified().await;
    }

    fn wake_view(&self) {
        self.view_coming.store(true, Ordering::SeqCst);
        self.view.notify_one();
    }

    /// Whether a view will be pushed that is still to be built from the
    /// model, which the caller has locked: it needs no other wake.
    pub(super) fn view_is_coming(&self) -> bool {
        self.view_coming.load(Ordering::SeqCst)
    }

    /// A view is being built from the model, which the caller has locked, or
    /// can't be built at all.
    pub(super) fn view_came(&self) {
        self.view_coming.store(false, Ordering::SeqCst);
    }

    /// Waits until the `presence` topic may have changed.
    pub(super) async fn presence_changed(&self) {
        self.presence.notified().await;
    }

    /// Waits until the `presence` topic is to be pushed even if it was just
    /// before. Heeds only what happens after the call.
    pub(super) fn presence_wanted_at_once(&self) -> Notified<'_> {
        self.presence_at_once.notified()
    }

    /// Waits until the `kills` topic may have changed.
    pub(super) async fn kills_changed(&self) {
        self.kills.notified().await;
    }

    /// Waits until the `destinations` topic may have changed.
    pub(super) async fn destinations_changed(&self) {
        self.destinations.notified().await;
    }

    /// Waits until a waiting scan's system may be showing, or its jump
    /// may be over.
    pub(super) async fn waiting_scans_may_go(&self) {
        self.waiting_scans.notified().await;
    }

    /// A scan has begun to wait.
    pub(super) fn scan_waits(&self) {
        self.waiting_scans.notify_one();
    }
}

impl<S: Sink> Shared<S> {
    /// Pushes every topic `change` affects, as `model` now has it, and
    /// wakes the pushers of the others.
    pub(super) fn changed(&self, model: &Model, change: Change) {
        match change {
            Change::MapAddedOrLeft => {
                self.push_installation(model);
                self.push_maps(model);
                self.push_active_map_peers(model);
                self.push_characters(model);
                self.wakes.wake_view();
                self.wakes.kills.notify_one();
                self.wakes.destinations.notify_one();
                self.our_presence_changed(model);
            }
            Change::ActiveMap => {
                self.push_installation(model);
                self.push_maps(model);
                self.push_active_map_peers(model);
                self.wakes.wake_view();
                // What is shared with peers doesn't change, only what is
                // shown.
                self.wakes.presence.notify_one();
                self.wakes.kills.notify_one();
                self.wakes.destinations.notify_one();
            }
            Change::Renamed => {
                self.push_maps(model);
                self.push_active_map_peers(model);
            }
            Change::Shown(map) => {
                self.wake_view_of(model, map);
                self.wake_destinations_of(model, map);
            }
            Change::Document(map, reread) => self.document_changed(model, map, reread),
            Change::Kills(map) => {
                if model.active == Some(map) {
                    self.wakes.kills.notify_one();
                }
            }
            // A home shows whether or not anything leads to it, so which
            // systems show may have changed. The view itself follows
            // `Change::Roles`.
            Change::SignedHomes(map) => {
                self.held_jumps_may_show(model);
                self.wake_waiting_scans(model);
                self.wake_destinations_of(model, map);
                if model.active == Some(map) {
                    self.wakes.kills.notify_one();
                }
            }
            Change::WaitOver(map) | Change::OnScreen(map) => {
                self.held_jumps_may_show(model);
                self.wake_waiting_scans(model);
                self.wake_view_of(model, map);
                self.wake_destinations_of(model, map);
                if model.active == Some(map) {
                    self.wakes.kills.notify_one();
                }
            }
            Change::KillFeed | Change::KillWarnings => self.wakes.kills.notify_one(),
            Change::KillSettings => {
                self.push_installation(model);
                self.wakes.kills.notify_one();
            }
            Change::RouteSettings => {
                self.push_installation(model);
                self.wakes.destinations.notify_one();
            }
            Change::Destinations => self.wakes.destinations.notify_one(),
            Change::Roster => {
                self.wakes.presence.notify_one();
                // The rest of the map may be new too.
                self.wakes.destinations.notify_one();
            }
            Change::PeersPresence => {
                // Which decides whether the view changes too.
                self.wakes.presence.notify_one();
                // Which systems show may have changed.
                self.held_jumps_may_show(model);
                self.wake_waiting_scans(model);
                self.wakes.kills.notify_one();
                self.wakes.destinations.notify_one();
            }
            Change::Peers(map) => self.push_peers_of(model, map),
            Change::Roles(map) => {
                self.push_peers_of(model, map);
                // Of these, the view shows only the homes and whether this
                // member may change them.
                let shown = model.homes_shown.filter(|(id, _)| *id == map);
                let now = (self.installation.member(map)).map(|m| HomesShown::of(&m));
                if shown.map(|(_, shown)| shown) != now {
                    self.wake_view_of(model, map);
                }
                // Who may edit the homes may edit map-wide destinations.
                self.wake_destinations_of(model, map);
            }
            Change::Characters { map } => {
                self.push_characters(model);
                // A gated map's Network menu shows who this member is shown
                // as, and its peers come and go with the last switch.
                match map {
                    Some(map) => self.push_peers_of(model, map),
                    None => self.push_active_map_peers(model),
                }
                self.presence_may_change_view(model);
                // A gated map gets no kills without a character, and only
                // one that is switched on gets kill warnings.
                self.wakes.kills.notify_one();
                self.wakes.destinations.notify_one();
                self.wake_waiting_scans(model);
                self.our_presence_changed(model);
            }
            Change::CharacterDetails => self.push_characters(model),
            Change::Polled {
                statuses,
                moved,
                settled,
            } => {
                if statuses {
                    self.push_characters(model);
                }
                if statuses || moved {
                    self.presence_may_change_view(model);
                    // Kill warnings are about where characters are, as long
                    // as their logins work.
                    self.wakes.kills.notify_one();
                    // The start can be where one of them is.
                    self.wakes.destinations.notify_one();
                }
                self.wake_waiting_scans(model);
                self.our_presence_changed(model);
                if settled {
                    // The character comes with its new system (M1 of #541).
                    self.wakes.presence_at_once.notify_waiters();
                }
            }
        }
    }

    fn document_changed(&self, model: &Model, map: MapId, reread: Reread) {
        let Reread {
            renamed,
            arrived,
            parts,
        } = reread;
        if parts.roster {
            // The Network menu names the owner and managers by their
            // characters on the roster (ADR 0018), and the owner's controls
            // name members the same way.
            let owned = self
                .installation
                .member(map)
                .is_some_and(|m| m.owner_key().is_some());
            if owned && model.active == Some(map) {
                self.push_active_map_peers(model);
            }
            self.wakes.presence.notify_one();
        }
        if renamed || arrived {
            self.push_maps(model);
        }
        if arrived {
            // Its characters' switches are listed under its name.
            self.push_characters(model);
        }
        if arrived || parts.map_destinations || parts.rest {
            self.wake_destinations_of(model, map);
        }
        if arrived || parts.rest {
            self.held_jumps_may_show(model);
            self.wake_waiting_scans(model);
            self.wake_view_of(model, map);
            // Which systems show may have changed.
            if model.active == Some(map) {
                self.wakes.kills.notify_one();
            }
        }
    }

    /// Our characters changed. Wakes the view pusher if that changes what the
    /// active map's view shows (D47 of #745), or if none was built yet.
    fn presence_may_change_view(&self, model: &Model) {
        if model.built_view.is_none() || self.is_view_outdated(model) {
            self.wakes.wake_view();
        }
    }

    /// Wakes the view pusher if `map` is the active map, the only one whose
    /// view is pushed.
    fn wake_view_of(&self, model: &Model, map: MapId) {
        if model.active == Some(map) {
            self.wakes.wake_view();
        }
    }

    /// Wakes the pusher of `destinations` if `map` is the active map, the
    /// only one whose destinations are pushed.
    fn wake_destinations_of(&self, model: &Model, map: MapId) {
        if model.active == Some(map) {
            self.wakes.destinations.notify_one();
        }
    }

    /// Our characters or their switches may have changed: shares them with
    /// each map's peers and wakes the `presence` pusher, which compares with
    /// what it last pushed.
    fn our_presence_changed(&self, model: &Model) {
        self.share_presence(model);
        self.wakes.presence.notify_one();
    }

    /// Which systems show may have changed, and with them where a character
    /// whose jump is held is shown (M2 of #541).
    fn held_jumps_may_show(&self, model: &Model) {
        if !model.held.is_empty() {
            self.our_presence_changed(model);
        }
    }

    /// Which systems show may have changed, or whether a jump is held: a scan
    /// that waits for one may go (P2 of #541).
    fn wake_waiting_scans(&self, model: &Model) {
        if !model.waiting_scans.is_empty() {
            self.wakes.waiting_scans.notify_one();
        }
    }

    fn push_installation(&self, model: &Model) {
        self.sink.emit(&model.installation());
    }

    fn push_maps(&self, model: &Model) {
        self.sink.emit(&self.maps_topic(model));
    }

    fn push_active_map_peers(&self, model: &Model) {
        self.sink.emit(&self.peers_topic(model));
    }

    /// Pushes how `map` stands with its peers: its line in `maps`, and
    /// `active_map_peers` if it is the active map.
    fn push_peers_of(&self, model: &Model, map: MapId) {
        self.push_maps(model);
        if model.active == Some(map) {
            self.push_active_map_peers(model);
        }
    }

    fn push_characters(&self, model: &Model) {
        self.sink.emit(&self.characters_topic(model));
    }
}
