//! Undoing a cascade removal from its toast (#84 §7, ADR 0011).
//!
//! The installation keeps one in-memory [`UndoRecord`]: what its latest
//! confirmed removal wrote (see [`Removed`]). Nothing goes into the
//! document. Confirming a removal replaces the record and sends a
//! [`Notice::Removed`] with its token; the UI's Undo calls
//! [`Shell::undo_removal`] with it. The record is dropped by a newer
//! removal, a switch of the active map ([`Model::set_active`]), a new
//! epoch (found when undoing), or quitting.

use polarized_runtime::{EditError, Marked, Removed};

use super::*;

/// What the latest confirmed removal wrote, and the token that undoes it.
#[derive(Debug)]
pub(super) struct UndoRecord {
    token: u32,
    map: MapId,
    removed: Removed,
}

impl Model {
    /// Makes `active` the active map. A different map drops the undo
    /// record.
    pub(super) fn set_active(&mut self, active: Option<MapId>) {
        if self.active != active {
            self.undo = None;
        }
        self.active = active;
    }

    /// Keeps what a confirmed removal in map `map` wrote, replacing any
    /// older record, and tells the UI to show the undo toast. A removal
    /// that marked nothing gets no toast and leaves the older record.
    pub(super) fn keep_for_undo(&mut self, sink: &impl Sink, map: MapId, removed: Removed) {
        if removed.marks.is_empty() {
            return;
        }
        self.undo_tokens = self.undo_tokens.wrapping_add(1);
        let token = self.undo_tokens;
        let count = |system: bool| {
            let n = removed
                .marks
                .iter()
                .filter(|m| matches!(m.target, Marked::System(_)) == system)
                .count();
            u32::try_from(n).unwrap_or(u32::MAX)
        };
        sink.emit(&Notice::Removed {
            map_id: map.into(),
            token,
            systems: count(true),
            connections: count(false),
        });
        self.undo = Some(UndoRecord {
            token,
            map,
            removed,
        });
    }
}

impl<S: Sink> Shell<S> {
    /// Undoes the confirmed removal whose "removed" notice carried `token`,
    /// in one commit that syncs like any edit. Marks and signatures
    /// written over since are left as they are, without a notice (see
    /// `MapDocument::undo_removal`). A token works once, and only until a
    /// newer removal, a switch of the active map or a new epoch.
    pub async fn undo_removal(&self, token: u32) -> Result<(), CommandError> {
        let record = {
            let mut model = self.model();
            match model.undo.take() {
                Some(record) if record.token == token => record,
                other => {
                    model.undo = other;
                    return Err(CommandError::new(
                        ErrorKind::InvalidArgument,
                        "that removal can no longer be undone",
                    ));
                }
            }
        };
        let member = self.member(&record.map.into())?;
        match member.undo_removal(record.removed).await {
            Err(MemberError::Edit(EditError::OtherEpoch)) => Err(CommandError::new(
                ErrorKind::InvalidArgument,
                "that removal can no longer be undone: the map has started a new epoch",
            )),
            other => Ok(other?),
        }
    }
}
