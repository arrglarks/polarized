//! ESI polling, auto-mapping jumps, the `presence` topic and the character
//! a map's selection follows.

use super::*;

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
    /// Polls ESI as at `at`, records each jump in every map its character
    /// is switched on for, and pushes the `characters` topic if a status
    /// changed.
    pub(super) async fn poll(&self, at: SystemTime) {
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
    pub(super) fn presence_topic(&self, model: &Model) -> topic::Presence {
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
    pub(super) fn followed_system(&self, model: &Model, member: &Member) -> Option<SystemId> {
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
    pub(super) fn selected(&self, model: &Model, member: &Member) -> Option<SystemId> {
        match model.selected.get(&member.map_id()) {
            Some(Selection::Picked(system)) => Some(*system),
            Some(Selection::Cleared) => None,
            None => self.followed_system(model, member),
        }
    }
}

/// Pushes `presence` whenever it differs from the last push, at most once
/// every [`PRESENCE_INTERVAL`].
pub(super) async fn push_presence<S: Sink>(shared: Arc<Shared<S>>) {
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
