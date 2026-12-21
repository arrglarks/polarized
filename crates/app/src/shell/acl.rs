//! A gated map's owner, managers and ACL in the Network menu (ADR 0018):
//! shown to every member, and edited there by the owner and managers.
//!
//! Each edit is one change on top of the ACL in force. The runtime signs
//! it, refuses one that would lock this member out, sends it to every
//! peer, and makes it again if another manager's edit at the same version
//! wins the tie-break. The app only turns the outcome into words.

use polarized_esi::{EntityKind, PublicEsiError};
use polarized_runtime::{
    AccessPolicy, AclEdit, InvalidSnapshot, Member, OnionAddr, RoleSnapshots, RosterEntry,
    SignError, SigningPublicKey,
};

use super::gate::{look_up, names, unreachable};
use super::names::EsiNames;
use super::{Model, Shared, Shell, Sink};
use crate::error::{CommandError, ErrorKind};
use crate::topic::{
    AclCharacter, AclEditOutcome, CharacterCheck, CharacterId, CheckVerdict, EntityName, PeersAcl,
    RoleHolder, UiAclEdit, UiMapId,
};

impl<S: Sink> Shell<S> {
    /// The character EVE calls `name` exactly, with its corporation and
    /// alliance and whether they are in map `map_id`'s access policy: what
    /// adding it to the ACL asks the user to confirm. A character outside
    /// the policy is only warned about, since the ACL can't let it in.
    /// Fails with `InvalidArgument` if no character has that name, and
    /// with `EsiUnreachable` if ESI can't be asked.
    pub async fn resolve_acl_character(
        &self,
        map_id: UiMapId,
        name: String,
    ) -> Result<CharacterCheck, CommandError> {
        let member = self.member(&map_id)?;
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
        let looked_up = look_up(&self.shared.poller, &[id])
            .await
            .map_err(|_| unreachable())?;
        let affiliation = looked_up.found.into_iter().find(|a| a.character_id == id);
        let ids: Vec<u32> = affiliation
            .iter()
            .flat_map(|a| std::iter::once(a.corporation_id).chain(a.alliance_id))
            .collect();
        let named = names(&self.shared.poller, &ids).await.unwrap_or_default();
        let entity = |id: u32| EntityName {
            id,
            name: named.get(&id).cloned(),
        };
        let verdict = match (member.policy(), &affiliation) {
            (Some(policy), Some(a)) if !passes(policy, a.corporation_id, a.alliance_id) => {
                CheckVerdict::NotAllowed
            }
            (_, Some(_)) => CheckVerdict::Passes,
            (_, None) => CheckVerdict::NotAllowed,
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
        self.shared.peers_changed(&member);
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
        let roster = model
            .maps
            .get(&member.map_id())
            .map_or(&[][..], |m| m.roster.as_slice());
        let holder = |key: SigningPublicKey| RoleHolder {
            characters: named_by(&snapshots, roster, key),
            you: me == Some(key),
        };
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
            .collect();
        Some(PeersAcl {
            owner: roles.owner().map(holder),
            // The owner's controls list them (`OwnershipControls`).
            managers: (!super::ownership::is_owner(member))
                .then(|| roles.managers().iter().copied().map(holder).collect()),
            on: acl.is_some_and(polarized_runtime::Acl::enabled),
            characters,
            max: u32::try_from(polarized_runtime::Acl::MAX_CHARACTERS).unwrap_or(u32::MAX),
            can_edit: me.is_some_and(|k| roles.owner() == Some(k) || roles.managers().contains(&k)),
        })
    }
}

/// The names of the characters on `roster` of the member whose signing key
/// is `key`, through the address it bound the key to.
fn named_by(
    snapshots: &RoleSnapshots,
    roster: &[RosterEntry],
    key: SigningPublicKey,
) -> Vec<String> {
    let Some(onion) = snapshots.address_of(key) else {
        return Vec::new();
    };
    let address = OnionAddr::from_public_key(onion);
    roster
        .iter()
        .filter(|e| e.member == address.as_str())
        .map(|e| e.name.clone())
        .collect()
}

fn passes(policy: &AccessPolicy, corporation: u32, alliance: Option<u32>) -> bool {
    policy.passes(corporation, alliance)
}

/// `text` with a capital letter and a full stop, to show as is.
fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    format!("{}{}.", first.to_uppercase(), chars.as_str())
}
