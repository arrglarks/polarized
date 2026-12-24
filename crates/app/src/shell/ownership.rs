//! A gated map's managers and ownership (ADR 0018, #406): the owner makes
//! members managers and removes them, and hands ownership over to a
//! manager; the new owner chooses whether to keep the previous one on as a
//! manager. Members are named by their characters on the roster, through
//! the signed bindings of their keys to their onion addresses.
//!
//! The runtime signs and sends; this only decides what the UI may offer,
//! in the `active_map_peers` topic's [`OwnershipControls`].

use polarized_runtime::{
    MapRoles, Member, OnionAddr, Ownership, RoleSnapshots, RosterEntry, SignError, SigningPublicKey,
};

use super::*;
use crate::topic::{OwnershipControls, RoleMember};

impl<S: Sink> Shell<S> {
    /// Makes the member with signing key `key` (from the `active_map_peers`
    /// topic) a manager of the gated map `map_id`, as its owner: signs the
    /// next managers list and sends it to every peer.
    pub async fn add_manager(&self, map_id: UiMapId, key: String) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = parse_key(&key)?;
        let roles = owned_roles(&member)?;
        if roles.is_owner(key) {
            return Err(CommandError::new(
                ErrorKind::InvalidArgument,
                "the owner can't be one of its own managers",
            ));
        }
        let mut managers = roles.managers().to_vec();
        managers.push(key);
        self.sign_managers(&member, &roles, managers).await
    }

    /// Takes the manager with signing key `key` off the gated map `map_id`'s
    /// managers, as its owner. The ACLs it signed stop counting; if it
    /// signed the homes in force, they stay, signed again by this member.
    pub async fn remove_manager(&self, map_id: UiMapId, key: String) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = parse_key(&key)?;
        let roles = owned_roles(&member)?;
        let managers = roles.managers().iter().copied().filter(|m| *m != key);
        self.sign_managers(&member, &roles, managers.collect())
            .await
    }

    /// Hands ownership of the gated map `map_id` over to the manager with
    /// signing key `key`, as its owner. The UI asks the user first: this
    /// member can't take it back.
    pub async fn hand_over_ownership(
        &self,
        map_id: UiMapId,
        key: String,
    ) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let key = parse_key(&key)?;
        let roles = owned_roles(&member)?;
        if !roles.managers().contains(&key) {
            return Err(CommandError::new(
                ErrorKind::InvalidArgument,
                "ownership can only go to a manager",
            ));
        }
        member.hand_over(key).await.map_err(sign_error)?;
        self.shared
            .changed(&self.model(), Change::Roles(member.map_id()));
        Ok(())
    }

    /// Answers no to [`OwnershipControls::previous_owner`] for the gated
    /// map `map_id`: signs the managers in force as this new owner's own
    /// list, without the previous owner.
    pub async fn decline_previous_owner(&self, map_id: UiMapId) -> Result<(), CommandError> {
        let member = self.member(&map_id)?;
        let roles = owned_roles(&member)?;
        let managers = roles.managers().to_vec();
        self.sign_managers(&member, &roles, managers).await
    }

    /// Test fixture: forks the gated map `map_id`'s ownership chain, as its
    /// owner, handing ownership over both to the manager with key `key` and
    /// to a stranger. Built only with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn fork_ownership(&self, map_id: &UiMapId, key: &str) {
        let member = self.member(map_id).unwrap();
        member
            .fork_ownership(parse_key(key).unwrap())
            .await
            .unwrap();
        self.shared
            .changed(&self.model(), Change::Roles(member.map_id()));
    }

    /// Signs `managers` as `roles`' owner's list, never with the owner on
    /// it, and pushes the topic.
    async fn sign_managers(
        &self,
        member: &Member,
        roles: &MapRoles,
        mut managers: Vec<SigningPublicKey>,
    ) -> Result<(), CommandError> {
        managers.retain(|m| !roles.is_owner(*m));
        managers.sort();
        managers.dedup();
        member.sign_managers(managers).await.map_err(sign_error)?;
        self.shared
            .changed(&self.model(), Change::Roles(member.map_id()));
        Ok(())
    }
}

/// Whether this member owns `member`'s map now: it has an owner key, the
/// chain isn't forked, and this member is at its end.
pub(super) fn is_owner(member: &Member) -> bool {
    let (Some(roles), Some(me)) = (member.roles(), member.own_signing_key()) else {
        return false;
    };
    roles.is_owner(me)
}

/// `member`'s roles, if this member owns the map; otherwise why not.
fn owned_roles(member: &Member) -> Result<MapRoles, CommandError> {
    let roles = member
        .roles()
        .ok_or_else(|| sign_error(SignError::NoOwnerKey))?;
    match roles.ownership() {
        Ownership::Forked(_) => Err(CommandError::new(
            ErrorKind::Map,
            "the map's ownership forked, so nobody can change the managers until the group moves to a new map",
        )),
        Ownership::Owned(owner) if Some(owner) == member.own_signing_key() => Ok(roles),
        Ownership::Owned(_) => Err(sign_error(SignError::NotPermitted)),
    }
}

/// The `active_map_peers` topic's controls for `member`'s map, named by
/// `roster` (empty if it hasn't been read).
pub(super) fn controls(member: &Member, roster: &[RosterEntry]) -> Option<OwnershipControls> {
    let snapshots = member.role_snapshots()?;
    let me = member.own_signing_key()?;
    let roles = snapshots.roles();
    let frozen = matches!(roles.ownership(), Ownership::Forked(_));
    let is_owner = roles.is_owner(me);
    let mut controls = OwnershipControls {
        is_owner,
        frozen,
        managers: Vec::new(),
        candidates: Vec::new(),
        previous_owner: None,
    };
    if !is_owner {
        return Some(controls);
    }
    let named = |key| role_member(&snapshots, roster, Some(me), key);
    let managers = roles.managers();
    controls.managers = managers.iter().map(|k| named(*k)).collect();
    let mut candidates: Vec<_> = snapshots
        .bindings()
        .map(|b| b.signer())
        .filter(|k| *k != me && !managers.contains(k))
        .collect();
    candidates.sort();
    candidates.dedup();
    controls.candidates = candidates.into_iter().map(named).collect();
    controls.previous_owner = previous_owner(roles, me)
        .filter(|k| !managers.contains(k))
        .map(named);
    Some(controls)
}

/// The member that handed ownership over to `me`, while `me` hasn't
/// signed a managers list of its own since.
fn previous_owner(roles: &MapRoles, me: SigningPublicKey) -> Option<SigningPublicKey> {
    let link = roles
        .handovers()
        .filter(|h| h.to() == me)
        .max_by_key(|h| h.version())?;
    let carried = link.managers().version();
    let signed_since = roles
        .managers_lists()
        .any(|l| l.signer() == me && l.version() > carried);
    (!signed_since).then(|| link.signer())
}

/// `member`'s map's roster as the model holds it: empty until it is read.
pub(super) fn roster_of<'a>(model: &'a Model, member: &Member) -> &'a [RosterEntry] {
    (model.maps.get(&member.map_id())).map_or(&[], |m| m.roster.as_slice())
}

/// The member with signing key `key`, named by its characters on `roster`
/// through the address it bound the key to. `me` is this member's own key.
pub(super) fn role_member(
    snapshots: &RoleSnapshots,
    roster: &[RosterEntry],
    me: Option<SigningPublicKey>,
    key: SigningPublicKey,
) -> RoleMember {
    let address = snapshots.address_of(key).map(OnionAddr::from_public_key);
    let mut characters: Vec<String> = match &address {
        Some(address) => roster
            .iter()
            .filter(|e| e.member == address.as_str())
            .map(|e| e.name.clone())
            .collect(),
        None => Vec::new(),
    };
    characters.sort_by_key(|n| (n.to_lowercase(), n.clone()));
    characters.dedup();
    RoleMember {
        key: key.to_hex(),
        characters,
        short_address: address.map(|a| sharing::short(a.as_str())),
        you: me == Some(key),
    }
}

/// A signing key as the topic gives it: 64 hex digits.
fn parse_key(text: &str) -> Result<SigningPublicKey, CommandError> {
    SigningPublicKey::from_hex(text).ok_or_else(|| {
        CommandError::new(
            ErrorKind::InvalidArgument,
            format!("{text:?} isn't a member's signing key"),
        )
    })
}

fn sign_error(e: SignError) -> CommandError {
    match e {
        SignError::NoOwnerKey
        | SignError::NotPermitted
        | SignError::Invalid(_)
        | SignError::LocksYouOut => CommandError::new(ErrorKind::InvalidArgument, e),
        SignError::Member(e) => e.into(),
    }
}
