//! The characters' jump sources, which decide from their logs and ESI which
//! changes of system are jumps (#541): telling them what was learned, and
//! applying what they make of it. The jumps they hold are kept here.

use super::*;

use polarized_eve_logs::{Input, Outcome, Settlement};

/// A character's last jump or respawn. The higher is the more recent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct LastJump {
    /// Counts those of all characters.
    pub(super) number: u64,
    /// When Polarized learned of it.
    pub(super) at: SystemTime,
}

/// A character's change of system that may have been a respawn, not settled
/// yet.
#[derive(Debug, Clone, Copy)]
pub(super) struct HeldJump {
    pub(super) from: SystemId,
    pub(super) to: SystemId,
}

impl<S: Sink> Shared<S> {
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
    /// shows the character (see [`Shared::placed`]).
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
        self.renew_waits(&mut model, Some(timestamp(at)));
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
}

impl Model {
    /// The held jump of each of our characters that has one and is switched on
    /// for `member`'s map, by character ID. Not that of a character which a
    /// new log file has moved elsewhere, which settles nothing (J2 of #541).
    pub(super) fn held_jumps(&self, member: &Member) -> BTreeMap<u64, HeldJump> {
        let is_there = |id: &u64, held: &HeldJump| {
            let heard = self.heard.get(id);
            heard.is_some_and(|h| h.presence.solar_system_id == Some(held.to.0))
        };
        (self.held.iter())
            .filter(|(id, held)| member.is_switched_on(**id) && is_there(id, held))
            .map(|(id, held)| (*id, *held))
            .collect()
    }

    /// `character`'s held jump to `system` turned out as `how`, and has been
    /// recorded if it was a jump.
    fn jump_settled(&mut self, character: u64, system: SystemId, how: Settlement) {
        self.held.remove(&character);
        let is_it = |id, to| (id, to) == (character, system);
        self.stop_waiting_for(is_it, how == Settlement::Dropped);
    }

    /// Forgets the held jumps of characters that aren't `listed` any more, as
    /// nothing settles them now.
    pub(super) fn forget_held_jumps(&mut self, listed: impl Fn(u64) -> bool) {
        self.held.retain(|id, _| listed(*id));
        self.stop_waiting_for(|id, _| !listed(id), false);
    }
}
