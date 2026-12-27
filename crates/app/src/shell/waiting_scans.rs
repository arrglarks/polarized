//! Waiting scans: those pasted while a character's jump is held and its new
//! system isn't on the map yet (section 7 of #541).
//!
//! [`Shared::paste`] has a scan wait. The jump sources' outcomes say what
//! became of its jump, and any change to the map can put the system there:
//! both wake [`release_waiting_scans`], which lets the scan go in or says why
//! it doesn't.

use super::*;

use polarized_esi::CharacterState;

/// A scan that waits for the system that a held jump leads to. In memory
/// only (P3 of #541).
#[derive(Debug, Clone)]
pub(super) struct WaitingScan {
    /// Tells it from the others. They are numbered in the order they were
    /// pasted.
    number: u64,
    map: MapId,
    character: u64,
    character_name: String,
    /// Where its held jump leads. The character may go on from there while
    /// the scan waits: it is still a scan of this system (S87 of #541).
    system: SystemId,
    text: String,
    /// Once the jump isn't held any more: why the scan is ignored if the
    /// system isn't on the view by now.
    over: Option<String>,
}

impl WaitingScan {
    /// Whether it was pasted into map `map`.
    pub(super) fn is_for(&self, map: MapId) -> bool {
        self.map == map
    }

    /// Its jump isn't held any more: it doesn't wait any longer.
    /// `contradicted` says whether that is because ESI has the character
    /// elsewhere.
    fn give_up(&mut self, contradicted: bool) {
        let Self {
            character_name,
            system,
            ..
        } = self;
        let reason = if contradicted {
            let system = map_view::system_name(*system);
            format!("EVE's servers say {character_name} isn't in {system}.")
        } else {
            paste::not_on_map(*system).to_string()
        };
        self.over.get_or_insert(reason);
    }
}

impl Model {
    /// The held jumps that `is_over` picks, by character and the system each
    /// leads to, aren't held any more, and have been recorded if they are to
    /// be. The scans that wait for one don't wait any longer.
    /// `contradicted` says whether ESI has the character elsewhere.
    pub(super) fn stop_waiting_for(
        &mut self,
        is_over: impl Fn(u64, SystemId) -> bool,
        contradicted: bool,
    ) {
        for scan in &mut self.waiting_scans {
            if is_over(scan.character, scan.system) {
                scan.give_up(contradicted);
            }
        }
    }

    /// Takes waiting scan `number`. Whether it was still there: leaving the
    /// map drops it.
    fn stop_waiting(&mut self, number: u64) -> bool {
        let before = self.waiting_scans.len();
        self.waiting_scans.retain(|scan| scan.number != number);
        self.waiting_scans.len() < before
    }
}

impl<S: Sink> Shared<S> {
    /// The held jump that a scan pasted into `member`'s map, now `state`,
    /// has to wait for, and whose it is: that of the character that pastes
    /// follow, the one that jumped most recently, while the map shows it in
    /// the system it left.
    ///
    /// None after a selection made by hand since that jump: the scan is for
    /// what was selected then (P5 of #541). With several characters online
    /// it may be a scan of another one's system, which then goes into the
    /// wrong one. That is accepted (P4 and X13).
    pub(super) fn awaited_jump(
        &self,
        model: &Model,
        member: &Member,
        state: &MapState,
    ) -> Option<(CharacterState, HeldJump)> {
        if model.selected.contains_key(&member.map_id()) {
            return None;
        }
        let (id, _) = model.followed(member, Some(state))?;
        let jump = model.held_off(id, Some(state))?;
        let character = self.characters.list().into_iter().find(|c| c.id == id)?;
        Some((character, jump))
    }

    /// Lets the scan `text`, pasted into `map`, wait for the held `jump` of
    /// `character`, and says so.
    pub(super) fn keep_waiting(
        &self,
        model: &mut Model,
        map: MapId,
        character: CharacterState,
        jump: HeldJump,
        text: String,
    ) {
        self.sink.emit(&Notice::PasteWaiting {
            character: character.name.clone(),
            system_name: map_view::system_name(jump.to),
        });
        model.scans_waited += 1;
        model.waiting_scans.push(WaitingScan {
            number: model.scans_waited,
            map,
            character: character.id,
            character_name: character.name,
            system: jump.to,
            text,
            over: None,
        });
        // The system may have got onto the map since it was last read.
        self.wakes.scan_waits();
    }

    /// Whether the character that `scan` waited for is in its system, which
    /// has a card on the view of `member`'s map, `state`. Another character
    /// there doesn't count: the scan may not be of that system at all.
    fn shows_its_character(&self, scan: &WaitingScan, member: &Member, state: &MapState) -> bool {
        let model = self.model();
        model.is_in(member, Some(state), scan.character, scan.system)
            && self.on_view(&model, member, state, scan.system)
    }

    /// Lets every waiting scan go in whose system is on its map by now, or,
    /// once its jump is over, has a card because its character is there
    /// (#607), in the order they were pasted, and says why of those that
    /// never will. The caller holds [`pasting`](Shared::pasting).
    pub(super) async fn release_scans(&self) {
        // From before the maps are read: a jump that was over by then has
        // reached the map, if it was mapped.
        let waiting = self.model().waiting_scans.clone();
        let maps: BTreeSet<MapId> = waiting.iter().map(|scan| scan.map).collect();
        for map in maps {
            let Some(member) = self.installation.member(map) else {
                continue;
            };
            let state = member.state().await;
            for scan in waiting.iter().filter(|scan| scan.map == map) {
                let may_go_in = state.as_ref().is_ok_and(|state| {
                    presence::is_on_map(state, scan.system)
                        || scan.over.is_some() && self.shows_its_character(scan, &member, state)
                });
                let ignored = scan.over.as_ref().filter(|_| !may_go_in);
                let still_waits = !may_go_in && ignored.is_none();
                if still_waits || !self.model().stop_waiting(scan.number) {
                    continue;
                }
                if let Some(reason) = ignored {
                    self.ignore_paste(reason);
                    continue;
                }
                let added = self.add_scan(&member, scan.system, scan.text.clone());
                if let Err(e) = added.await {
                    let which = format!("for {}", map_view::system_name(scan.system));
                    self.scan_failed(&which, &e);
                }
            }
        }
    }
}

/// Lets waiting scans go whenever one may.
pub(super) async fn release_waiting_scans<S: Sink>(shared: Arc<Shared<S>>) {
    loop {
        shared.wakes.waiting_scans_may_go().await;
        let _pasting = shared.pasting.lock().await;
        shared.release_scans().await;
    }
}
