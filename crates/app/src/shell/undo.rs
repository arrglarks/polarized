//! The undo toast's one slot (ADR 0011, ADR 0016 rules 12–14).
//!
//! The installation keeps one in-memory [`UndoRecord`]: what its latest
//! undoable action wrote, as an [`Undoable`]. Nothing goes into the
//! document. Each undoable action replaces the record through
//! [`Model::keep_for_undo`], which sends a [`Notice::Undoable`] with its
//! map, token and wording; the UI's Undo calls [`Shell::undo`] with them. An
//! action outside the map belongs to the map that was shown.
//! An ordinary edit leaves the record. It is dropped when the toast closes
//! ([`Shell::forget_undo`]), by a newer undoable action, a switch of the
//! active map ([`Model::set_active`]), leaving its map
//! ([`Model::forget_map`]), a new epoch (found when undoing), or
//! quitting.
//!
//! To add an undoable action: give [`Undoable`] a variant holding what its
//! undo needs, write it back in [`Undoable::undo`] in one write, give
//! [`UndoAction`] a variant for its toast's wording, and call
//! `keep_for_undo` once the action has written.

use polarized_runtime::{
    EditError, Removed, RemovedHome, RemovedMapDestination, ReportWritten, Unpinned,
};

use super::presence::Hidden;
use super::*;
use crate::topic::UndoAction;

/// What an undoable action wrote: what its undo needs to put it back.
#[derive(Debug)]
pub(super) enum Undoable {
    /// A removal (ADR 0011), also one that only deletes signatures.
    Removal(Removed),
    /// An Unpin that took its chain's last home or pin (D22 of #745).
    Unpin(Unpinned),
    /// A Remove home that did.
    RemoveHome(RemovedHome),
    /// A Seen in game report: Mass reduced, Mass critical or Collapsed
    /// (#336).
    Report(ReportWritten),
    /// A private destination taken off the list (#619). It is in this
    /// installation's settings, not in the map.
    PrivateDestination(SystemId),
    /// A map-wide destination taken off the list (#622).
    MapDestination(RemovedMapDestination),
    /// A tidy up of the web (#688 D51). Rust doesn't know the picture from
    /// before it: the UI keeps that, and puts it back once its undo succeeds.
    TidyUp,
}

impl Undoable {
    /// Puts back what the action wrote and is still as it left it (rule 13):
    /// in the map in one commit that syncs like any edit, or in the
    /// installation's settings. For a tidy up that is left to the UI.
    async fn undo<S: Sink>(self, shared: &Shared<S>, member: &Member) -> Result<(), CommandError> {
        let undone = match self {
            Self::Removal(removed) => member.undo_removal(removed).await,
            Self::Unpin(unpinned) => member.undo_unpin(unpinned).await,
            Self::RemoveHome(removed) => member.undo_remove_home(removed).await,
            Self::Report(written) => member.undo_report(written).await,
            Self::MapDestination(removed) => member.undo_remove_map_destination(removed).await,
            Self::PrivateDestination(system) => {
                return shared.put_back_private_destination(system).await;
            }
            Self::TidyUp => return Ok(()),
        };
        match undone {
            Err(MemberError::Edit(EditError::OtherEpoch)) => Err(CommandError::new(
                ErrorKind::InvalidArgument,
                "that action can no longer be undone: the map has started a new epoch",
            )),
            other => Ok(other?),
        }
    }
}

/// The latest undoable action, and the token that undoes it.
#[derive(Debug)]
pub(super) struct UndoRecord {
    token: u32,
    map: MapId,
    undoable: Undoable,
}

impl UndoRecord {
    /// Whether the action was in map `map`.
    pub(super) fn is_for(&self, map: MapId) -> bool {
        self.map == map
    }
}

impl Model {
    /// Makes `active` the active map. A different map drops the undo
    /// record and the picked destination, with the routes found on the other.
    pub(super) fn set_active(&mut self, active: Option<MapId>) {
        if self.active != active {
            self.undo = None;
            self.destinations.end_pick();
        }
        self.active = active;
    }

    /// Keeps what an undoable action in map `map` wrote, replacing any
    /// older record, and tells the UI to show the undo toast, worded from
    /// `action`.
    pub(super) fn keep_for_undo(
        &mut self,
        sink: &impl Sink,
        map: MapId,
        action: UndoAction,
        undoable: Undoable,
    ) {
        self.keep_hiding_for_undo(sink, map, action, &Hidden::default(), undoable);
    }

    /// [`Model::keep_for_undo`] for an action that may have hidden systems:
    /// `hidden`, as [`Shared::hide`] works them out.
    pub(super) fn keep_hiding_for_undo(
        &mut self,
        sink: &impl Sink,
        map: MapId,
        action: UndoAction,
        hidden: &Hidden,
        undoable: Undoable,
    ) {
        self.undo_tokens = self.undo_tokens.wrapping_add(1);
        let token = self.undo_tokens;
        sink.emit(&Notice::Undoable {
            map_id: map.into(),
            token,
            action,
            hidden: u32::try_from(hidden.systems.len()).unwrap_or(u32::MAX),
            until_panel_closes: hidden.until_panel_closes,
        });
        self.undo = Some(UndoRecord {
            token,
            map,
            undoable,
        });
    }

    /// Takes the undo record if it is for `token` in map `map`.
    fn take_undo(&mut self, map: MapId, token: u32) -> Option<UndoRecord> {
        self.undo
            .take_if(|record| record.map == map && record.token == token)
    }
}

impl<S: Sink> Shell<S> {
    /// The UI has tidied up the web of map `map_id`: the tidy up gets the undo
    /// toast (#688 D51), unless another map is active by now.
    pub fn tidied_up(&self, map_id: UiMapId) -> Result<(), CommandError> {
        let map = self.member(&map_id)?.map_id();
        let mut model = self.model();
        if model.active == Some(map) {
            model.keep_for_undo(self.sink(), map, UndoAction::TidiedUp, Undoable::TidyUp);
        }
        Ok(())
    }

    /// Undoes the action in map `map_id` whose undoable notice carried
    /// `token`: in the map, in one commit that syncs like any edit. Whatever was
    /// written over since is left as it is, without a notice (rule 13). A
    /// token works once, only with the map it was given for, and only until
    /// its toast closes ([`Shell::forget_undo`]), a newer undoable action, a
    /// switch of the active map or a new epoch.
    pub async fn undo(&self, map_id: UiMapId, token: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let record = self
            .model()
            .take_undo(member.map_id(), token)
            .ok_or_else(|| {
                CommandError::new(
                    ErrorKind::InvalidArgument,
                    "that action can no longer be undone",
                )
            })?;
        record.undoable.undo(&self.shared, &member).await
    }

    /// The undo toast for `token` in map `map_id` closed, timed out or
    /// dismissed: the record is dropped, so the token stops working. A
    /// token that no longer works is ignored, leaving any newer record.
    pub async fn forget_undo(&self, map_id: UiMapId, token: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        self.model().take_undo(member.map_id(), token);
        Ok(())
    }
}
