//! Removals (ADR 0011, ADR 0024): Remove in the Connection panel, in a
//! signature's row and in a paste's offer, and the fix for a conflicting claim.
//!
//! None of them asks first. Each writes at once, in one commit, and what it
//! wrote is kept for undo, with a toast that says how many systems it hid. So
//! does correcting where a founding signature leads (`edits`).

use polarized_runtime::{CascadeError, ConnectionId, Removed, SignatureKey};

use super::*;

impl<S: Sink> Shell<S> {
    /// Removes `connection` (its ID, as in `ConnectionLine::id`) from map
    /// `map_id`, as the Connection panel's Remove does, with its signatures at
    /// both ends, in one commit, and keeps it for undo.
    pub async fn remove_connection(
        &self,
        map_id: UiMapId,
        connection: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let connection = args::connection_id(&connection)?;
        let before = member.state().await?;
        let removed =
            (member.remove_connection(connection, now()).await?).map_err(cannot_remove)?;
        let action = removed_or_deleted(&before, &removed);
        self.after_removal(&member, &before, removed, action).await;
        Ok(())
    }

    /// Follows up on a removal that wrote `removed` to `member`'s map, which
    /// was `before` until then: clears the selection if it hid the selected
    /// system, and shows the undo toast, worded from `action`, with how many
    /// systems it hid. Without an `action` it wrote nothing to undo, so it
    /// gets no toast and leaves the older record.
    pub(super) async fn after_removal(
        &self,
        member: &Member,
        before: &MapState,
        removed: Removed,
        action: Option<topic::UndoAction>,
    ) {
        // It is written, so nothing here may fail any more.
        let after = member.state().await.ok();
        let id = member.map_id();
        let mut model = self.model();
        let hidden = after.map_or_else(BTreeSet::new, |after| {
            let hidden = self.shared.hidden_by(&model, member, before, &after);
            let went = |system| hidden.contains(&system);
            (self.shared).deselect_hidden(&mut model, member, &after, went);
            hidden
        });
        if let Some(action) = action {
            let undoable = undo::Undoable::Removal(removed);
            model.keep_hiding_for_undo(self.sink(), id, action, &hidden, undoable);
        }
        self.shared.changed(&model, Change::Shown(id));
    }

    /// Remove in signature `sig_id`'s row in `system`, map `map_id`: removes
    /// it in one commit, with the connection that claims it if one does, and
    /// keeps it for undo.
    pub async fn remove_signature(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = SignatureKey {
            system_id: args::known_system(system)?,
            sig_id: SigId::parse(&sig_id)?,
        };
        let before = member.state().await?;
        let (removed, action) = match member.remove_claimed_signature(key, now()).await? {
            Err(CascadeError::NotClaimed { .. }) => {
                let editing = self.shared.editing_in(&member, key.system_id);
                let deleted = editing.remove_signatures(key.system_id, vec![key.sig_id], now());
                let deleted = deleted.await?;
                let action = removed_or_deleted(&before, &deleted);
                (deleted, action)
            }
            removed => {
                let removed = removed.map_err(cannot_remove)?;
                let led_to = holes(&before, &removed)
                    .into_iter()
                    .map(|id| map_view::system_name(map_view::other_end(id, key.system_id)));
                let action = topic::UndoAction::RemovedSignature {
                    sig_id: key.sig_id.to_string(),
                    to: led_to.collect(),
                };
                (removed, Some(action))
            }
        };
        self.after_removal(&member, &before, removed, action).await;
        Ok(())
    }

    /// Remove in a paste's offer to remove the missing signatures `sig_ids` of
    /// `system`, map `map_id`: removes them together in one commit, each
    /// claimed one with the connection that claims it, and keeps that for one
    /// undo. IDs the system doesn't have are skipped.
    pub async fn remove_signatures(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_ids: Vec<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        let sig_ids = args::sig_ids(&sig_ids)?;
        let before = member.state().await?;
        let editing = self.shared.editing_in(&member, system);
        let removed = editing.remove_missing_signatures(system, sig_ids, now());
        let removed = removed.await?.map_err(cannot_remove)?;
        let action = removed_or_deleted(&before, &removed);
        self.after_removal(&member, &before, removed, action).await;
        Ok(())
    }

    /// The fix on conflicted signature `sig_id`'s row in `system`, map
    /// `map_id` (spec #100 §9.5): keeps the claim of connection `keep` (its
    /// ID, as in `ConnectionLine::id`), or with `null` none ("Neither
    /// (unknown)"), in one commit. The losers are un-claimed, and any that was
    /// founded on the signature is removed. That is kept for undo: "Removed the
    /// connection" if one was, else "Kept ABC-123 as the hole to J123456", or
    /// with `null` "Set ABC-123 back to unknown". Refuses a `keep` that
    /// doesn't claim the signature.
    pub async fn resolve_conflict(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        keep: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        let keep = keep.map(|k| args::connection_id(&k)).transpose()?;
        let before = member.state().await?;
        let removed = member.resolve_conflict(key, keep, now()).await?;
        let removed = removed.map_err(cannot_remove)?;
        let action = removed_or_deleted(&before, &removed).or_else(|| {
            let sig_id = key.sig_id.to_string();
            let settled = match keep {
                Some(kept) => topic::UndoAction::Kept {
                    sig_id,
                    to: map_view::system_name(map_view::other_end(kept, key.system_id)),
                },
                None => topic::UndoAction::SetUnknown { sig_id },
            };
            (!removed.cleared_claims.is_empty()).then_some(settled)
        });
        self.after_removal(&member, &before, removed, action).await;
        Ok(())
    }
}

/// What a removal that wrote `removed` did, as its toast words it: "Removed the
/// connection", or, if it only deleted signatures, "Deleted signature ABC-123".
/// `None` if it wrote nothing. `before` is the map as it was until then.
fn removed_or_deleted(before: &MapState, removed: &Removed) -> Option<topic::UndoAction> {
    let holes = holes(before, removed);
    if holes.is_empty() {
        let sig_ids: Vec<_> = (removed.signatures.iter())
            .map(|s| s.sig_id.to_string())
            .collect();
        return (!sig_ids.is_empty()).then_some(topic::UndoAction::DeletedSignatures { sig_ids });
    }
    Some(topic::UndoAction::Removed {
        connections: u32::try_from(holes.len()).unwrap_or(u32::MAX),
    })
}

/// The connections that `removed` marked, as the view listed them on the map
/// `before`: one recorded as two entries counts once.
fn holes(before: &MapState, removed: &Removed) -> BTreeSet<ConnectionId> {
    (removed.marks.iter())
        .map(|mark| polarized_runtime::listed_as(before, mark.connection))
        .collect()
}

pub(super) fn cannot_remove(e: CascadeError) -> CommandError {
    let message = match e {
        CascadeError::NotOnMap(id) => format!("connection {id} isn't on the map"),
        CascadeError::NotClaimed { system } => format!(
            "no connection claims that signature in {}",
            map_view::system_name(system)
        ),
    };
    CommandError::new(ErrorKind::InvalidArgument, message)
}
