//! The selected system, scanner pastes (Ctrl+V and the clipboard) and the
//! offers to remove signatures a scan didn't contain.

use super::*;

impl<S: Sink> Shell<S> {
    /// Selects `system` in map `map_id`, or clears the selection. The
    /// system must be on the map or have an online character's card. One
    /// system per map is selected at a time.
    /// The choice lasts until a character switched on for the map jumps;
    /// the selection then follows that character again.
    ///
    /// Returns the [`picks`](topic::MapView::picks) of the first view that
    /// includes this selection.
    pub async fn select_system(
        &self,
        map_id: UiMapId,
        system: Option<u32>,
    ) -> Result<u32, CommandError> {
        let member = self.member(&map_id)?;
        let system = system.map(args::known_system).transpose()?;
        let state = member.state().await?;
        let id = member.map_id();
        let mut model = self.model();
        if let Some(system) = system
            && !state.systems.contains_key(&system)
            && !map_view::gives_card(&self.shared.present(&model, &member, Some(&state)), system)
        {
            return Err(not_on_map(system));
        }
        let selection = system.map_or(Selection::Cleared, Selection::Picked);
        model.selected.insert(id, selection);
        model.picks += 1;
        self.shared.changed(&model, Change::Shown(id));
        Ok(model.picks)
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
    /// system of the character it follows. A scan never goes into a system
    /// that isn't on the view, such as one another member took off it.
    ///
    /// `system` can be what the UI still shows from before a jump. It counts
    /// only if it was picked by hand since the last one, or if no character
    /// is followed: the scan is for the character that jumped (P4 and P5 of
    /// #541). While that jump is held, the scan waits for the new system
    /// ([`Notice::PasteWaiting`]).
    pub async fn paste_scan(
        &self,
        map_id: UiMapId,
        system: Option<u32>,
        text: String,
    ) -> Result<(), CommandError> {
        self.shared.clipboard_seen().handled(&text);
        if !looks_like_scanner_paste(&text) {
            return Ok(());
        }
        let member = self.member(&map_id)?;
        let pasted = Pasted::Keys(system.map(SystemId));
        self.shared.paste(&member, pasted, text).await
    }

    /// Dismisses `offer` (its [`topic::RemovalOffer::id`]) to remove the
    /// signatures a scan of `system` didn't contain, in map `map_id`,
    /// removing none. Its removal's preview, if one is shown, goes with it.
    /// Dismissing one that isn't shown, such as one a newer scan has
    /// replaced, does nothing.
    pub async fn dismiss_removal_offer(
        &self,
        map_id: UiMapId,
        system: u32,
        offer: u32,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        let id = member.map_id();
        let mut model = self.model();
        if model.offers.get(&(id, system)).map(|o| o.id) != Some(offer) {
            return Ok(());
        }
        model.withdraw_offer(id, system);
        self.shared.changed(&model, Change::Shown(id));
        Ok(())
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
            let _ = wake.send(ClipboardRequest::Read);
        }
    }

    /// Puts `text` on the clipboard, through the thread that watches it.
    /// The poller counts it as already handled, so it is never taken for a
    /// paste.
    pub(super) async fn write_clipboard(&self, text: String) -> Result<(), CommandError> {
        let unavailable = |reason: &str| {
            CommandError::new(
                ErrorKind::Clipboard,
                format!("the clipboard can't be used: {reason}"),
            )
        };
        let (reply, written) = tokio::sync::oneshot::channel();
        let sent = self
            .clipboard_waker()
            .as_ref()
            .is_some_and(|wake| wake.send(ClipboardRequest::Write(text, reply)).is_ok());
        if !sent {
            return Err(unavailable("it isn't being watched"));
        }
        match written.await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(unavailable(&e)),
            Err(_) => Err(unavailable("it stopped being watched")),
        }
    }

    pub(super) fn clipboard_waker(
        &self,
    ) -> MutexGuard<'_, Option<std::sync::mpsc::Sender<ClipboardRequest>>> {
        self.clipboard.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Model {
    /// Withdraws the offer to remove signatures of `system` in map `map`,
    /// if there is one, with the preview of its removal: that would take
    /// what is no longer offered.
    fn withdraw_offer(&mut self, map: MapId, system: SystemId) {
        self.offers.remove(&(map, system));
        if let Some(removal::PendingRemoval::Paste { system: asked, .. }) = self.removals.get(&map)
            && *asked == system
        {
            self.removals.remove(&map);
        }
    }
}

/// How a scan was pasted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pasted {
    /// With Ctrl+V, while the UI had this system selected, if any.
    Keys(Option<SystemId>),
    /// Read from the clipboard.
    Clipboard,
}

/// What the clipboard thread is asked to do besides polling.
pub(super) enum ClipboardRequest {
    /// Read now.
    Read,
    /// Put this text on the clipboard, and say whether that worked.
    Write(String, tokio::sync::oneshot::Sender<Result<(), String>>),
}

impl<S: Sink> Shared<S> {
    pub(super) fn clipboard_seen(&self) -> MutexGuard<'_, Seen> {
        self.clipboard_seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// Handles the scanner paste `text` into `member`'s map. During a held
    /// jump it may have to wait (see [`Shared::awaited_jump`]); otherwise it
    /// goes into the system that `pasted` says. A selection cleared by hand
    /// takes no pastes, and neither does a system that isn't on the view.
    pub(super) async fn paste(
        &self,
        member: &Member,
        pasted: Pasted,
        text: String,
    ) -> Result<(), CommandError> {
        let _pasting = self.pasting.lock().await;
        // Those before this one go in first.
        self.release_scans().await;
        let state = member.state().await?;
        let (system, present) = {
            let mut model = self.model();
            if let Some((character, jump)) = self.awaited_jump(&model, member, &state) {
                self.keep_waiting(&mut model, member.map_id(), character, jump, text);
                return Ok(());
            }
            let present = self.present(&model, member, Some(&state));
            let selected = self.paste_target(&model, member, &state, &present);
            let system = match pasted {
                // The UI's selection counts if it was made by hand. Otherwise
                // it can be from before the latest jump (P4 of #541).
                Pasted::Keys(Some(shown)) if model.selected.contains_key(&member.map_id()) => {
                    Some(shown)
                }
                Pasted::Keys(shown) => selected.or(shown),
                Pasted::Clipboard => selected,
            };
            if pasted == Pasted::Clipboard
                && let Some(system) = system
                && !model.has_character_in(member, Some(&state), system)
            {
                self.ignore_paste(format!(
                    "no character of yours is in {}; press Ctrl+V to add it anyway",
                    map_view::system_name(system)
                ));
                return Ok(());
            }
            (system, present)
        };
        let Some(system) = system else {
            self.ignore_paste("select a system first");
            return Ok(());
        };
        if !map_view::on_view(&state, &present, system) {
            self.ignore_paste(not_on_map(system));
            return Ok(());
        }
        self.add_scan(member, system, text).await
    }

    /// Merges the scanner paste `text` into `system` of `member`'s map, and
    /// says what came of it. A system that is only there because an online
    /// character is in it is added to the map with the scan. The caller holds
    /// [`pasting`](Shared::pasting).
    pub(super) async fn add_scan(
        &self,
        member: &Member,
        system: SystemId,
        text: String,
    ) -> Result<(), CommandError> {
        let at = now();
        let editing = self.editing_in(member, system);
        let applied = match editing.apply_scan(system, text, at).await {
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
        // later change to them withdraws it, as dismissing it does.
        let signatures = signatures_of(&member.state().await?, system);
        // Only this installation, the one that pasted, asks.
        self.ask_after_paste(member, system, at).await?;
        let id = member.map_id();
        let mut model = self.model();
        model.withdraw_offer(id, system);
        if !applied.missing.is_empty() {
            model.offer_ids = model.offer_ids.wrapping_add(1);
            let offer = Offer {
                id: model.offer_ids,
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
        self.changed(&model, Change::Shown(id));
        Ok(())
    }

    /// The system of `member`'s map, now `state` with online characters in
    /// `present`, that a paste naming none goes into: the selected one. A
    /// system picked by hand that has left the view since, as another
    /// member's edit can make it, doesn't count: the view shows nothing
    /// selected.
    fn paste_target(
        &self,
        model: &Model,
        member: &Member,
        state: &MapState,
        present: &BTreeSet<SystemId>,
    ) -> Option<SystemId> {
        match model.selected.get(&member.map_id()) {
            Some(Selection::Picked(system)) if !map_view::on_view(state, present, *system) => None,
            _ => model.selected(member, Some(state)),
        }
    }

    /// Handles a scanner paste from the clipboard: into the active map's
    /// selected system, as Ctrl+V would, but only while one of our
    /// characters switched on for the map is in that system. Otherwise it
    /// is held back with a notice saying Ctrl+V still adds it; it stays
    /// seen, so it isn't retried. Without an active map it is dropped.
    pub(super) async fn paste_from_clipboard(&self, text: String) {
        let active = self.model().active;
        let Some(member) = active.and_then(|id| self.installation.member(id)) else {
            return;
        };
        if let Err(e) = self.paste(&member, Pasted::Clipboard, text).await {
            self.scan_failed("from the clipboard", &e);
        }
    }

    /// Says that a scan couldn't be added, when no command waits for that.
    /// `which` one follows "a scan".
    pub(super) fn scan_failed(&self, which: &str, e: &CommandError) {
        self.sink.emit(&Notice::BackgroundFailure {
            message: format!("a scan {which} couldn't be added: {e}"),
        });
    }

    pub(super) fn ignore_paste(&self, reason: impl ToString) {
        self.sink.emit(&Notice::PasteIgnored {
            reason: reason.to_string(),
        });
    }
}

/// The signatures of `system` in `state`, ordered by sig ID.
pub(super) fn signatures_of(state: &MapState, system: SystemId) -> Vec<Signature> {
    state
        .signatures
        .values()
        .filter(|s| s.system_id == system)
        .cloned()
        .collect()
}

/// Reads `clipboard` every `interval`, or when woken, until the waker is
/// dropped, and pastes each new scanner paste. Read errors are logged when
/// they change, never shown, and the read is retried.
pub(super) fn poll_clipboard<S: Sink>(
    shared: &Shared<S>,
    runtime: &tokio::runtime::Handle,
    mut clipboard: impl Clipboard,
    interval: Duration,
    woken: &std::sync::mpsc::Receiver<ClipboardRequest>,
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
            Ok(ClipboardRequest::Write(text, reply)) => {
                let written = clipboard.write_text(&text);
                if written.is_ok() {
                    // Our own text (an invite), never a paste.
                    shared.clipboard_seen().handled(&text);
                }
                let _ = reply.send(written);
            }
            Ok(ClipboardRequest::Read) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

pub(super) fn not_on_map(system: SystemId) -> CommandError {
    CommandError::new(
        ErrorKind::InvalidArgument,
        format!("{} isn't on the map", map_view::system_name(system)),
    )
}
