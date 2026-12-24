//! A gated map's owner, managers and ACL in the Network menu (ADR 0018):
//! shown to every member, and edited there by the owner and managers.
//!
//! Each edit is one change on top of the ACL in force. The runtime signs
//! it, refuses one that would lock this member out, sends it to every
//! peer, and makes it again if another manager's edit at the same version
//! wins the tie-break. The app only turns the outcome into words.

use std::time::SystemTime;

use polarized_esi::{EntityKind, PublicEsiError};
use polarized_gate::EsiAffiliations;
use polarized_runtime::{AclEdit, InvalidSnapshot, Member, SignError, Verdict, check_policy};

use super::changes::Change;
use super::gate::{names, unreachable};
use super::names::EsiNames;
use super::ownership::{is_owner, role_member, roster_of};
use super::{Model, Shared, Shell, Sink};
use crate::error::{CommandError, ErrorKind};
use crate::topic::{
    AclCharacter, AclEditOutcome, CharacterCheck, CharacterId, EntityName, PeersAcl, UiAclEdit,
    UiMapId,
};

impl<S: Sink> Shell<S> {
    /// The character EVE calls `name` exactly, with its corporation and
    /// alliance and whether they are in map `map_id`'s access policy: what
    /// adding it to the ACL asks the user to confirm. A character outside
    /// the policy, or one ESI leaves out of its answer, is only warned
    /// about, since the ACL can't let it in.
    /// Fails with `InvalidArgument` if no character has that name, and
    /// with `EsiUnreachable` if ESI can't be asked.
    pub async fn resolve_acl_character(
        &self,
        map_id: UiMapId,
        name: String,
    ) -> Result<CharacterCheck, CommandError> {
        let member = self.member(&map_id)?;
        let Some(policy) = member.policy() else {
            return Err(CommandError::new(
                ErrorKind::InvalidArgument,
                "this map isn't gated, so it has no ACL",
            ));
        };
        let name = name.trim();
        let unknown = || {
            CommandError::new(
                ErrorKind::InvalidArgument,
                format!("No character is called “{name}”. EVE needs the exact name."),
            )
        };
        if name.is_empty() {
            return Err(unknown());
        }
        let found = match self.shared.poller.resolve_name(name).await {
            Ok(found) => found,
            // Such as a name too long for ESI.
            Err(PublicEsiError::Refused) => Vec::new(),
            Err(PublicEsiError::Unreachable { .. }) => return Err(unreachable()),
        };
        let character = found
            .into_iter()
            .find(|e| e.kind == EntityKind::Character)
            .ok_or_else(unknown)?;
        let id = u64::from(character.id);
        let lookup = EsiAffiliations(&*self.shared.poller);
        let checked = check_policy(&lookup, policy, &[id], SystemTime::now()).await;
        if checked.unreachable {
            return Err(unreachable());
        }
        let check = checked.characters.get(&id);
        let affiliation = check.and_then(|c| c.affiliation);
        let verdict = check.map_or(Verdict::Unverifiable, |c| c.verdict).into();
        let ids: Vec<u32> = affiliation
            .iter()
            .flat_map(|a| std::iter::once(a.corporation_id).chain(a.alliance_id))
            .collect();
        let named = names(&self.shared.poller, &ids).await.unwrap_or_default();
        let entity = |id: u32| EntityName {
            id,
            name: named.get(&id).cloned(),
        };
        Ok(CharacterCheck {
            character_id: CharacterId(id),
            name: character.name,
            verdict,
            corporation: affiliation.as_ref().map(|a| entity(a.corporation_id)),
            alliance: affiliation.and_then(|a| a.alliance_id).map(entity),
        })
    }

    /// Makes `edit` to map `map_id`'s ACL, on top of the ACL in force, and
    /// signs and sends the result. An edit the runtime refuses (this member
    /// isn't the owner or a manager, the ACL is full, or it would lock this
    /// member out) changes nothing and says why.
    pub async fn edit_acl(
        &self,
        map_id: UiMapId,
        edit: UiAclEdit,
    ) -> Result<AclEditOutcome, CommandError> {
        let member = self.member(&map_id)?;
        let edit = match edit {
            UiAclEdit::SetOn { on } => AclEdit::SetEnabled(on),
            UiAclEdit::Add { character_id } => AclEdit::Add(character_id.0),
            UiAclEdit::Remove { character_id } => AclEdit::Remove(character_id.0),
        };
        let outcome = match member.edit_acl(edit).await {
            Ok(()) => AclEditOutcome::Signed,
            Err(SignError::Member(e)) => return Err(e.into()),
            Err(SignError::Invalid(InvalidSnapshot::TooMany(_))) => AclEditOutcome::Refused {
                reason: format!(
                    "The ACL is full: it holds at most {} characters.",
                    polarized_runtime::Acl::MAX_CHARACTERS
                ),
            },
            Err(e) => AclEditOutcome::Refused {
                reason: sentence(&e.to_string()),
            },
        };
        self.shared
            .changed(&self.model(), Change::Roles(member.map_id()));
        Ok(outcome)
    }
}

impl<S: Sink> Shared<S> {
    /// What the Network menu shows of `member`'s owner, managers and ACL,
    /// with the names known so far in `names`. `None` for a map without an
    /// owner key.
    pub(super) fn acl_view(
        &self,
        member: &Member,
        model: &Model,
        names: &mut EsiNames,
    ) -> Option<PeersAcl> {
        let snapshots = member.role_snapshots()?;
        let roles = snapshots.roles();
        let me = member.own_signing_key();
        let roster = roster_of(model, member);
        let holder = |key| role_member(&snapshots, roster, me, key);
        let acl = roles.acl();
        let characters = acl
            .map(|a| a.character_ids())
            .unwrap_or_default()
            .iter()
            .map(|&id| AclCharacter {
                character_id: CharacterId(id),
                name: roster
                    .iter()
                    .find(|e| e.character_id == id)
                    .map(|e| e.name.clone())
                    .or_else(|| names.get(id)),
            })
            .collect::<Vec<_>>();
        let max = polarized_runtime::Acl::MAX_CHARACTERS;
        Some(PeersAcl {
            owner: roles.owner().map(holder),
            // The owner's controls list them (`OwnershipControls`).
            managers: (!is_owner(member))
                .then(|| roles.managers().iter().copied().map(holder).collect()),
            on: acl.is_some_and(polarized_runtime::Acl::enabled),
            full: characters.len() >= max,
            characters,
            max: u32::try_from(max).unwrap_or(u32::MAX),
            can_edit: me.is_some_and(|k| roles.may_sign_acl(k)),
        })
    }
}

/// `text` with a capital letter and a full stop, to show as is.
pub(super) fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    format!("{}{}.", first.to_uppercase(), chars.as_str())
}
