//! ESI polling, applying what the characters' jump sources make of it, the
//! `presence` topic and the character a map's selection follows.

use super::*;

use polarized_eve_logs::{Input, Outcome, Settlement};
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

    /// Tells the characters' jump sources what was learned about them at
    /// `at`, by character ID and in order, and applies what they make of it.
    /// `statuses` says whether a character's status may have changed too.
    pub(super) async fn tell(
        &self,
        learned: impl IntoIterator<Item = (u64, Input)>,
        statuses: bool,
        at: SystemTime,
    ) {
        let mut sources = self.jump_sources.lock().await;
        let mut outcomes = Vec::new();
        let learned = Vec::from_iter(learned);
        for of_one in learned.chunk_by(|(a, _), (b, _)| a == b) {
            let id = of_one[0].0;
            let inputs: Vec<Input> = of_one.iter().map(|(_, input)| *input).collect();
            let heard = sources.entry(id).or_default().hear_all(&inputs, at);
            outcomes.extend(heard.into_iter().map(|outcome| (id, outcome)));
        }
        self.apply(&mut sources, &outcomes, statuses, at).await;
    }

    /// Lets the characters' jump sources know that it is `at`, and applies
    /// what they make of it: a jump isn't held for ever, and a log that ESI
    /// contradicts isn't believed for ever (H4 and C2 of #541).
    pub(super) async fn tick_jump_sources(&self, at: SystemTime) {
        let mut sources = self.jump_sources.lock().await;
        let mut outcomes = Vec::new();
        let mut changed = false;
        for (id, source) in sources.iter_mut() {
            let before = (source.location(), source.source());
            let heard = source.hear(Input::Tick, at);
            // A character can move without an outcome.
            changed |= !heard.is_empty() || (source.location(), source.source()) != before;
            outcomes.extend(heard.into_iter().map(|outcome| (*id, outcome)));
        }
        // Mostly nothing: then there is nothing to push either.
        if changed {
            self.apply(&mut sources, &outcomes, false, at).await;
        }
    }

    /// Applies what became of our characters: records each jump in every
    /// map its character is switched on for, then moves the characters and
    /// the selected systems and pushes what shows them. A respawn isn't a
    /// way through space: it is never recorded, but the selection still
    /// follows it. A change that may be either is held: it is recorded once
    /// it is settled as a jump, and until then each map decides where it
    /// shows the character (see [`Model::heard_on`]).
    ///
    /// `outcomes` are by character ID, in the order they happened, and
    /// `sources` are the locked jump sources they came from. `statuses` says
    /// whether a character's status may have changed too.
    async fn apply(
        &self,
        sources: &mut BTreeMap<u64, JumpSource>,
        outcomes: &[(u64, Outcome)],
        statuses: bool,
        at: SystemTime,
    ) {
        for (id, outcome) in outcomes {
            match *outcome {
                Outcome::Jumped { from, to, at }
                | Outcome::Settled {
                    from,
                    to,
                    how: Settlement::Jumped { at },
                } => self.record_jump(*id, from, to, timestamp(at)).await,
                Outcome::Respawned { .. } | Outcome::Held { .. } | Outcome::Settled { .. } => {}
            }
        }
        let list = self.characters.list();
        let listed = |id: &u64| list.iter().any(|c| c.id == *id);
        sources.retain(|id, _| listed(id));
        let mut model = self.model();
        let shown_before = self.jump_sources_shown(&model);
        model.shown_sources = (sources.iter())
            .map(|(id, source)| (*id, source.shown_source()))
            .collect();
        for (id, outcome) in outcomes {
            match *outcome {
                Outcome::Settled { to, how, .. } => {
                    model.jump_settled(*id, to, how);
                    // The selection followed when the change was read (M4,
                    // M5 of #541).
                    continue;
                }
                Outcome::Held { from, to } => {
                    model.held.insert(*id, HeldJump { from, to });
                }
                Outcome::Jumped { .. } | Outcome::Respawned { .. } => {}
            }
            // The selection follows the character again.
            model.jumps_seen += 1;
            let number = model.jumps_seen;
            model.last_jump.insert(*id, LastJump { number, at });
            for member in self.installation.members() {
                if member.is_switched_on(*id) {
                    model.selected.remove(&member.map_id());
                }
            }
        }
        model.heard.retain(|id, _| listed(id));
        model.forget_held_jumps(|id| listed(&id));
        model.last_jump.retain(|id, _| listed(id));
        let mut moved = !outcomes.is_empty();
        for c in &list {
            let Some(mut presence) = self.poller.presence(c.id) else {
                continue;
            };
            presence.solar_system_id = (sources.get(&c.id))
                .and_then(JumpSource::location)
                .map(|system| system.0);
            let asked_online_at = self.poller.asked_online_at(c.id);
            let has_jumped_since =
                (model.last_jump.get(&c.id)).is_some_and(|jump| Some(jump.at) >= asked_online_at);
            let is_playing = presence.online || has_jumped_since;
            let before = model.heard.get(&c.id);
            let same = before.filter(|h| h.presence == presence);
            if same.is_none_or(|h| h.is_playing != is_playing) {
                let at = same.map_or(at, |h| h.at);
                let heard = Heard {
                    presence,
                    at,
                    is_playing,
                };
                model.heard.insert(c.id, heard);
                moved = true;
            }
        }
        for c in list.iter().filter(|c| c.status == CharacterStatus::Ok) {
            if !model.heard.get(&c.id).is_some_and(|h| h.presence.online) {
                continue;
            }
            for member in self.installation.members() {
                if member.is_switched_on(c.id) {
                    model.saw(member.map_id(), c.id, timestamp(at));
                }
            }
        }
        let statuses = statuses || self.jump_sources_shown(&model) != shown_before;
        let settled = (outcomes.iter()).any(|(_, o)| matches!(o, Outcome::Settled { .. }));
        let polled = Change::Polled {
            statuses,
            moved,
            settled,
        };
        self.changed(&model, polled);
    }

    /// Records character `id`'s jump from `from` to `to` at `at` in every
    /// map it is switched on for.
    async fn record_jump(&self, id: u64, from: SystemId, to: SystemId, at: Timestamp) {
        for member in self.installation.members() {
            if !member.is_switched_on(id) {
                continue;
            }
            let recorded = match member.record_jump(from, to, at, Sde::embedded()).await {
                // Only this installation, the jumper's, asks.
                Ok(Some(mapped)) => {
                    // A new hole, before the character is seen to have
                    // moved: it would be off the map for a moment, and its
                    // kill warnings would come and go. Through one already
                    // on the map, collapsed or not, nothing was written, and
                    // reading it again would push the view twice.
                    if !mapped.was_connected {
                        self.map_changed(&member).await;
                    }
                    self.ask_after_jump(&member, from, to, at, mapped).await
                }
                Ok(None) => Ok(()),
                Err(e) => Err(e),
            };
            if let Err(e) = recorded {
                self.sink.emit(&Notice::BackgroundFailure {
                    message: format!("a jump couldn't be added to the map: {e}"),
                });
            }
        }
    }

    /// Shares each map's switched-on characters with its peers (the member
    /// sends only changes).
    pub(super) fn share_presence(&self, model: &Model) {
        let list = self.characters.list();
        for member in self.installation.members() {
            let map = model.maps.get(&member.map_id());
            let ours = current_presence(&list, model, &member, map)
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
        let map = model.maps.get(&member.map_id());
        let characters = self.presence_characters(model, &member, map);
        topic::Presence {
            map_id: Some(member.map_id().into()),
            offline: model.offline(member.map_id(), &characters),
            characters,
        }
    }

    /// The characters the `presence` topic lists for `member`'s map, `map`,
    /// when it is the active map.
    pub(super) fn presence_characters(
        &self,
        model: &Model,
        member: &Member,
        map: Option<&MapState>,
    ) -> Vec<PresenceEntry> {
        let mut characters: Vec<PresenceEntry> = self
            .characters
            .list()
            .into_iter()
            .filter(|c| member.is_switched_on(c.id))
            .filter_map(|c| {
                let Heard { presence, at, .. } = model.heard_on(c.id, map)?;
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

    /// The character that the selection of `member`'s map, `map`, follows, by
    /// ID, and its system: of our characters that are switched on for the map
    /// and [playing](Heard::is_playing), the one that jumped most recently. A
    /// held jump counts from when it was read (M4 of #541).
    pub(super) fn followed(
        &self,
        model: &Model,
        member: &Member,
        map: Option<&MapState>,
    ) -> Option<(u64, SystemId)> {
        our_systems(model, member, map)
            .map(|(id, system)| (model.last_jump.get(&id), Reverse(id), system))
            .max()
            .map(|(_, Reverse(id), system)| (id, system))
    }

    /// The followed character of `member`'s map, `map`, named, as its view
    /// shows it.
    pub(super) fn followed_character(
        &self,
        model: &Model,
        member: &Member,
        map: Option<&MapState>,
    ) -> Option<topic::FollowedCharacter> {
        let (id, system) = self.followed(model, member, map)?;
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

    /// Whether one of our characters that are switched on for `member`'s map,
    /// `map`, and [playing](Heard::is_playing) is in `system`. Other members'
    /// presence doesn't count.
    pub(super) fn has_character_in(
        &self,
        model: &Model,
        member: &Member,
        map: Option<&MapState>,
        system: SystemId,
    ) -> bool {
        our_systems(model, member, map).any(|(_, at)| at == system)
    }

    /// The selected system of `member`'s map, `map`: the one picked by hand,
    /// or else the system of the character it follows.
    pub(super) fn selected(
        &self,
        model: &Model,
        member: &Member,
        map: Option<&MapState>,
    ) -> Option<SystemId> {
        match model.selected.get(&member.map_id()) {
            Some(Selection::Picked(system)) => Some(*system),
            Some(Selection::Cleared) => None,
            None => self.followed(model, member, map).map(|(_, system)| system),
        }
    }

    /// Clears the selection of `member`'s map, now `map`, if `system`, which
    /// left the view, is selected.
    pub(super) fn deselect(
        &self,
        model: &mut Model,
        member: &Member,
        map: &MapState,
        system: SystemId,
    ) {
        if self.selected(model, member, Some(map)) == Some(system) {
            model.selected.insert(member.map_id(), Selection::Cleared);
        }
    }
}

impl Model {
    /// What character `id` was last seen doing, as `map`, one of its maps as
    /// last read, shows it: while its jump is held and the new system isn't
    /// on the map, still in the old one (M1 to M3 of #541). `map` is `None`
    /// until it has arrived.
    ///
    /// Everything that depends on where a character is goes through this.
    /// The map's document alone moves the character too, so whoever changes
    /// [`maps`](Self::maps) says so (see [`Change::Document`]).
    fn heard_on(&self, id: u64, map: Option<&MapState>) -> Option<Heard> {
        let mut heard = self.heard.get(&id)?.clone();
        if let Some(held) = self.held_off(id, map) {
            heard.presence.solar_system_id = Some(held.from.0);
        }
        Some(heard)
    }

    /// The held jump that character `id` waits for on `map`, still shown in
    /// the system it left. `None` once the new system is on the map, or if a
    /// new log file has moved the character elsewhere, which settles nothing
    /// (J2 of #541).
    pub(super) fn held_off(&self, id: u64, map: Option<&MapState>) -> Option<HeldJump> {
        let held = *self.held.get(&id)?;
        let is_there = self.heard.get(&id)?.presence.solar_system_id == Some(held.to.0);
        let is_on_map = map.is_some_and(|map| is_drawn(map, held.to));
        (is_there && !is_on_map).then_some(held)
    }

    /// Character `id` was online in map `map` at `at`.
    fn saw(&mut self, map: MapId, id: u64, at: Timestamp) {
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

/// Whether `system` has a card on `map`. A signed home may not have reached
/// the document yet: no card then.
pub(super) fn is_drawn(map: &MapState, system: SystemId) -> bool {
    map.systems.contains_key(&system) && map_view::on_view(map, system)
}

/// Those of our characters, `list`, that are switched on for `member`'s map,
/// `map`, and whose presence is known and current.
///
/// That of a character whose login has expired isn't: it is never polled
/// again, so its last location would read as current for good (#61). One
/// with an ESI error is polled again soon.
pub(super) fn current_presence<'a>(
    list: &'a [polarized_esi::CharacterState],
    model: &'a Model,
    member: &'a Member,
    map: Option<&'a MapState>,
) -> impl Iterator<Item = (&'a polarized_esi::CharacterState, polarized_esi::Presence)> {
    list.iter()
        .filter(|c| member.is_switched_on(c.id))
        .filter(|c| c.status != CharacterStatus::TokenExpired)
        .filter_map(move |c| Some((c, model.heard_on(c.id, map)?.presence)))
}

/// Where each of our characters that are switched on for `member`'s map,
/// `map`, and [playing](Heard::is_playing) is, by character ID: the ones whose
/// system is known.
pub(super) fn our_systems<'a>(
    model: &'a Model,
    member: &'a Member,
    map: Option<&'a MapState>,
) -> impl Iterator<Item = (u64, SystemId)> + 'a {
    let ours = model.heard.keys().filter(|id| member.is_switched_on(**id));
    ours.filter_map(move |id| Some((*id, model.heard_on(*id, map)?)))
        .filter(|(_, heard)| heard.is_playing)
        .filter_map(|(id, heard)| Some((id, SystemId(heard.presence.solar_system_id?))))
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
            // A dead end with an online character in it has a card of its
            // own, so the view follows presence (#400). Checked even when
            // the topic is as last pushed: the view may have been built
            // from presence since.
            if let Some(folding) = &model.folding
                && folding.is_outdated(model.active, &present(&presence.characters))
            {
                shared.changed(&model, Change::Shown(folding.map));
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

/// The systems with an online character in them among `characters`, as
/// the `presence` topic lists them: ours and peers', stale or not.
pub(super) fn present(characters: &[PresenceEntry]) -> BTreeSet<SystemId> {
    characters
        .iter()
        .filter(|c| c.online)
        .filter_map(|c| c.system_id.map(SystemId))
        .collect()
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
