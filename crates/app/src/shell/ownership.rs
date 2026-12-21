//! A gated map's managers and ownership (ADR 0018, #406): the owner makes
//! members managers and removes them, and hands ownership over to a
//! manager; the new owner chooses whether to keep the previous one on as a
//! manager. Members are named by their characters on the roster, through
//! the signed bindings of their keys to their onion addresses.
//!
//! The runtime signs and sends; this only decides what the UI may offer,
//! in the `active_map_peers` topic's [`OwnershipControls`].

use polarized_runtime::{
    MapRoles, MapState, Member, OnionAddr, Ownership, RoleSnapshots, SignError, SigningPublicKey,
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
        if roles.owner() == Some(key) {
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
    /// managers, as its owner. The ACLs it signed stop counting.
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
        self.shared.peers_changed(&member);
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
        self.shared.peers_changed(&member);
    }

    /// Signs `managers` as `roles`' owner's list, never with the owner on
    /// it, and pushes the topic.
    async fn sign_managers(
        &self,
        member: &Member,
        roles: &MapRoles,
        mut managers: Vec<SigningPublicKey>,
    ) -> Result<(), CommandError> {
        managers.retain(|m| Some(*m) != roles.owner());
        managers.sort();
        managers.dedup();
        member.sign_managers(managers).await.map_err(sign_error)?;
        self.shared.peers_changed(member);
        Ok(())
    }
}

/// Whether this member owns `member`'s map now: it has an owner key, the
/// chain isn't forked, and this member is at its end.
pub(super) fn is_owner(member: &Member) -> bool {
    member
        .roles()
        .is_some_and(|roles| roles.owner().is_some() && roles.owner() == member.own_signing_key())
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
/// the roster in `state` (if it has been read).
pub(super) fn controls(member: &Member, state: Option<&MapState>) -> Option<OwnershipControls> {
    let snapshots = member.role_snapshots()?;
    let me = member.own_signing_key()?;
    let roles = snapshots.roles();
    let frozen = matches!(roles.ownership(), Ownership::Forked(_));
    let is_owner = roles.owner() == Some(me);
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
    let named = |key| role_member(&snapshots, state, key);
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

/// The member with signing key `key`, named by its roster characters.
fn role_member(
    snapshots: &RoleSnapshots,
    state: Option<&MapState>,
    key: SigningPublicKey,
) -> RoleMember {
    let address = snapshots.address_of(key).map(OnionAddr::from_public_key);
    let mut characters: Vec<String> = match (&address, state) {
        (Some(address), Some(state)) => state
            .roster
            .iter()
            .filter(|e| e.member == address.as_str())
            .map(|e| e.name.clone())
            .collect(),
        _ => Vec::new(),
    };
    characters.sort_by_key(|n| (n.to_lowercase(), n.clone()));
    characters.dedup();
    RoleMember {
        key: to_hex(&key.to_bytes()),
        characters,
        short_address: address.map(|a| sharing::short(a.as_str())),
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A signing key as the topic gives it: 64 hex digits.
fn parse_key(text: &str) -> Result<SigningPublicKey, CommandError> {
    let invalid = || {
        CommandError::new(
            ErrorKind::InvalidArgument,
            format!("{text:?} isn't a member's signing key"),
        )
    };
    if text.len() != 64 || !text.is_ascii() {
        return Err(invalid());
    }
    let mut bytes = [0; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| invalid())?;
    }
    Ok(SigningPublicKey::from_bytes(bytes))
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
