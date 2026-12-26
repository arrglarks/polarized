//! Characters: SSO logins, the `characters` topic and each character's
//! per-map switches, including the one-time confirmation before a character
//! is shared between maps.

use super::*;
use crate::topic::CheckVerdict;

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
    ///
    /// For a gated map, the runtime decides whether the character may be
    /// switched on (see [`Member::set_switch`]). If not, nothing changes and
    /// the outcome says why ([`SwitchOutcome::NotOnAcl`],
    /// [`SwitchOutcome::NotAllowed`], [`SwitchOutcome::Unverifiable`],
    /// [`SwitchOutcome::NeedsGateLogin`]).
    /// Switching off the last character on a gated map disconnects from it,
    /// so it is only asked about ([`SwitchOutcome::NeedsLastOffConfirmation`]);
    /// [`switch_off_last_character`](Self::switch_off_last_character) does it.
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
        if member.policy().is_none() || on == member.is_switched_on(id) {
            return self.switch(&member, id, on).await;
        }
        let map = self.model().names.get(&member.map_id()).cloned();
        let map = map.unwrap_or_default();
        if on {
            self.switch_on_gated(&member, character, map).await
        } else if self.is_last_on(&member, id) {
            Ok(SwitchOutcome::NeedsLastOffConfirmation {
                character: character.name,
                map,
            })
        } else {
            self.switch(&member, id, false).await
        }
    }

    /// Switches `character` on for gated map `member`, named `map`: the
    /// runtime decides whether it may be ([`Member::set_switch`]), and this
    /// words the outcome and shows what it says about the character in the
    /// `characters` topic.
    async fn switch_on_gated(
        &self,
        member: &Member,
        character: polarized_esi::CharacterState,
        map: String,
    ) -> Result<SwitchOutcome, CommandError> {
        let id = character.id;
        let result = self.shared.set_switch(member, id, true).await;
        let verdict = match &result {
            // Refused on the way to the gate login, or after it.
            Ok(())
            | Err(
                SwitchError::NoGateLogin
                | SwitchError::GateLoginsUnreadable(_)
                | SwitchError::TooManyCharacters { .. },
            ) => Some(CheckVerdict::Passes),
            Err(SwitchError::NotAllowed) => Some(CheckVerdict::NotAllowed),
            Err(SwitchError::Unverifiable) => Some(CheckVerdict::Unverifiable),
            Err(SwitchError::NotOnAcl | SwitchError::Unchecked(_) | SwitchError::Member(_)) => None,
        };
        {
            let mut model = self.model();
            if let Some(verdict) = verdict {
                model.gate_checks.insert((member.map_id(), id), verdict);
            }
            match &result {
                Ok(()) => {
                    model.gate_logins.insert(id);
                }
                Err(SwitchError::NoGateLogin) => {
                    model.gate_logins.remove(&id);
                }
                Err(_) => {}
            }
            self.shared.changed(&model, Change::CharacterDetails);
        }
        let character = character.name;
        Ok(match result {
            Ok(()) => SwitchOutcome::Switched,
            Err(e @ SwitchError::NotOnAcl) => SwitchOutcome::NotOnAcl {
                character,
                map,
                reason: super::acl::sentence(&e.to_string()),
            },
            Err(SwitchError::NotAllowed) => SwitchOutcome::NotAllowed { character, map },
            Err(SwitchError::Unverifiable) => SwitchOutcome::Unverifiable { character, map },
            Err(SwitchError::Unchecked(e)) => {
                self.sink().emit(&unchecked(&e));
                SwitchOutcome::Unverifiable { character, map }
            }
            Err(SwitchError::NoGateLogin) => SwitchOutcome::NeedsGateLogin { character, map },
            Err(
                e @ (SwitchError::GateLoginsUnreadable(_)
                | SwitchError::TooManyCharacters { .. }
                | SwitchError::Member(_)),
            ) => return Err(e.into()),
        })
    }

    /// Sets which parts of `character_id`'s presence the other members of
    /// map `map_id` see (#401). It is a setting: it stays in this member's
    /// `map.json`, survives switching the character off, and never reaches
    /// the map. The character's jumps are mapped whatever it hides.
    pub async fn set_presence_shown(
        &self,
        character_id: CharacterId,
        map_id: UiMapId,
        shown: topic::PresenceShown,
    ) -> Result<(), CommandError> {
        let CharacterId(id) = character_id;
        let member = self.member(&map_id)?;
        if !self.character_ids().contains(&id) {
            return Err(unknown_character(id));
        }
        member.set_presence_shown(id, shown.into()).await?;
        self.shared.changed(&self.model(), Change::CharacterDetails);
        Ok(())
    }

    /// Switches `character_id` off for the gated map `map_id` though it is
    /// the last character switched on there, once the user has said yes to
    /// [`SwitchOutcome::NeedsLastOffConfirmation`]. This member then keeps
    /// its copy of the map but gets no new updates.
    pub async fn switch_off_last_character(
        &self,
        character_id: CharacterId,
        map_id: UiMapId,
    ) -> Result<SwitchOutcome, CommandError> {
        let CharacterId(id) = character_id;
        let member = self.member(&map_id)?;
        if !self.character_ids().contains(&id) {
            return Err(unknown_character(id));
        }
        self.switch(&member, id, false).await
    }

    /// Runs `character_id`'s gate login (ADR 0014): a second EVE SSO login
    /// with no scopes, which proves the character to members of gated maps
    /// and grants no access. It is kept in the OS keychain apart from the
    /// character's tracking login. The `characters` topic's `login` follows
    /// it like any login.
    pub async fn gate_login_character(
        &self,
        character_id: CharacterId,
    ) -> Result<(), CommandError> {
        let CharacterId(id) = character_id;
        if !self.character_ids().contains(&id) {
            return Err(unknown_character(id));
        }
        self.shared.characters.gate_login(id).await?;
        let mut model = self.model();
        model.gate_logins.insert(id);
        self.shared.changed(&model, Change::CharacterDetails);
        Ok(())
    }

    /// Sets the switch and tells the UI.
    async fn switch(
        &self,
        member: &Member,
        id: u64,
        on: bool,
    ) -> Result<SwitchOutcome, CommandError> {
        self.shared.set_switch(member, id, on).await?;
        Ok(SwitchOutcome::Switched)
    }

    /// Whether `id` is the only listed character switched on for `member`'s
    /// map.
    fn is_last_on(&self, member: &Member, id: u64) -> bool {
        self.character_ids()
            .into_iter()
            .filter(|c| member.is_switched_on(*c))
            .all(|c| c == id)
    }

    /// The IDs of the characters logged in on this installation.
    pub(super) fn character_ids(&self) -> Vec<u64> {
        self.shared
            .characters
            .list()
            .into_iter()
            .map(|c| c.id)
            .collect()
    }

    /// Checks `characters` against gated map `member`'s access policy now,
    /// through its affiliation cache, and shows the verdicts in the
    /// `characters` topic. Does nothing for an ungated map. A cache that
    /// can't be read or saved is reported as a background failure.
    pub(super) async fn check_gate_characters(&self, member: &Member, characters: &[u64]) {
        if characters.is_empty() {
            return;
        }
        let lookup = EsiAffiliations(&*self.shared.poller);
        let checked = match member
            .check_affiliations(&lookup, characters, SystemTime::now())
            .await
        {
            Ok(Some(checked)) => checked,
            Ok(None) => return,
            Err(e) => {
                self.sink().emit(&unchecked(&e));
                return;
            }
        };
        let mut model = self.model();
        for (id, check) in checked {
            let verdict = check.verdict.into();
            model.gate_checks.insert((member.map_id(), id), verdict);
        }
        self.shared.changed(&model, Change::CharacterDetails);
    }

    /// Checks `characters` against every gated map's access policy, and
    /// finds which of those switched on for one hold a gate login.
    async fn check_all_gated(&self, characters: &[u64]) {
        let gated: Vec<Member> = self
            .shared
            .installation
            .members()
            .into_iter()
            .filter(|m| m.policy().is_some())
            .collect();
        for member in &gated {
            self.check_gate_characters(member, characters).await;
        }
        for id in characters {
            if gated.iter().any(|m| m.is_switched_on(*id)) {
                self.shared.refresh_gate_login(*id).await;
            }
        }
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
    /// A character new to this installation is left switched on in at most
    /// one map: the first it is on in (active map first), or else the first
    /// ungated map (active map first): a gated map needs its check and gate
    /// login first. It never becomes a shared character by logging in.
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
            // Where ESI saw it before its login expired is out of date: it
            // isn't shown or shared again until it is polled (#61). Its
            // Local chat log was read all along.
            let mut sources = self.shared.jump_sources.lock().await;
            if let Some(source) = sources.get_mut(&logged_in.id) {
                source.forget_esi();
            }
            drop(sources);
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
            self.shared.changed(&self.model(), Change::CharacterDetails);
            return Err(e.into());
        }
        if !listed {
            self.switch_on_in_one_map(logged_in.id).await?;
        }
        self.check_all_gated(&[logged_in.id]).await;
        let model = self.model();
        self.shared
            .changed(&model, Change::Characters { map: None });
        Ok(self.shared.entry(&model, logged_in))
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
            model.forget_held_jumps(|listed| listed != id);
            model.last_jump.remove(&id);
            model.gate_logins.remove(&id);
            model.gate_checks.retain(|(_, c), _| *c != id);
            self.shared
                .changed(&model, Change::Characters { map: None });
        }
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
        // A login found expired is no longer shared with peers (#61).
        let checked = Change::Polled {
            statuses: true,
            moved: false,
            settled: false,
        };
        self.shared.changed(&self.model(), checked);
        self.check_all_gated(&self.character_ids()).await;
    }

    /// Leaves `character` switched on in at most one map:
    /// the first it is on in, active map first, or else the first ungated
    /// map (active map first). It is never switched on in a gated map here.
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
        // A gated map needs the character checked and its gate login
        // first (ADR 0014), so it is never switched on there here.
        let keep = maps
            .iter()
            .position(|m| m.is_switched_on(character))
            .or_else(|| maps.iter().position(|m| m.policy().is_none()));
        for (i, member) in maps.iter().enumerate() {
            let on = Some(i) == keep;
            // Written even if it is already on: that puts it on the roster
            // (ADR 0017), now that it has a name.
            if on || member.is_switched_on(character) {
                // Through the one switch path, so a gated map's live peers
                // hear of it (`GateForget`).
                self.shared.set_switch(member, character, on).await?;
            }
        }
        Ok(())
    }
}

impl<S: Sink> Shared<S> {
    /// Switches `character` on or off for `member`'s map and pushes what
    /// that changes.
    pub(super) async fn set_switch(
        &self,
        member: &Member,
        character: u64,
        on: bool,
    ) -> Result<(), SwitchError> {
        member.set_switch(character, on).await?;
        let map = Some(member.map_id());
        self.changed(&self.model(), Change::Characters { map });
        Ok(())
    }

    /// Asks the keychain whether `id` holds a gate login, for the
    /// `characters` topic, which is pushed if that changed. Keychain trouble
    /// changes nothing: it shows when the gate login is next needed.
    async fn refresh_gate_login(&self, id: u64) {
        let Ok(has) = self.characters.has_gate_login(id).await else {
            return;
        };
        let mut model = self.model();
        let changed = if has {
            model.gate_logins.insert(id)
        } else {
            model.gate_logins.remove(&id)
        };
        if changed {
            self.changed(&model, Change::CharacterDetails);
        }
    }

    /// The `characters` topic, with switches in the order of `model`'s maps.
    pub(super) fn characters_topic(&self, model: &Model) -> topic::Characters {
        let characters = self.characters.list();
        let gated_maps_without_character = model
            .in_order()
            .into_iter()
            .filter_map(|(id, _)| self.installation.member(id))
            .filter(|m| m.policy().is_some())
            .filter(|m| !characters.iter().any(|c| m.is_switched_on(c.id)))
            .map(|m| m.map_id().into())
            .collect();
        topic::Characters {
            characters: characters
                .into_iter()
                .map(|c| self.entry(model, c))
                .collect(),
            login: self.characters.login_phase().map(Into::into),
            gated_maps_without_character,
        }
    }

    /// What the `characters` topic says of each character's jump source, to
    /// tell whether a change to `model` changed it.
    pub(super) fn jump_sources_shown(&self, model: &Model) -> Vec<Option<topic::JumpSource>> {
        let list = self.characters.list();
        list.iter().map(|c| jump_source_shown(model, c)).collect()
    }

    pub(super) fn entry(&self, model: &Model, c: polarized_esi::CharacterState) -> CharacterEntry {
        let switches = model
            .in_order()
            .into_iter()
            .filter_map(|(id, _)| {
                let member = self.installation.member(id)?;
                let gated = member.policy().is_some();
                Some(MapSwitch {
                    map_id: id.into(),
                    on: member.is_switched_on(c.id),
                    presence_shown: member.presence_shown(c.id).into(),
                    gated,
                    check: model
                        .gate_checks
                        .get(&(id, c.id))
                        .copied()
                        .filter(|_| gated),
                })
            })
            .collect();
        CharacterEntry {
            character_id: CharacterId(c.id),
            gate_login: model.gate_logins.contains(&c.id),
            jump_source: jump_source_shown(model, &c),
            name: c.name,
            status: c.status.into(),
            switches,
        }
    }
}

/// What the `characters` topic says that `character`'s jumps are taken from
/// (N2 of #541). Nothing if its login has expired: nobody knows then whether
/// it is online.
fn jump_source_shown(
    model: &Model,
    character: &polarized_esi::CharacterState,
) -> Option<topic::JumpSource> {
    let heard = model.heard.get(&character.id)?;
    let is_online = heard.presence.online && character.status != CharacterStatus::TokenExpired;
    let has_folder = match model.eve_logs.status.as_ref()? {
        topic::LogStatus::Reading { .. } | topic::LogStatus::CantRead { .. } => true,
        topic::LogStatus::Looking | topic::LogStatus::NotFound => false,
    };
    let source = model.shown_sources.get(&character.id).copied();
    (is_online && has_folder).then(|| source.unwrap_or_default().into())
}

/// Pushes the `characters` topic whenever the login phase changes.
pub(super) async fn push_login_phase<S: Sink>(shared: Arc<Shared<S>>) {
    let mut phase = shared.characters.watch_login_phase();
    while phase.changed().await.is_ok() {
        shared.changed(&shared.model(), Change::CharacterDetails);
    }
}

/// Forgets each gate login that was found revoked when a gated map asked
/// for a gate token, and pushes the `characters` topic: the character stays
/// switched on, and the Characters menu asks for its gate login again.
///
/// The keychain is asked rather than trusted blindly, as the character may
/// have logged in again since. Keychain trouble shows when the gate login is
/// next needed.
pub(super) async fn forget_revoked_gate_logins<S: Sink>(shared: Arc<Shared<S>>) {
    let mut revoked = shared.characters.watch_gate_logins_revoked();
    loop {
        let ids: Vec<u64> = match revoked.recv().await {
            Ok(id) => vec![id],
            // Some were missed: ask about every one.
            Err(broadcast::error::RecvError::Lagged(_)) => {
                shared.model().gate_logins.iter().copied().collect()
            }
            Err(broadcast::error::RecvError::Closed) => return,
        };
        for id in ids {
            shared.refresh_gate_login(id).await;
        }
    }
}

/// The notice that a gated map's affiliation cache couldn't be used.
fn unchecked(e: &MemberError) -> Notice {
    Notice::BackgroundFailure {
        message: format!("characters couldn't be checked for a gated map: {e}"),
    }
}

pub(super) fn unknown_character(id: u64) -> CommandError {
    CommandError::new(
        ErrorKind::UnknownCharacter,
        format!("character {id} isn't logged in"),
    )
}
