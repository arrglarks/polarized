//! Removals (ADR 0011, ADR 0024): the preview the map shows while the user
//! decides, and the write when they confirm.
//!
//! Each map holds at most one [`PendingRemoval`]. The view works its
//! preview out again on every push, so it always matches the map; nothing
//! is written until [`Shell::confirm_removal`].

use std::future::Future;

use polarized_runtime::{CascadeError, ConnectionId, Removed, Repoint, SignatureKey};

use super::*;

/// A removal waiting for the user to confirm or cancel it. Each trigger is
/// one variant: its preview and its write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PendingRemoval {
    /// Remove in the Connection panel: removing this connection by hand.
    Connection(ConnectionId),
    /// Remove in claimed signature `key`'s row: the connection that claims it
    /// goes with it.
    Signature { key: SignatureKey },
    /// Remove in a paste's offer: removing the missing signatures `sig_ids`
    /// of `system` together.
    Paste {
        system: SystemId,
        sig_ids: BTreeSet<SigId>,
    },
    /// "Leads to" on founding signature `key`'s row: removing the
    /// connection founded on it, keeping the signature, which then leads
    /// where `repoint` says (spec #100 §8).
    Repoint { key: SignatureKey, repoint: Repoint },
    /// The fix on conflicted signature `key`'s row, keeping the claim of
    /// `keep` or none: removing each losing claimant founded on it, keeping
    /// the signature, and un-claiming the other losers (spec #100 §9.5).
    Conflict {
        key: SignatureKey,
        keep: Option<ConnectionId>,
    },
}

impl PendingRemoval {
    /// What the map previews for this removal in `state`.
    pub(super) fn preview(&self, state: &MapState) -> Result<topic::RemovalPreview, CascadeError> {
        match self {
            Self::Connection(connection) => map_view::removal_preview(state, *connection),
            Self::Signature { key } => map_view::signature_removal_preview(state, key),
            Self::Paste { system, sig_ids } => {
                map_view::missing_removal_preview(state, *system, sig_ids)
            }
            Self::Repoint { key, repoint } => {
                let target = match repoint {
                    Repoint::To { target, .. } => Some(*target),
                    Repoint::Unknown => None,
                };
                map_view::repoint_preview(state, key, target)
            }
            Self::Conflict { key, keep } => map_view::conflict_preview(state, key, *keep),
        }
    }

    /// How the undo toast words this removal once it wrote `removed`, or
    /// `None` when it wrote nothing to undo. One that marked nothing but
    /// deleted signatures (a paste's, whose claims a peer has cleared since)
    /// reads as deleting them.
    fn told(&self, removed: &Removed) -> Option<topic::UndoAction> {
        use topic::UndoAction as Told;
        if removed.marks.is_empty() {
            let sig_ids: Vec<String> = removed
                .signatures
                .iter()
                .map(|s| s.sig_id.to_string())
                .collect();
            return (!sig_ids.is_empty()).then_some(Told::DeletedSignatures { sig_ids });
        }
        Some(match self {
            Self::Repoint { key, repoint } => match repoint {
                Repoint::To { target, .. } => Told::Pointed {
                    sig_id: key.sig_id.to_string(),
                    to: map_view::system_name(*target),
                },
                Repoint::Unknown => Told::SetUnknown {
                    sig_id: key.sig_id.to_string(),
                },
            },
            _ => {
                let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
                Told::Removed {
                    systems: count(removed.systems_marked()),
                    connections: count(removed.connections_marked()),
                }
            }
        })
    }

    /// Writes the removal to `member`'s map, worked out from the map as it
    /// is then, in one commit.
    async fn confirm(&self, member: &Member) -> Result<Result<Removed, CascadeError>, MemberError> {
        match self {
            Self::Connection(connection) => member.remove_connection(*connection, now()).await,
            Self::Signature { key } => member.remove_claimed_signature(*key, now()).await,
            Self::Paste { system, sig_ids } => {
                (member.remove_missing_signatures(*system, sig_ids.clone(), now())).await
            }
            Self::Repoint { key, repoint } => member.repoint_founding(*key, *repoint, now()).await,
            Self::Conflict { key, keep } => member.resolve_conflict(*key, *keep, now()).await,
        }
    }
}

impl<S: Sink> Shell<S> {
    /// Previews removing `connection` (its ID, as in `ConnectionLine::id`)
    /// from map `map_id`, as the Connection panel's Remove does. The preview
    /// replaces any other in the map and shows in the view's `removal`. Nothing
    /// is written.
    pub async fn preview_connection_removal(
        &self,
        map_id: UiMapId,
        connection: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let connection = args::connection_id(&connection)?;
        self.show_preview(&member, PendingRemoval::Connection(connection))
            .await?
            .map_err(cannot_remove)
    }

    /// Remove in signature `sig_id`'s row in `system`, map `map_id`. A claimed
    /// signature previews its removal, which takes the connection that claims
    /// it too (in the view's `removal`, replacing any other), writing nothing.
    /// An unclaimed one is deleted at once, with an undo.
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
        let editing = self.shared.editing_in(&member, key.system_id);
        let delete = editing.remove_signatures(key.system_id, vec![key.sig_id], now());
        self.preview_or_delete(&member, PendingRemoval::Signature { key }, delete)
            .await
    }

    /// Remove in a paste's offer to remove the missing signatures `sig_ids`
    /// of `system`, map `map_id`. If any of them is claimed, it previews
    /// removing them together, each claimed one with its connection (in the
    /// view's `removal`, replacing any other), writing nothing. If none is,
    /// they are deleted at once, with one undo. IDs the system doesn't have
    /// are skipped.
    pub async fn remove_signatures(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_ids: Vec<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        let sig_ids = args::sig_ids(&sig_ids)?;
        let editing = self.shared.editing_in(&member, system);
        let delete = editing.remove_signatures(system, sig_ids.iter().cloned().collect(), now());
        let pending = PendingRemoval::Paste { system, sig_ids };
        self.preview_or_delete(&member, pending, delete).await
    }

    /// The fix on conflicted signature `sig_id`'s row in `system`, map
    /// `map_id` (spec #100 §9.5): keeps the claim of connection `keep` (its
    /// ID, as in `ConnectionLine::id`), or with `null` none ("Neither
    /// (unknown)"). If a claimant founded on the signature loses, it
    /// previews the cascade removal from it that keeps the signature (in
    /// the view's `removal`, replacing any other), written by
    /// `confirm_removal` with the rest of the fix. Otherwise the losers are
    /// un-claimed at once, with no preview, and kept for undo ("Kept
    /// ABC-123 as the hole to J123456", or with `null` "Set ABC-123 back
    /// to unknown"). Refuses a `keep` that doesn't claim the signature.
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
        if let Some(keep) = keep
            && polarized_runtime::conflict_losers(&member.state().await?, &key, Some(keep))
                .is_none()
        {
            return Err(CommandError::new(
                ErrorKind::InvalidArgument,
                format!("connection {keep} doesn't claim {sig_id}"),
            ));
        }
        match self
            .show_preview(&member, PendingRemoval::Conflict { key, keep })
            .await?
        {
            Err(CascadeError::NotClaimed { .. }) => {
                let removed = member
                    .resolve_conflict(key, keep, now())
                    .await?
                    .map_err(cannot_remove)?;
                if !removed.cleared_claims.is_empty() {
                    let sig_id = key.sig_id.to_string();
                    let action = match keep {
                        Some(kept) => topic::UndoAction::Kept {
                            sig_id,
                            to: map_view::system_name(if kept.low() == key.system_id {
                                kept.high()
                            } else {
                                kept.low()
                            }),
                        },
                        None => topic::UndoAction::SetUnknown { sig_id },
                    };
                    self.model().keep_for_undo(
                        self.sink(),
                        member.map_id(),
                        action,
                        undo::Undoable::Removal(removed),
                    );
                }
                Ok(())
            }
            shown => shown.map_err(cannot_remove),
        }
    }

    /// Drops map `map_id`'s preview, writing nothing.
    pub async fn cancel_removal(&self, map_id: UiMapId) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        self.set_pending(&member, None);
        Ok(())
    }

    /// Confirms map `map_id`'s previewed removal, worked out from the map as it
    /// is now: one commit marks everything it takes removed and deletes the
    /// signatures it deletes. If the selected system leaves the view, the
    /// selection is cleared. What was written is kept for undo, and a
    /// [`Notice::Undoable`] carries its token (see [`Shell::undo`]). One that
    /// marked nothing but deleted signatures reads "Deleted signature
    /// ABC-123"; one that wrote nothing gets no toast and leaves the older
    /// record.
    pub async fn confirm_removal(
        &self,
        map_id: UiMapId,
        choice: topic::RemovalChoice,
    ) -> Result<(), CommandError> {
        let topic::RemovalChoice::Remove = choice;
        let member = self.member(&map_id)?;
        let id = member.map_id();
        let pending = self.model().removals.get(&id).cloned().ok_or_else(|| {
            CommandError::new(ErrorKind::InvalidArgument, "there is no removal to confirm")
        })?;
        let before = member.state().await?;
        let removed = pending.confirm(&member).await?.map_err(cannot_remove)?;
        // It is done, so nothing here may fail any more.
        let state = member.state().await.ok();
        let mut model = self.model();
        if model.removals.get(&id) == Some(&pending) {
            model.removals.remove(&id);
        }
        if let Some(state) = &state {
            let showed = self.shared.chains(&model, &member, &before);
            let went = |system| showed.is_showing(system);
            (self.shared).deselect_hidden(&mut model, &member, state, went);
        }
        if let Some(action) = pending.told(&removed) {
            model.keep_for_undo(self.sink(), id, action, undo::Undoable::Removal(removed));
        }
        self.shared.changed(&model, Change::Shown(id));
        Ok(())
    }

    /// Shows `pending` as the map's preview, replacing any other, unless
    /// the map refuses it.
    pub(super) async fn show_preview(
        &self,
        member: &Member,
        pending: PendingRemoval,
    ) -> Result<Result<(), CascadeError>, CommandError> {
        let shown = pending.preview(&member.state().await?).map(drop);
        if shown.is_ok() {
            self.set_pending(member, Some(pending));
        }
        Ok(shown)
    }

    /// Shows `pending` as the map's preview, or, if no connection claims
    /// the signatures it names, runs `delete` at once instead: nothing goes
    /// with an unclaimed signature. What `delete` deleted is kept for undo
    /// ("Deleted signature ABC-123"); deleting none gets no toast and leaves
    /// the older record.
    async fn preview_or_delete(
        &self,
        member: &Member,
        pending: PendingRemoval,
        delete: impl Future<Output = Result<Removed, MemberError>>,
    ) -> Result<(), CommandError> {
        match self.show_preview(member, pending).await? {
            Err(CascadeError::NotClaimed { .. }) => {
                let deleted = delete.await?;
                if !deleted.signatures.is_empty() {
                    let sig_ids = deleted
                        .signatures
                        .iter()
                        .map(|s| s.sig_id.to_string())
                        .collect();
                    self.model().keep_for_undo(
                        self.sink(),
                        member.map_id(),
                        topic::UndoAction::DeletedSignatures { sig_ids },
                        undo::Undoable::Removal(deleted),
                    );
                }
                Ok(())
            }
            shown => shown.map_err(cannot_remove),
        }
    }

    fn set_pending(&self, member: &Member, pending: Option<PendingRemoval>) {
        let id = member.map_id();
        let mut model = self.model();
        match pending {
            Some(p) => model.removals.insert(id, p),
            None => model.removals.remove(&id),
        };
        self.shared.changed(&model, Change::Shown(id));
    }
}

pub(super) fn cannot_remove(e: CascadeError) -> CommandError {
    let message = match e {
        CascadeError::NotOnMap(id) => format!("connection {id} isn't on the map"),
        CascadeError::NoHomeReached { ends: [a, b] } => format!(
            "neither {} nor {} reaches a home: choose which to keep",
            map_view::system_name(a),
            map_view::system_name(b)
        ),
        CascadeError::NotAnEnd { system, .. } => format!(
            "{} isn't an end of the connection",
            map_view::system_name(system)
        ),
        CascadeError::NotClaimed { system } => format!(
            "no connection claims that signature in {}",
            map_view::system_name(system)
        ),
    };
    CommandError::new(ErrorKind::InvalidArgument, message)
}
