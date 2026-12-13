//! Characters: SSO logins, the `characters` topic and each character's
//! per-map switches, including the one-time confirmation before a character
//! is shared between maps.

use super::*;

impl<S: Sink> Shell<S> {
    /// The `characters` topic's current value.
    pub fn get_characters(&self) -> topic::Characters {
        self.shared.characters_topic(&self.model())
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
        map_id: UiMapId,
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
        self.shared.set_switch(&member, id, on).await?;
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

    /// Logs a character in through EVE SSO in the system browser. Its refresh
    /// token goes in the OS keychain, its ID and name in installation data.
    /// Logging in a character that is already listed renews its login.
    ///
    /// A character new to this installation is left switched on in exactly
    /// one map: the first it is on in (active map first), or else the active
    /// map. It never becomes a shared character by logging in.
    pub async fn login_character(&self) -> Result<CharacterEntry, CommandError> {
        let expired: Vec<u64> = self
            .shared
            .characters
            .list()
            .into_iter()
            .filter(|c| c.status == CharacterStatus::TokenExpired)
            .map(|c| c.id)
            .collect();
        let logged_in = self.shared.characters.login().await?;
        if expired.contains(&logged_in.id) {
            // Where it was before its login expired is out of date: it
            // isn't shown or shared again until it is polled (#61).
            self.shared.poller.forget(logged_in.id).await;
            self.model().heard.remove(&logged_in.id);
        }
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
        self.shared.presence_may_have_changed();
        Ok(entry)
    }

    /// Cancels the login in progress, whether it is waiting for the browser
    /// or for the OS keychain: it fails with `Cancelled`, and nothing is
    /// stored or listed. `false` if no login was running.
    pub fn cancel_login(&self) -> bool {
        self.shared.characters.cancel_login()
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
        self.shared.presence_may_have_changed();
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
        // A login found expired is no longer shared with peers (#61).
        self.shared.presence_may_have_changed();
    }

    /// Leaves `character` switched on in exactly one map, if there are any:
    /// the first it is on in, active map first, or else the active map.
    pub(super) async fn switch_on_in_one_map(&self, character: u64) -> Result<(), CommandError> {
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

    pub(super) fn push_characters(&self) {
        self.shared.push_characters(&self.model());
    }
}

impl<S: Sink> Shared<S> {
    /// Switches `character` on or off for `member`'s map and pushes what
    /// that changes: the one local switch path, for the command and for a
    /// character a gated map's re-check found outside its policy.
    pub(super) async fn set_switch(
        &self,
        member: &Member,
        character: u64,
        on: bool,
    ) -> Result<(), MemberError> {
        member.set_switch(character, on).await?;
        self.push_characters(&self.model());
        self.view_changed.notify_one();
        self.presence_may_have_changed();
        Ok(())
    }

    /// The `characters` topic, with switches in the order of `model`'s maps.
    pub(super) fn characters_topic(&self, model: &Model) -> topic::Characters {
        topic::Characters {
            characters: self
                .characters
                .list()
                .into_iter()
                .map(|c| self.entry(model, c))
                .collect(),
            login: self.characters.login_phase().map(Into::into),
        }
    }

    pub(super) fn entry(&self, model: &Model, c: polarized_esi::CharacterState) -> CharacterEntry {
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
    pub(super) fn push_characters(&self, model: &Model) {
        self.sink.emit(&self.characters_topic(model));
    }
}

/// Pushes the `characters` topic whenever the login phase changes.
pub(super) async fn push_login_phase<S: Sink>(shared: Arc<Shared<S>>) {
    let mut phase = shared.characters.watch_login_phase();
    while phase.changed().await.is_ok() {
        shared.push_characters(&shared.model());
    }
}

pub(super) fn unknown_character(id: u64) -> CommandError {
    CommandError::new(
        ErrorKind::UnknownCharacter,
        format!("character {id} isn't logged in"),
    )
}
