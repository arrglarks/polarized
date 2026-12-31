//! Edits to a map's contents: homes, pins, labels, connections, signatures
//! and wormholes. Each names its map (ADR 0008) and mirrors a `Member` edit.

use polarized_runtime::{ConnectionId, Repoint, ReportWritten, SignatureKey};

use crate::topic::{Size, UndoAction};

use super::removal::{PendingRemoval, cannot_remove};
use super::*;

/// Connection `id` as an undo toast names it: its ends' names, "Jita →
/// J123456".
fn connection_name(id: ConnectionId) -> String {
    format!(
        "{} → {}",
        map_view::system_name(id.low()),
        map_view::system_name(id.high())
    )
}

/// "Leads to"'s answer when the member picks among the open connections `ids`.
fn choose(state: &MapState, key: SignatureKey, ids: Vec<ConnectionId>) -> topic::LeadsTo {
    let connections = ids
        .into_iter()
        .filter_map(|id| map_view::open_connection(state, id, key.system_id))
        .collect();
    topic::LeadsTo::Choose { connections }
}

impl<S: Sink> Shell<S> {
    /// Adds `system` to the end of the map's home list, adding it to the map
    /// if needed.
    pub async fn add_home(&self, map_id: UiMapId, system: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        member.add_home(system, now()).await?;
        Ok(())
    }

    /// Takes `system` off the map's home list. The map's only home can't be
    /// removed. If nothing else anchors its chain, the chain is hidden, and
    /// the selection is cleared if it was in it.
    pub async fn remove_home(&self, map_id: UiMapId, system: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        member.remove_home(system).await?.map_err(|last| {
            CommandError::new(
                ErrorKind::InvalidArgument,
                format!(
                    "{} is the map's only home; add another home first",
                    map_view::system_name(last.0)
                ),
            )
        })?;
        let state = member.state().await?;
        let mut model = self.model();
        if (self.shared.chains(&model, &member, &state)).is_showing(system) {
            return Ok(());
        }
        (self.shared).deselect_hidden(&mut model, &member, &state, |gone| gone == system);
        self.shared.changed(&model, Change::Shown(member.map_id()));
        Ok(())
    }

    /// Pins `system`, adding it to the map if needed.
    pub async fn pin_system(&self, map_id: UiMapId, system: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        member.pin_system(system, now()).await?;
        Ok(())
    }

    /// Unpins `system`. If nothing else anchors its chain, the chain is
    /// hidden: the selection is cleared if it was in it, and the Unpin gets
    /// the undo toast (spec #316 §3.1): a [`Notice::Undoable`] carries its
    /// token (see [`Shell::undo`]).
    pub async fn unpin_system(&self, map_id: UiMapId, system: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        let unpinned = member.unpin_system(system).await?;
        let state = member.state().await?;
        let id = member.map_id();
        let mut model = self.model();
        if (self.shared.chains(&model, &member, &state)).is_showing(system) {
            return Ok(());
        }
        (self.shared).deselect_hidden(&mut model, &member, &state, |gone| gone == system);
        let action = topic::UndoAction::Unpinned {
            system: map_view::system_name(system),
        };
        model.keep_for_undo(self.sink(), id, action, undo::Undoable::Unpin(unpinned));
        self.shared.changed(&model, Change::Shown(id));
        Ok(())
    }

    /// Removes `system` by itself. Refused unless it stands alone: a home, a
    /// pin or a connection keeps it on the map. An online character in
    /// it only keeps it showing. If nobody does, the selection is cleared if it
    /// was selected. The removal gets the undo toast (#582).
    pub async fn remove_system(&self, map_id: UiMapId, system: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        let name = map_view::system_name(system);
        let removed = member.remove_system(system, now()).await?.ok_or_else(|| {
            CommandError::new(
                ErrorKind::InvalidArgument,
                format!("{name} is a home, pinned or connected, so it stays on the map"),
            )
        })?;
        let id = member.map_id();
        // It is done, so nothing here may fail any more.
        let state = member.state().await.ok();
        let mut model = self.model();
        // An online character in it can keep it showing.
        if let Some(state) = &state {
            (self.shared).deselect_hidden(&mut model, &member, state, |gone| gone == system);
        }
        let action = UndoAction::RemovedSystem { system: name };
        model.keep_for_undo(self.sink(), id, action, undo::Undoable::Removal(removed));
        self.shared.changed(&model, Change::Shown(id));
        Ok(())
    }

    /// Sets the label of `system`, which must be on the map or show
    /// for an online character, leaving its notes. Text is trimmed, and blank
    /// text clears it.
    pub async fn set_label(
        &self,
        map_id: UiMapId,
        system: u32,
        label: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        (self.shared.editing_in(&member, system))
            .set_label(system, args::blank_to_none(label))
            .await?;
        Ok(())
    }

    /// Sets the notes of `system`, which must be on the map or show
    /// for an online character, leaving its label. Text is trimmed, and blank
    /// text clears them.
    pub async fn set_notes(
        &self,
        map_id: UiMapId,
        system: u32,
        notes: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        (self.shared.editing_in(&member, system))
            .set_notes(system, args::blank_to_none(notes))
            .await?;
        Ok(())
    }

    /// Connects systems `a` and `b`, adding either to the map if needed.
    pub async fn connect(&self, map_id: UiMapId, a: u32, b: u32) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let a = args::known_system(a)?;
        let b = args::known_system(b)?;
        member.connect(a, b, now()).await?;
        Ok(())
    }

    /// Adds signature `sig_id` to `system` by hand. A blank name is none.
    /// An ID the system already has is refused, as the add form can't
    /// overwrite a row (#339).
    pub async fn add_signature(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        scan_group: topic::ScanGroup,
        group: topic::SignatureGroup,
        name: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        let sig_id = SigId::parse(sig_id.trim())?;
        let name = args::blank_to_none(name);
        let added = (self.shared.editing_in(&member, system))
            .add_signature(system, sig_id, scan_group.into(), group.into(), name, now())
            .await?;
        if added {
            Ok(())
        } else {
            Err(CommandError::new(
                ErrorKind::InvalidArgument,
                format!(
                    "{} already has {sig_id}. Edit it on its row.",
                    map_view::system_name(system)
                ),
            ))
        }
    }

    /// Test fixture: marks `system`, which must be on the map, removed, as
    /// versions before #745 did. No command reaches it. Built only with the
    /// `fixtures` feature (#115).
    #[cfg(feature = "fixtures")]
    pub async fn mark_system_removed(
        &self,
        map_id: UiMapId,
        system: u32,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let system = args::known_system(system)?;
        member.mark_system_removed(system, now()).await?;
        Ok(())
    }

    /// Test fixture: writes the sig ID and hole type of the wormhole in
    /// `system` at one end of `connection` (its ID, as in
    /// `ConnectionLine::id`) as given, skipping the claim rules, as a merge
    /// of members' edits could leave them. Blank values clear them. No
    /// command reaches it: see `MapDocument::force_wormhole`. Built only with
    /// the `fixtures` feature (#115).
    #[cfg(feature = "fixtures")]
    pub async fn force_wormhole(
        &self,
        map_id: UiMapId,
        connection: String,
        system: u32,
        sig_id: Option<String>,
        hole_type: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let id = args::connection_id(&connection)?;
        let sig_id = args::blank_to_none(sig_id)
            .map(|s| SigId::parse(&s))
            .transpose()?;
        let hole_type = args::blank_to_none(hole_type)
            .map(|t| args::known_hole_type(&t))
            .transpose()?;
        member
            .force_wormhole(
                id,
                args::known_system(system)?,
                polarized_runtime::Wormhole { sig_id, hole_type },
            )
            .await?;
        Ok(())
    }

    /// Sets the hole type of the wormhole in `system` at one end of
    /// `connection` (its ID, as in `ConnectionLine::id`), leaving its sig
    /// alone. Blank clears it. It must be one static data knows. Written to
    /// both entries of a hole the view merges.
    pub async fn set_hole_type(
        &self,
        map_id: UiMapId,
        connection: String,
        system: u32,
        hole_type: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let id = args::connection_id(&connection)?;
        let hole_type = args::blank_to_none(hole_type)
            .map(|t| args::known_hole_type(&t))
            .transpose()?;
        member
            .set_hole_type(id, args::known_system(system)?, hole_type)
            .await?;
        Ok(())
    }

    /// Sets the size of `connection`'s wormhole pair (its ID, as in
    /// `ConnectionLine::id`) by hand (#256); `None` clears it. It counts
    /// only while the hole types give no size. Written to both entries of a
    /// hole the view merges.
    pub async fn set_connection_size(
        &self,
        map_id: UiMapId,
        connection: String,
        size: Option<Size>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let id = args::connection_id(&connection)?;
        member.set_connection_size(id, size.map(Into::into)).await?;
        Ok(())
    }

    /// Claims wormhole signature `sig_id` in `system` for `connection` (its
    /// ID, as in `ConnectionLine::id`), already on the map, carrying over
    /// what was seen on it (spec #100 §6). `None` or blank un-claims the sig
    /// claimed later at that end, as a plain edit. Either writes to both
    /// entries of a hole the view merges. Refused for a sig another
    /// connection claims.
    ///
    /// On the founding signature's side it switches that signature instead
    /// (#397): another connection between the same two systems takes
    /// `connection`'s place, with an undo, and its ID, as the view lists
    /// it, is returned. So is the ID an un-claimed connection is then listed
    /// under, if that makes the view merge it with another. `None` when
    /// `connection` keeps its ID.
    pub async fn claim_signature(
        &self,
        map_id: UiMapId,
        connection: String,
        system: u32,
        sig_id: Option<String>,
    ) -> Result<Option<String>, CommandError> {
        let member = self.member(&map_id)?;
        let id = args::connection_id(&connection)?;
        let sig_id = args::blank_to_none(sig_id);
        let state = member.state().await?;
        if let Some(founded) = polarized_runtime::founded_in(&state, id, SystemId(system)) {
            let to = sig_id.map(|s| SigId::parse(&s)).transpose()?;
            return self.switch_founding(&member, founded, to).await;
        }
        match sig_id {
            Some(sig_id) => {
                let key = args::signature_key(system, &sig_id)?;
                member.claim_signature(id, key).await?;
            }
            None => {
                member
                    .unclaim_signature(id, args::known_system(system)?)
                    .await?;
                let listed = polarized_runtime::listed_as(&member.state().await?, id);
                return Ok((listed != id).then(|| listed.to_string()));
            }
        }
        Ok(None)
    }

    /// Switches the founding signature of `founded` to `to`, or to none,
    /// and keeps it for undo. Returns the ID the connection that took its
    /// place is listed under, or `None` if `to` is the signature it has.
    async fn switch_founding(
        &self,
        member: &Member,
        founded: ConnectionId,
        to: Option<SigId>,
    ) -> Result<Option<String>, CommandError> {
        let Some(from) = founded.founding_signature() else {
            return Ok(None);
        };
        let (new, written) = member
            .switch_founding(founded, from.system_id, to, now())
            .await?;
        let Some(removed) = written else {
            return Ok(None);
        };
        let from = from.sig_id.to_string();
        let action = match to {
            Some(to) => UndoAction::Switched {
                from,
                to: to.to_string(),
            },
            None => UndoAction::SetUnknown { sig_id: from },
        };
        self.model().keep_for_undo(
            self.sink(),
            member.map_id(),
            action,
            undo::Undoable::Removal(removed),
        );
        let listed = polarized_runtime::listed_as(&member.state().await?, new);
        Ok(Some(listed.to_string()))
    }

    /// Records that `connection` was seen at end-of-life `stage` just now.
    pub async fn report_eol(
        &self,
        map_id: UiMapId,
        connection: String,
        stage: topic::EolStage,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member
            .report_eol(args::connection_id(&connection)?, stage.into(), now())
            .await?;
        Ok(())
    }

    /// Clears `connection`'s EOL report, whoever made it.
    pub async fn clear_eol(&self, map_id: UiMapId, connection: String) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member.clear_eol(args::connection_id(&connection)?).await?;
        Ok(())
    }

    /// Records that `connection`'s mass was seen reduced or critical just now.
    pub async fn report_mass(
        &self,
        map_id: UiMapId,
        connection: String,
        mass: topic::MassState,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let id = args::connection_id(&connection)?;
        let written = member.report_mass(id, mass.into(), now()).await?;
        let action = UndoAction::ReportedMass {
            reported_on: connection_name(id),
            mass,
        };
        self.keep_report_for_undo(&member, action, written);
        Ok(())
    }

    /// Clears `connection`'s mass report, whoever made it.
    pub async fn clear_mass(
        &self,
        map_id: UiMapId,
        connection: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member.clear_mass(args::connection_id(&connection)?).await?;
        Ok(())
    }

    /// Sets the kind of signature `sig_id` in `system`, its scan group and
    /// group together, and nothing else of it (#350).
    pub async fn set_signature_kind(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        scan_group: topic::ScanGroup,
        group: topic::SignatureGroup,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        (self.shared.editing_in(&member, key.system_id))
            .set_signature_kind(key, scan_group.into(), group.into())
            .await?;
        Ok(())
    }

    /// Sets the name of signature `sig_id` in `system`, and nothing else of
    /// it (spec #316 §3.4). Blank clears it.
    pub async fn set_signature_name(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        name: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        (self.shared.editing_in(&member, key.system_id))
            .set_signature_name(key, args::blank_to_none(name))
            .await?;
        Ok(())
    }

    /// Sets the hole type seen on wormhole signature `sig_id` in `system`,
    /// for its unknown system (ADR 0009). Blank clears it. It must be one
    /// static data knows.
    pub async fn set_signature_hole(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        hole_type: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        let hole_type = args::blank_to_none(hole_type)
            .map(|t| args::known_hole_type(&t))
            .transpose()?;
        let editing = self.shared.editing_in(&member, key.system_id);
        editing.set_signature_hole(key, hole_type).await?;
        Ok(())
    }

    /// Sets the class wormhole signature `sig_id` in `system` leads into,
    /// by hand, for its unknown system (#171). Blank clears it.
    pub async fn set_signature_class(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        class: Option<String>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        let class = args::blank_to_none(class)
            .map(|c| args::target_class(&c))
            .transpose()?;
        let editing = self.shared.editing_in(&member, key.system_id);
        editing.set_signature_class(key, class).await?;
        Ok(())
    }

    /// Sets the size of wormhole signature `sig_id` in `system`'s hole, by
    /// hand, for its unknown system (#256); `None` clears it. It counts
    /// only while the hole type gives no size, so on a K162 it is the far
    /// end's.
    pub async fn set_signature_size(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        size: Option<Size>,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        let editing = self.shared.editing_in(&member, key.system_id);
        editing
            .set_signature_size(key, size.map(Into::into))
            .await?;
        Ok(())
    }

    /// Names `target` as the system wormhole signature `sig_id` in `system`
    /// leads to ("Leads to", spec #100 §5), in one commit. A sig claimed
    /// later is re-pointed: un-claimed where it is, then, as `pick` says,
    /// claimed onto a connection to `target` whose end in `system` is open,
    /// or written as a new hole founded on it, with `target` added if it is
    /// missing and what was seen on the signature carried over. With
    /// several open ends and [`ConnectionPick::Decide`], nothing is written and
    /// the open holes are returned to pick from. On a founding signature,
    /// nothing is written either: the map previews the cascade removal
    /// that re-points it (spec #100 §8), written by `confirm_removal`.
    /// Refuses `system` itself and Abyssal systems.
    pub async fn lead_to(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        target: u32,
        pick: topic::ConnectionPick,
    ) -> Result<topic::LeadsTo, CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        let target = args::known_system(target)?;
        let choice = match pick {
            topic::ConnectionPick::Decide => ConnectionChoice::Decide,
            topic::ConnectionPick::Existing { connection_id } => {
                ConnectionChoice::Existing(args::connection_id(&connection_id)?)
            }
            topic::ConnectionPick::New => ConnectionChoice::New,
        };
        let state = member.state().await?;
        // Refused before anything is previewed: core's rule for every path.
        polarized_runtime::check_lead_to(&state, &key, Some(target)).map_err(MemberError::Edit)?;
        if let Some(founded) = polarized_runtime::founded_on(&state, &key) {
            return self
                .repoint_founding(&member, &state, key, founded, target, choice)
                .await;
        }
        let editing = self.shared.editing_in(&member, key.system_id);
        match editing.lead_to(key, target, choice, now()).await? {
            LedTo::Claimed(_) | LedTo::Founded(_) => Ok(topic::LeadsTo::Done),
            LedTo::Choose(ids) => Ok(choose(&member.state().await?, key, ids)),
        }
    }

    /// "Leads to" on founding signature `key`, whose connection is
    /// `founded` (spec #100 §8): previews the cascade removal from it that
    /// points the signature at `target` instead, on the hole `choice` says.
    /// With several open ends and [`ConnectionChoice::Decide`], nothing is
    /// previewed yet and the holes come back to pick from. Pointing it where
    /// it already leads changes nothing.
    async fn repoint_founding(
        &self,
        member: &Member,
        state: &MapState,
        key: SignatureKey,
        founded: ConnectionId,
        target: SystemId,
        choice: ConnectionChoice,
    ) -> Result<topic::LeadsTo, CommandError> {
        if founded.low() == target || founded.high() == target {
            return Ok(topic::LeadsTo::Done);
        }
        let onto = match choice {
            ConnectionChoice::Decide => {
                match polarized_runtime::open_connections(state, key.system_id, target)[..] {
                    [] => None,
                    [one] => Some(one),
                    ref several => return Ok(choose(state, key, several.to_vec())),
                }
            }
            ConnectionChoice::Existing(id) => Some(id),
            ConnectionChoice::New => None,
        };
        let repoint = Repoint::To { target, onto };
        self.show_preview(member, PendingRemoval::Repoint { key, repoint })
            .await?
            .map_err(cannot_remove)?;
        Ok(topic::LeadsTo::Previewing)
    }

    /// "Unknown" on wormhole signature `sig_id`'s row in `system`: it leads
    /// nowhere known any more, so its unknown system comes back. A founding
    /// signature previews the cascade removal from its connection that
    /// keeps the signature (spec #100 §8.2), writing nothing until Remove.
    /// A sig claimed later is un-claimed at once, as a plain edit (§6.4). An
    /// unclaimed one is left as it is.
    pub async fn lead_to_unknown(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        let state = member.state().await?;
        polarized_runtime::check_lead_to(&state, &key, None).map_err(MemberError::Edit)?;
        if polarized_runtime::founded_on(&state, &key).is_some() {
            let pending = PendingRemoval::Repoint {
                key,
                repoint: Repoint::Unknown,
            };
            return self
                .show_preview(&member, pending)
                .await?
                .map_err(cannot_remove);
        }
        if let Some(claimant) = polarized_runtime::claimed_by(&state, &key) {
            member.unclaim_signature(claimant, key.system_id).await?;
        }
        Ok(())
    }

    /// Records that the wormhole of signature `sig_id` in `system` was seen
    /// at end-of-life `stage` just now.
    pub async fn report_signature_eol(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        stage: topic::EolStage,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        (self.shared.editing_in(&member, key.system_id))
            .report_signature_eol(key, stage.into(), now())
            .await?;
        Ok(())
    }

    /// Clears the EOL report on signature `sig_id` in `system`, whoever
    /// made it.
    pub async fn clear_signature_eol(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        let editing = self.shared.editing_in(&member, key.system_id);
        editing.clear_signature_eol(key).await?;
        Ok(())
    }

    /// Records that the wormhole of signature `sig_id` in `system` was seen
    /// with its mass reduced or critical just now.
    pub async fn report_signature_mass(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
        mass: topic::MassState,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        let written = (self.shared.editing_in(&member, key.system_id))
            .report_signature_mass(key, mass.into(), now())
            .await?;
        let action = UndoAction::ReportedMass {
            reported_on: key.sig_id.to_string(),
            mass,
        };
        self.keep_report_for_undo(&member, action, written);
        Ok(())
    }

    /// Clears the mass report on signature `sig_id` in `system`, whoever
    /// made it.
    pub async fn clear_signature_mass(
        &self,
        map_id: UiMapId,
        system: u32,
        sig_id: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = args::signature_key(system, &sig_id)?;
        let editing = self.shared.editing_in(&member, key.system_id);
        editing.clear_signature_mass(key).await?;
        Ok(())
    }

    /// Marks `connection` collapsed. It stays on the map, with no estimate.
    pub async fn mark_collapsed(
        &self,
        map_id: UiMapId,
        connection: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let id = args::connection_id(&connection)?;
        let written = member.mark_collapsed(id, now()).await?;
        let action = UndoAction::MarkedCollapsed {
            connection: connection_name(id),
        };
        self.keep_report_for_undo(&member, action, written);
        Ok(())
    }

    /// Offers an undo for a Seen in game report (#336), if it wrote
    /// anything.
    fn keep_report_for_undo(
        &self,
        member: &Member,
        action: UndoAction,
        written: Option<ReportWritten>,
    ) {
        if let Some(written) = written {
            self.model().keep_for_undo(
                self.sink(),
                member.map_id(),
                action,
                undo::Undoable::Report(written),
            );
        }
    }

    /// Overrides when `connection` was first seen.
    pub async fn set_first_seen(
        &self,
        map_id: UiMapId,
        connection: String,
        at: topic::UtcMillis,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        member
            .set_first_seen(args::connection_id(&connection)?, Timestamp(at.0))
            .await?;
        Ok(())
    }
}
