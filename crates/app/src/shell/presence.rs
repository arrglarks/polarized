//! ESI polling, the `presence` topic, what peers are told of our characters,
//! and the character a map's selection follows.

use super::*;

use polarized_eve_logs::Input;
use polarized_runtime::{CharacterPresence, Reported, Ship};

impl<S: Sink> Shell<S> {
    /// The `presence` topic's current value.
    pub fn get_presence(&self) -> topic::Presence {
        self.shared.presence_topic(&self.model())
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
}

impl<S: Sink> Shared<S> {
    /// Polls ESI as at `at`, and applies what the characters' jump sources
    /// make of it.
    pub(super) async fn poll(&self, at: SystemTime) {
        let polled = self.poller.poll(&self.characters, at).await;
        let answers = (polled.answers.into_iter()).map(|a| (a.character_id, Input::EsiAnswer(a)));
        let jumps = (polled.jumps.into_iter()).map(|j| (j.character_id, Input::EsiJump(j)));
        self.tell(answers.chain(jumps), polled.changed, at).await;
    }

    /// Shares each map's switched-on characters with its peers (the member
    /// sends only changes).
    pub(super) fn share_presence(&self, model: &Model) {
        let list = self.characters.list();
        for member in self.installation.members() {
            let placed = self.placed(model, &member, model.maps.get(&member.map_id()));
            let ours = (placed.counting_presence(&list))
                .map(|(c, presence)| shared_presence(c.id, &c.name, &presence))
                .collect();
            member.set_presence(ours);
        }
    }

    /// The peers' characters in `member`'s map may have changed: notes which
    /// are online, and has the topic follow.
    pub(super) fn peer_presence_changed(&self, member: &Member) {
        let mut model = self.model();
        for peer in member.presence().borrow().iter() {
            if peer.character.online {
                let id = peer.character.character_id;
                model.saw(member.map_id(), id, peer.last_heard_at);
            }
        }
        self.renew_waits(&mut model, None);
        self.changed(&model, Change::PeersPresence);
    }

    /// The `presence` topic for `model`'s active map: our characters that
    /// are switched on for it and have been polled, and the characters its
    /// peers share, by name; and who isn't online.
    pub(super) fn presence_topic(&self, model: &Model) -> topic::Presence {
        let Some(member) = model.active.and_then(|id| self.installation.member(id)) else {
            return topic::Presence {
                map_id: None,
                characters: Vec::new(),
                offline: Vec::new(),
            };
        };
        let characters = self.presence_characters(model, &member);
        topic::Presence {
            map_id: Some(member.map_id().into()),
            offline: model.offline(member.map_id(), &characters),
            characters,
        }
    }

    /// The characters the `presence` topic lists for `member`'s map when it is
    /// the active map.
    fn presence_characters(&self, model: &Model, member: &Member) -> Vec<PresenceEntry> {
        let placed = self.placed(model, member, model.maps.get(&member.map_id()));
        let mut characters: Vec<PresenceEntry> = self
            .characters
            .list()
            .into_iter()
            .filter(|c| member.is_switched_on(c.id))
            .filter_map(|c| {
                let Heard { presence, at, .. } = placed.heard(c.id)?;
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
                        .and_then(|t| Sde::embedded().type_name(t))
                        .map(str::to_owned),
                    ship_name: presence.ship_name,
                    location_hidden: false,
                    ship_hidden: false,
                    last_heard_at: UtcMillis(timestamp(at).0),
                    stale: c.status != CharacterStatus::Ok,
                })
            })
            .collect();
        for peer in member.presence().borrow().iter() {
            let c = &peer.character;
            // One of ours, also logged in elsewhere: ours is shown.
            if characters
                .iter()
                .any(|e| e.character_id == CharacterId(c.character_id))
            {
                continue;
            }
            // Where it is and what it flies count only while it is online.
            let system = c.system.known().filter(|_| c.online);
            let ship = c.ship.known().filter(|_| c.online);
            characters.push(PresenceEntry {
                character_id: CharacterId(c.character_id),
                name: c.name.clone(),
                ours: false,
                online: c.online,
                system_id: system.map(|s| s.0),
                system_name: system.map(|s| map_view::system_name(*s)),
                ship_type_name: ship
                    .and_then(|s| Sde::embedded().type_name(s.type_id))
                    .map(str::to_owned),
                ship_name: ship.and_then(|s| s.name.clone()).filter(|n| !n.is_empty()),
                location_hidden: c.online && c.system == Reported::Hidden,
                ship_hidden: c.online && c.ship == Reported::Hidden,
                last_heard_at: UtcMillis(peer.last_heard_at.0),
                stale: peer.stale,
            });
        }
        characters.sort_by_cached_key(|e| (e.name.to_lowercase(), e.character_id.0));
        characters
    }

    /// Where `member`'s map, now `map`, shows the characters. `map` is `None`
    /// until it has arrived.
    ///
    /// All characters with a held jump are first placed in the systems they
    /// left, and only then is it checked which of their new systems show. So
    /// none of them shows its own new system, and the order doesn't matter (D6
    /// of #745). One whose new system shows without an anchor is shown there,
    /// but goes on counting in the system it left until the jump is settled: it
    /// would end the wait that shows it there, and then start another.
    ///
    /// The map's document and everyone's presence can move a character too, so
    /// whoever changes either says so (see [`Change::Document`] and
    /// [`Change::PeersPresence`]).
    pub(super) fn placed<'a>(
        &self,
        model: &'a Model,
        member: &'a Member,
        map: Option<&'a MapState>,
    ) -> Placed<'a> {
        let list = self.characters.list();
        let mut placed = Placed {
            model,
            member,
            map,
            waiting: model.held_jumps(member),
            visiting: BTreeMap::new(),
            stays: BTreeMap::new(),
            kept: Kept {
                panel: (model.on_screen.get(&member.map_id())).and_then(|s| s.panel),
                route: model.route_goes_through(member.map_id()),
                waits: model.waits.of(member.map_id()),
            },
        };
        let ours_in = |system, is_unsure| Stay {
            system,
            is_unsure,
            peer: None,
        };
        let mut stays = BTreeMap::new();
        let mut ours = BTreeSet::new();
        for (c, presence) in placed.current_presence(&list) {
            ours.insert(c.id);
            if !placed.waiting.contains_key(&c.id) && presence.online {
                let system = presence.solar_system_id.map(SystemId);
                stays.extend(system.map(|system| (c.id, ours_in(system, false))));
            }
        }
        stays.extend(peers_stays(member, &ours));
        placed.stays = stays;
        if placed.waiting.is_empty() {
            return placed;
        }
        // Those with a held jump that count, by where each may be.
        let is_online = |id: &u64| {
            let heard = model.heard.get(id);
            ours.contains(id) && heard.is_some_and(|h| h.presence.online)
        };
        let mut held = placed.waiting.clone();
        held.retain(|id, _| is_online(id));
        for (id, jump) in &held {
            placed.stays.insert(*id, ours_in(jump.from, false));
        }
        let before = placed.chains();
        for (id, jump) in held {
            let Some(chain) = before.of(jump.to).filter(|chain| chain.is_showing()) else {
                continue;
            };
            if chain.is_anchored() {
                let is_new_there = !chain.systems.contains(&jump.from);
                placed.stays.insert(id, ours_in(jump.to, is_new_there));
            } else {
                placed.visiting.insert(id, jump);
            }
        }
        (placed.waiting).retain(|_, jump| !before.is_showing(jump.to));
        placed
    }

    /// The chains of `member`'s map, now `map`, and which of them show on its
    /// view. What the shell asks of what is showing, it asks here.
    pub(super) fn chains(&self, model: &Model, member: &Member, map: &MapState) -> Chains {
        self.placed(model, member, Some(map)).chains()
    }

    /// The systems that an edit made here hid (D24 of #745), with `member`'s
    /// map as it was `before` the edit and as it is `after`.
    fn hidden_by(
        &self,
        model: &Model,
        member: &Member,
        before: &MapState,
        after: &MapState,
    ) -> Hidden {
        // The routes in `model` can be from before the edit or after it.
        let chains = |map| {
            let mut placed = self.placed(model, member, Some(map));
            placed.kept.route = model.route_would_go_through(member.map_id(), map);
            placed.chains()
        };
        let after = chains(after);
        let systems = after.hidden_since(&chains(before));
        Hidden {
            until_panel_closes: !systems.is_empty() && after.panel_keeps(&systems),
            systems,
        }
    }

    /// [`Shared::hidden_by`], and clears the selection of `member`'s map if
    /// the selected system is one of them.
    pub(super) fn hide(
        &self,
        model: &mut Model,
        member: &Member,
        before: &MapState,
        after: &MapState,
    ) -> Hidden {
        let hidden = self.hidden_by(model, member, before, after);
        let went = |system| hidden.systems.contains(&system);
        self.deselect_hidden(model, member, after, went);
        hidden
    }

    /// What the view of `member`'s map, now `map`, takes from presence.
    pub(super) fn view_presence(
        &self,
        model: &Model,
        member: &Member,
        map: &MapState,
    ) -> map_view::FromPresence {
        let placed = self.placed(model, member, Some(map));
        map_view::FromPresence {
            selected: placed.selected(),
            followed: self.followed_character(&placed),
            online: placed.online(),
            visited: placed.visiting.values().map(|jump| jump.to).collect(),
            kept: placed.kept,
        }
    }

    /// Whether the active map's view has to be built again because presence
    /// changed what it shows, and nothing is having it built yet (D47 of
    /// #745).
    pub(super) fn is_view_outdated(&self, model: &Model) -> bool {
        if self.wakes.view_is_coming() {
            return false;
        }
        let shown = model.built_view.as_ref();
        let Some(shown) = shown.filter(|view| model.active == Some(view.map)) else {
            return false;
        };
        self.active_member(model).is_some_and(|member| {
            let presence = self.view_presence(model, &member, &shown.state);
            shown.built.is_outdated(&shown.state, &presence)
        })
    }

    /// `member`, for an edit in `system` itself. If an online character
    /// keeps that system showing, the map may not have it: the edit then
    /// adds it or restores it (#607).
    pub(super) fn editing_in(&self, member: &Member, system: SystemId) -> Member {
        let model = self.model();
        let map = model.maps.get(&member.map_id());
        // Without a map there is nothing to edit yet.
        if map.is_some_and(|map| (self.chains(&model, member, map)).is_kept_by_character(system)) {
            member.adding(system, now())
        } else {
            member.clone()
        }
    }

    /// The character that `placed`'s map follows, named, as its view shows it.
    pub(super) fn followed_character(
        &self,
        placed: &Placed<'_>,
    ) -> Option<topic::FollowedCharacter> {
        let (id, system) = placed.followed()?;
        let name = self
            .characters
            .list()
            .into_iter()
            .find(|c| c.id == id)?
            .name;
        Some(topic::FollowedCharacter {
            system: system.0,
            name,
        })
    }

    /// Clears the selection of `member`'s map, now `map`, if what is selected
    /// isn't showing since an edit made here: it was picked by hand, or
    /// `went` says that the edit took it off the view. The system of a
    /// followed character may not have shown before either.
    pub(super) fn deselect_hidden(
        &self,
        model: &mut Model,
        member: &Member,
        map: &MapState,
        went: impl Fn(SystemId) -> bool,
    ) {
        let id = member.map_id();
        let is_hidden = {
            let placed = self.placed(model, member, Some(map));
            let is_picked = model.selected.contains_key(&id);
            (placed.selected()).is_some_and(|selected| {
                (is_picked || went(selected)) && !placed.chains().is_showing(selected)
            })
        };
        if is_hidden {
            model.selected.insert(id, Selection::Cleared);
        }
    }
}

/// The systems that an edit hid, for its undo toast (D24 of #745).
#[derive(Debug, Default)]
pub(super) struct Hidden {
    pub(super) systems: BTreeSet<SystemId>,
    /// An open panel still keeps all of them on this member's view.
    pub(super) until_panel_closes: bool,
}

/// Where a map shows the characters, ours and its peers', worked out by
/// [`Shared::placed`]. Everything that depends on where a character is goes
/// through this.
pub(super) struct Placed<'a> {
    model: &'a Model,
    member: &'a Member,
    map: Option<&'a MapState>,
    /// The held jumps whose new system isn't showing, by character ID: the
    /// character is still shown in the old one (M1 to M3 of #541).
    waiting: BTreeMap<u64, HeldJump>,
    /// The held jumps of online characters whose new system shows without an
    /// anchor, by character ID: the character is shown there, but counts in the
    /// old one.
    visiting: BTreeMap<u64, HeldJump>,
    /// Where each online character counts (D5 of #745), by character ID: any
    /// member's, stale or not, but for ours whose login has expired. Where a
    /// peer's is isn't known here if it hides that.
    stays: BTreeMap<u64, Stay>,
    /// What keeps chains without an anchor on the map's view.
    kept: Kept,
}

impl Placed<'_> {
    /// The map's chains, and which of them show for these characters.
    pub(super) fn chains(&self) -> Chains {
        self.map.map_or_else(Chains::default, |map| {
            chains(map, &self.online()).with_kept(map, &self.kept)
        })
    }

    /// The systems with an online character in them that counts.
    fn online(&self) -> BTreeSet<SystemId> {
        self.stays.values().map(|stay| stay.system).collect()
    }

    pub(super) fn into_stays(self) -> BTreeMap<u64, Stay> {
        self.stays
    }

    /// The systems with an online character in them that count for imports
    /// (D38 of #745), given our characters, `list`. One of ours whose location
    /// is hidden from the map doesn't, not even here: the import would give it
    /// away.
    pub(super) fn online_for_imports(
        &self,
        list: &[polarized_esi::CharacterState],
    ) -> BTreeSet<SystemId> {
        let mut systems = BTreeSet::new();
        let mut ours = BTreeSet::new();
        for (c, presence) in self.counting_presence(list) {
            ours.insert(c.id);
            if presence.online && self.member.presence_shown(c.id).location {
                systems.extend(presence.solar_system_id.map(SystemId));
            }
        }
        let peers = peers_stays(self.member, &ours);
        systems.extend(peers.values().map(|stay| stay.system));
        systems
    }

    /// The held jump that our character `id` waits for, still shown in the
    /// system it left.
    pub(super) fn held_off(&self, id: u64) -> Option<HeldJump> {
        self.waiting.get(&id).copied()
    }

    /// What our character `id` was last seen doing, where the map shows it.
    fn heard(&self, id: u64) -> Option<Heard> {
        let mut heard = self.model.heard.get(&id)?.clone();
        if let Some(held) = self.held_off(id) {
            heard.presence.solar_system_id = Some(held.from.0);
        }
        Some(heard)
    }

    /// Those of our characters, `list`, that are switched on for the map and
    /// whose presence is known and current.
    ///
    /// That of a character whose login has expired isn't: it is never polled
    /// again, so its last location would read as current for good (#61). One
    /// with an ESI error is polled again soon.
    pub(super) fn current_presence<'l>(
        &'l self,
        list: &'l [polarized_esi::CharacterState],
    ) -> impl Iterator<Item = (&'l polarized_esi::CharacterState, polarized_esi::Presence)> {
        list.iter()
            .filter(|c| self.member.is_switched_on(c.id))
            .filter(|c| c.status != CharacterStatus::TokenExpired)
            .filter_map(|c| Some((c, self.heard(c.id)?.presence)))
    }

    /// The same, with each character where it counts as an anchor. That is what
    /// peers are told too: what keeps a chain on this member's view mustn't
    /// have it show on theirs.
    fn counting_presence<'l>(
        &'l self,
        list: &'l [polarized_esi::CharacterState],
    ) -> impl Iterator<Item = (&'l polarized_esi::CharacterState, polarized_esi::Presence)> {
        self.current_presence(list).map(|(c, mut presence)| {
            if let Some(held) = self.visiting.get(&c.id) {
                presence.solar_system_id = Some(held.from.0);
            }
            (c, presence)
        })
    }

    /// Where each of our characters that are switched on for the map and
    /// [playing](Heard::is_playing) is, by character ID: the ones whose system
    /// is known.
    fn our_systems(&self) -> impl Iterator<Item = (u64, SystemId)> + '_ {
        let ids = self.model.heard.keys().copied();
        ids.filter(|id| self.member.is_switched_on(*id))
            .filter_map(|id| Some((id, self.heard(id)?)))
            .filter(|(_, heard)| heard.is_playing)
            .filter_map(|(id, heard)| Some((id, SystemId(heard.presence.solar_system_id?))))
    }

    /// The character that the map's selection follows, by ID, and its system:
    /// of our characters that are switched on for the map and
    /// [playing](Heard::is_playing), the one that jumped most recently. A
    /// held jump counts from when it was read (M4 of #541).
    pub(super) fn followed(&self) -> Option<(u64, SystemId)> {
        self.our_systems()
            .map(|(id, system)| (self.model.last_jump.get(&id), Reverse(id), system))
            .max()
            .map(|(_, Reverse(id), system)| (id, system))
    }

    /// Whether one of our characters that are switched on for the map and
    /// [playing](Heard::is_playing) is in `system`. Other members' presence
    /// doesn't count.
    pub(super) fn has_character_in(&self, system: SystemId) -> bool {
        self.our_systems().any(|(_, at)| at == system)
    }

    /// The map's selected system, showing or not: the one picked by hand, or
    /// else the system of the character it follows.
    pub(super) fn selected(&self) -> Option<SystemId> {
        match self.model.selected.get(&self.member.map_id()) {
            Some(Selection::Picked(system)) => Some(*system),
            Some(Selection::Cleared) => None,
            None => self.followed().map(|(_, system)| system),
        }
    }
}

/// Where `member`'s peers have online characters, by character ID, as far as
/// they say. One of `ours`, also logged in elsewhere, counts where we have it.
fn peers_stays(member: &Member, ours: &BTreeSet<u64>) -> BTreeMap<u64, Stay> {
    let mut stays = BTreeMap::new();
    for peer in member.presence().borrow().iter() {
        let c = &peer.character;
        if let Some(system) = c.system.known().copied()
            && c.online
            && !ours.contains(&c.character_id)
        {
            let stay = Stay {
                system,
                is_unsure: false,
                peer: Some(peer.peer.clone()),
            };
            stays.insert(c.character_id, stay);
        }
    }
    stays
}

impl Model {
    /// Character `id` was online in map `map` at `at`.
    pub(super) fn saw(&mut self, map: MapId, id: u64, at: Timestamp) {
        let last = self.last_seen.entry((map, id)).or_insert(at);
        *last = at.max(*last);
    }

    /// Who isn't online in map `map`, whose presence is `characters`, by
    /// name: its roster, and the characters reported offline.
    fn offline(&self, map: MapId, characters: &[PresenceEntry]) -> Vec<OfflineCharacter> {
        let online: BTreeSet<u64> = characters
            .iter()
            .filter(|c| c.online)
            .map(|c| c.character_id.0)
            .collect();
        let roster = self.maps.get(&map).into_iter().flat_map(|m| &m.roster);
        // Presence first: its names are current, the roster's are from when
        // the character joined.
        let reported = characters
            .iter()
            .map(|c| (c.character_id.0, &c.name, None))
            .chain(roster.map(|e| (e.character_id, &e.name, Some(UtcMillis(e.joined_at.0)))));
        let mut offline: BTreeMap<u64, OfflineCharacter> = BTreeMap::new();
        for (id, name, joined_at) in reported.filter(|(id, ..)| !online.contains(id)) {
            let entry = offline.entry(id).or_insert_with(|| OfflineCharacter {
                character_id: CharacterId(id),
                name: name.clone(),
                joined_at,
                last_seen_at: self.last_seen.get(&(map, id)).map(|at| UtcMillis(at.0)),
            });
            // Two members' character: it joined with the first.
            entry.joined_at = match (entry.joined_at, joined_at) {
                (Some(a), Some(b)) => Some(UtcMillis(a.0.min(b.0))),
                (a, b) => a.or(b),
            };
        }
        let mut offline: Vec<_> = offline.into_values().collect();
        offline.sort_by_cached_key(|c| (c.name.to_lowercase(), c.character_id.0));
        offline
    }
}

/// Pushes `presence` whenever it differs from the last push, at most once
/// every `interval`, unless a held jump was settled.
pub(super) async fn push_presence<S: Sink>(shared: Arc<Shared<S>>, interval: Duration) {
    loop {
        shared.wakes.presence_changed().await;
        let (pushed, wanted_at_once) = {
            let mut model = shared.model();
            let presence = shared.presence_topic(&model);
            let changed = model.pushed_presence.as_ref() != Some(&presence);
            // An online character shows its chain, so the view follows
            // presence (#400, #607). Checked even when the topic is as last
            // pushed: the view may have been built from presence since.
            if let Some(active) = model.active
                && shared.is_view_outdated(&model)
            {
                shared.changed(&model, Change::Shown(active));
            }
            if changed {
                shared.sink.emit(&presence);
                model.pushed_presence = Some(presence);
            }
            // With the model still locked, so that none is missed.
            (changed, shared.wakes.presence_wanted_at_once())
        };
        if pushed {
            // A change during the sleep leaves a permit, so the next
            // `presence_changed()` returns at once.
            let _ = tokio::time::timeout(interval, wanted_at_once).await;
        }
    }
}

/// What a map's peers could be told about one of our characters: where it
/// is and what it flies, only while it is online and once known. The map's
/// member leaves out what the character's presence shown hides.
fn shared_presence(
    character_id: u64,
    name: &str,
    presence: &polarized_esi::Presence,
) -> CharacterPresence {
    fn known<T>(value: Option<T>, online: bool) -> Reported<T> {
        match value.filter(|_| online) {
            Some(value) => Reported::Known(value),
            None => Reported::Unknown,
        }
    }
    let online = presence.online;
    CharacterPresence {
        character_id,
        name: name.to_owned(),
        online,
        system: known(presence.solar_system_id.map(SystemId), online),
        ship: known(
            presence.ship_type_id.map(|type_id| Ship {
                type_id,
                name: Some(presence.ship_name.clone().unwrap_or_default()),
            }),
            online,
        ),
    }
}
