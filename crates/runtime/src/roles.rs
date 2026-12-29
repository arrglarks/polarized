//! A gated map's owner, managers and ACL as this member keeps them
//! (ADR 0018): its own signing key for the map, and the signed snapshots it
//! holds, in its local map record and shared with its sessions. The homes
//! are signed too: see [`homes`](crate::homes).
//!
//! Snapshots come in three ways: signed here ([`Member::edit_acl`],
//! [`Member::sign_managers`], [`Member::hand_over`], [`Member::add_home`]
//! and [`Member::remove_home`]), shown by a peer in the
//! handshake, or sent by a peer during a session. Each way ends in
//! [`Member::insert_snapshots`]: what changes is saved in `map.json`, sent
//! to every connected peer (each session watches
//! [`Member::roles_changed`]) and reported as [`Status::RolesChanged`].
//! Merging an older or equal snapshot changes nothing, so a snapshot passed
//! back to its sender stops there.
//!
//! The app edits the ACL one change at a time with [`Member::edit_acl`].
//! When another manager's ACL at the same version wins the tie-break, this
//! member signs its own changes again on top of the winner, so neither
//! edit is lost (ADR 0018).
//!
//! This member also binds its signing key to its onion address for the map
//! once its service is up, so others can name its key by its characters.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Mutex, MutexGuard};

use polarized_core::{
    Acl, Handover, InvalidSnapshot, ManagersList, MapRoles, MemberBinding, RoleSnapshots,
    SigningKey, SigningPublicKey, Snapshot, SystemId,
};
use polarized_net::OnionAddr;
use polarized_store::{MapRecord, RolesRecord};
use tokio::sync::watch;

use crate::MemberError;
use crate::homes::HomeEdit;
use crate::member::{Member, Status};

/// What a member shares with its sessions about a map with an owner key.
#[derive(Debug)]
pub(crate) struct RolesShared {
    key: SigningKey,
    snapshots: watch::Sender<RoleSnapshots>,
    /// This member's latest ACL edits, until they are built on.
    pending: Mutex<Option<PendingEdits<AclEdit>>>,
    /// The same for its latest home edits.
    pending_homes: Mutex<Option<PendingEdits<HomeEdit>>>,
}

/// The edits behind the latest ACL or home list this member signed, kept so
/// they can be signed again if another signer's at the same version wins the
/// tie-break. Cleared once one at a higher version is in force: whoever
/// signed that built on what they saw, so this member's edits weren't
/// lost, or were undone on purpose. Kept in memory only: an edit that
/// loses after a restart stays lost.
#[derive(Debug)]
pub(crate) struct PendingEdits<E> {
    /// The version this member's latest one was signed at.
    pub version: u64,
    /// In the order made, each on top of the one before.
    pub edits: Vec<E>,
}

impl<E> PendingEdits<E> {
    /// Notes `edit`, which `me` made to the one `in_force` (its version and
    /// signer) and signed at `version`. Earlier edits still count if it was
    /// built on them.
    pub fn add(
        pending: &mut Option<Self>,
        edit: E,
        version: u64,
        in_force: Option<(u64, SigningPublicKey)>,
        me: SigningPublicKey,
    ) {
        let mut edits = match pending.take() {
            Some(p) if in_force == Some((p.version, me)) => p.edits,
            _ => Vec::new(),
        };
        edits.push(edit);
        *pending = Some(Self { version, edits });
    }

    /// Whether another signer's at the same version is the one `in_force`,
    /// so `me`'s edits lost. Clears them if one at a higher version is.
    pub fn lost(
        pending: &mut Option<Self>,
        in_force: Option<(u64, SigningPublicKey)>,
        me: SigningPublicKey,
    ) -> bool {
        let (Some(p), Some((version, signer))) = (pending.as_ref(), in_force) else {
            return false;
        };
        if version > p.version {
            *pending = None;
            return false;
        }
        version == p.version && signer != me
    }
}

/// One change to a gated map's ACL, made on top of the ACL in force
/// ([`Member::edit_acl`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AclEdit {
    /// Turns the ACL on or off.
    SetEnabled(bool),
    /// Adds a character.
    Add(u64),
    /// Removes a character.
    Remove(u64),
}

/// `acl` (no ACL being an empty one that is off) with `edits` made to it:
/// whether it is on, and its characters, ascending.
fn edited(acl: Option<&Acl>, edits: &[AclEdit]) -> (bool, BTreeSet<u64>) {
    let mut enabled = acl.is_some_and(Acl::enabled);
    let mut ids: BTreeSet<u64> = acl
        .map(|a| a.character_ids().iter().copied().collect())
        .unwrap_or_default();
    for edit in edits {
        match *edit {
            AclEdit::SetEnabled(on) => enabled = on,
            AclEdit::Add(id) => {
                ids.insert(id);
            }
            AclEdit::Remove(id) => {
                ids.remove(&id);
            }
        }
    }
    (enabled, ids)
}

/// Whether an ACL that is `enabled` with `ids` admits one of `own`, or
/// doesn't keep anyone out.
fn admits_one_of(enabled: bool, ids: &BTreeSet<u64>, own: &BTreeSet<u64>) -> bool {
    !enabled || !ids.is_disjoint(own)
}

/// Whether going from `before` to an ACL `enabled` with `ids` locks out the
/// member whose characters are `own`. An ACL in force that already admits
/// none of them doesn't lock them out any further, so edits on top of it
/// are allowed.
fn locks_out(
    before: Option<&Acl>,
    enabled: bool,
    ids: &BTreeSet<u64>,
    own: &BTreeSet<u64>,
) -> bool {
    let (was_on, was) = edited(before, &[]);
    admits_one_of(was_on, &was, own) && !admits_one_of(enabled, ids, own)
}

/// Whether `acl` is the one `enabled` with `ids`.
fn same(acl: Option<&Acl>, enabled: bool, ids: &BTreeSet<u64>) -> bool {
    let (was_on, was) = edited(acl, &[]);
    acl.is_some() && was_on == enabled && was == *ids
}

impl RolesShared {
    /// Read from `record`, for a gated map with an owner key. Stored
    /// snapshots that don't read are dropped.
    pub fn of(record: &MapRecord) -> Option<Self> {
        let roles = record.roles.as_ref()?;
        let founding = SigningPublicKey::from_bytes(roles.founding_owner);
        let entries = roles.snapshots.iter().map(Vec::as_slice);
        Some(Self {
            key: SigningKey::from_bytes(roles.signing_key.0),
            snapshots: watch::Sender::new(RoleSnapshots::from_entries(
                record.map_id,
                founding,
                entries,
            )),
            pending: Mutex::new(None),
            pending_homes: Mutex::new(None),
        })
    }

    /// Follows the snapshots kept.
    pub fn subscribe(&self) -> watch::Receiver<RoleSnapshots> {
        self.snapshots.subscribe()
    }

    fn founding_owner(&self) -> SigningPublicKey {
        self.snapshots.borrow().roles().founding_owner()
    }

    /// Whether this member may sign ACLs and home lists.
    pub fn may_sign(&self) -> bool {
        let held = self.snapshots.borrow();
        held.roles().may_sign_acl(self.key.public())
    }

    /// The homes of the signed list in force; `None` if none counts.
    pub fn signed_homes(&self) -> Option<Vec<SystemId>> {
        let held = self.snapshots.borrow();
        Some(held.roles().homes()?.homes().to_vec())
    }

    /// Whether this member should sign the homes in force now (see
    /// [`MapRoles::owes_homes`]).
    pub fn owes_homes(&self) -> bool {
        self.snapshots
            .borrow()
            .roles()
            .owes_homes(self.key.public())
    }

    /// This member's latest home edits. Locked only while the snapshots
    /// are, never the other way round.
    pub fn pending_homes(&self) -> MutexGuard<'_, Option<PendingEdits<HomeEdit>>> {
        self.pending_homes.lock().expect("pending home edits lock")
    }

    /// Whether this member's latest home edits lost the tie-break.
    pub fn lost_home_edits(&self) -> bool {
        let held = self.snapshots.borrow();
        let in_force = held.roles().homes().map(|l| (l.version(), l.signer()));
        PendingEdits::lost(&mut self.pending_homes(), in_force, self.key.public())
    }

    /// Signs with `make`, given what is held, and keeps the result, which
    /// goes to every connected peer. Returns whether what is held changed:
    /// it is then for the caller to save it.
    pub fn sign(
        &self,
        make: impl FnOnce(&MapRoles, &SigningKey) -> Result<Vec<Snapshot>, SignError>,
    ) -> Result<bool, SignError> {
        let mut outcome = Ok(());
        let changed = self.snapshots.send_if_modified(|held| {
            let signed = match make(held.roles(), &self.key) {
                Ok(signed) => signed,
                Err(e) => {
                    outcome = Err(e);
                    return false;
                }
            };
            let mut changed = false;
            for snapshot in signed {
                changed |= held.insert(snapshot);
            }
            changed
        });
        outcome.map(|()| changed)
    }

    /// A new map's record part, with `key` as this member's signing key.
    pub fn record(founding_owner: SigningPublicKey, key: &SigningKey) -> RolesRecord {
        RolesRecord {
            founding_owner: founding_owner.to_bytes(),
            signing_key: polarized_store::SigningSecret(key.to_bytes()),
            snapshots: Vec::new(),
        }
    }
}

/// Why a snapshot couldn't be signed.
#[derive(Debug)]
pub enum SignError {
    /// The map has no owner key: it is ungated, or gated from before ACLs.
    NoOwnerKey,
    /// This member isn't allowed to sign it: only the owner signs managers
    /// lists and handovers, and only the owner or a manager signs an ACL.
    NotPermitted,
    /// It isn't valid, such as an ACL of over 1,000 characters or a
    /// handover to a key that isn't a manager.
    Invalid(InvalidSnapshot),
    /// The ACL would be on with none of this member's characters on it,
    /// so its signer would lock itself out (ADR 0018).
    LocksYouOut,
    /// It was signed and is in force, but couldn't be saved.
    Member(MemberError),
}

impl fmt::Display for SignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoOwnerKey => f.write_str("this map has no owner, so it can't have an ACL"),
            Self::NotPermitted => f.write_str("only the map's owner or a manager can do that"),
            Self::Invalid(e) => e.fmt(f),
            Self::LocksYouOut => f.write_str(
                "that would leave none of your characters on this map's ACL, locking you out",
            ),
            Self::Member(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for SignError {}

impl From<InvalidSnapshot> for SignError {
    fn from(e: InvalidSnapshot) -> Self {
        Self::Invalid(e)
    }
}

/// Whether the ACL in force in `held` admits `character_id`: it is off,
/// there is none, or it lists the character (ADR 0018). The access policy
/// is checked apart from this.
pub(crate) fn admits(held: &RoleSnapshots, character_id: u64) -> bool {
    held.roles()
        .acl()
        .is_none_or(|acl| !acl.enabled() || acl.lists(character_id))
}

/// One more than the highest version among `versions`.
fn next(versions: impl Iterator<Item = u64>) -> u64 {
    versions.max().unwrap_or(0).saturating_add(1)
}

/// The next version of a managers list, above every one held.
fn next_managers_version(roles: &MapRoles) -> u64 {
    next(
        roles
            .managers_lists()
            .map(ManagersList::version)
            .chain(roles.handovers().map(|h| h.managers().version())),
    )
}

impl Member {
    /// The founding owner's public key, in a gated map with one
    /// (ADR 0018).
    pub fn owner_key(&self) -> Option<SigningPublicKey> {
        let shared = self.roles_shared()?;
        Some(shared.founding_owner())
    }

    /// This member's own public signing key for the map, in a gated map
    /// with an owner key.
    pub fn own_signing_key(&self) -> Option<SigningPublicKey> {
        Some(self.roles_shared()?.key.public())
    }

    /// The signed snapshots this member keeps, with the members' bindings
    /// of keys to addresses ([`RoleSnapshots::address_of`],
    /// [`RoleSnapshots::members_at`]). `None` without an owner key.
    pub fn role_snapshots(&self) -> Option<RoleSnapshots> {
        Some(self.roles_shared()?.snapshots.borrow().clone())
    }

    /// The owner, managers, ACL and signed homes in force. `None` without an
    /// owner key.
    pub fn roles(&self) -> Option<MapRoles> {
        Some(self.roles_shared()?.snapshots.borrow().roles().clone())
    }

    /// Whether the map's ACL admits `character_id`: it has none, the ACL
    /// is off, or the ACL lists it (ADR 0018). A map without an owner key
    /// admits every character. The access policy is checked apart from
    /// this.
    pub fn admits(&self, character_id: u64) -> bool {
        self.roles_shared()
            .is_none_or(|shared| admits(&shared.snapshots.borrow(), character_id))
    }

    /// Changes whenever the snapshots this member keeps change. `None`
    /// without an owner key.
    pub fn roles_changed(&self) -> Option<watch::Receiver<RoleSnapshots>> {
        Some(self.roles_shared()?.subscribe())
    }

    /// Keeps the latest valid of each snapshot in `theirs` (see
    /// [`RoleSnapshots`]). If that changes what this member keeps, it is
    /// saved in `map.json`, sent to every connected peer and reported as
    /// [`Status::RolesChanged`]. Returns whether it changed. Snapshots of
    /// another map, or a map without an owner key, change nothing.
    ///
    /// If they hand this member the map without the homes the handover
    /// carried, which clients from before signed homes don't pass on, it
    /// signs the homes that were in force here until now in the same step.
    pub async fn insert_snapshots(&self, theirs: &RoleSnapshots) -> Result<bool, MemberError> {
        let Some(shared) = self.roles_shared() else {
            return Ok(false);
        };
        let mut changed = false;
        shared.snapshots.send_if_modified(|held| {
            let me = shared.key.public();
            let lacked = held.roles().lacks_carried_homes(me);
            let before = held.roles().homes().map(|list| list.homes().to_vec());
            changed = held.merge(theirs).unwrap_or(false);
            if !lacked
                && held.roles().lacks_carried_homes(me)
                && let Some(homes) = before
                && let Ok(list) = held.roles().sign_homes(&shared.key, homes)
            {
                held.insert(Snapshot::Homes(list));
            }
            changed
        });
        if changed {
            self.saved_snapshots().await?;
            self.reapply_lost_edits().await?;
            self.reapply_lost_home_edits().await?;
        }
        Ok(changed)
    }

    /// Makes one change to the ACL in force (none being an empty one that
    /// is off) and signs the result one version above every ACL held. It
    /// is kept, saved and sent to every connected peer as
    /// [`insert_snapshots`](Self::insert_snapshots) does. An edit that changes nothing signs nothing.
    ///
    /// Refused with [`SignError::LocksYouOut`] when the ACL would then be
    /// on with none of this member's characters on it. Those are the ones
    /// switched on for the map, and the ones on its roster under this
    /// member's address, whether switched on now or not. While that address
    /// isn't known yet, they are only the ones switched on.
    ///
    /// The edit is remembered: if another manager's ACL at the same version
    /// wins the tie-break, it is made again on top of the winner.
    pub async fn edit_acl(&self, edit: AclEdit) -> Result<(), SignError> {
        let shared = self.roles_shared().ok_or(SignError::NoOwnerKey)?;
        let own = self.own_characters().await.map_err(SignError::Member)?;
        self.sign(|roles, key| {
            let me = key.public();
            if !roles.may_sign_acl(me) {
                return Err(SignError::NotPermitted);
            }
            let in_force = roles.acl();
            let (enabled, ids) = edited(in_force, &[edit]);
            if same(in_force, enabled, &ids) {
                return Ok(Vec::new());
            }
            if locks_out(in_force, enabled, &ids, &own) {
                return Err(SignError::LocksYouOut);
            }
            let version = next(roles.acls().map(Acl::version));
            let signed = Acl::sign(key, version, enabled, ids.into_iter().collect())?;
            let mut pending = shared.pending.lock().expect("pending edits lock");
            let in_force = in_force.map(|a| (a.version(), a.signer()));
            PendingEdits::add(&mut pending, edit, version, in_force, me);
            Ok(vec![Snapshot::Acl(signed)])
        })
        .await
    }

    /// If another manager's ACL at the version of this member's latest
    /// edits won the tie-break, makes those edits again on top of it. They
    /// are dropped instead when this member may no longer sign, or when
    /// they would now lock it out.
    async fn reapply_lost_edits(&self) -> Result<(), MemberError> {
        let Some(shared) = self.roles_shared() else {
            return Ok(());
        };
        let me = shared.key.public();
        let lost = |roles: &MapRoles, pending: &mut Option<PendingEdits<AclEdit>>| {
            let in_force = roles.acl().map(|a| (a.version(), a.signer()));
            PendingEdits::lost(pending, in_force, me)
        };
        {
            let held = shared.snapshots.borrow();
            let mut pending = shared.pending.lock().expect("pending edits lock");
            if !lost(held.roles(), &mut pending) {
                return Ok(());
            }
        }
        let own = self.own_characters().await?;
        let signed = self
            .sign(|roles, key| {
                let mut pending = shared.pending.lock().expect("pending edits lock");
                if !lost(roles, &mut pending) {
                    return Ok(Vec::new());
                }
                let Some(p) = pending.take() else {
                    return Ok(Vec::new());
                };
                if !roles.may_sign_acl(me) {
                    return Ok(Vec::new());
                }
                let in_force = roles.acl();
                let (enabled, ids) = edited(in_force, &p.edits);
                if same(in_force, enabled, &ids) || locks_out(in_force, enabled, &ids, &own) {
                    return Ok(Vec::new());
                }
                let version = next(roles.acls().map(Acl::version));
                let Ok(signed) = Acl::sign(key, version, enabled, ids.into_iter().collect()) else {
                    return Ok(Vec::new());
                };
                *pending = Some(PendingEdits {
                    version,
                    edits: p.edits,
                });
                Ok(vec![Snapshot::Acl(signed)])
            })
            .await;
        match signed {
            Ok(()) => Ok(()),
            Err(SignError::Member(e)) => Err(e),
            // Not reached: the closure refuses nothing.
            Err(_) => Ok(()),
        }
    }

    /// This member's characters, for the check that it doesn't lock itself
    /// out: those switched on for the map, and those on its roster under
    /// this member's own address. A character is on the roster only some
    /// time after it is switched on: once its login is saved, the address
    /// is known and the entry is written.
    async fn own_characters(&self) -> Result<BTreeSet<u64>, MemberError> {
        let mut own: BTreeSet<u64> = self.switched_on().into_iter().collect();
        let Some(addr) = self.own_addr().borrow().clone() else {
            return Ok(own);
        };
        let roster = self.state().await?.roster;
        own.extend(
            roster
                .into_iter()
                .filter(|e| e.member == addr.as_str())
                .map(|e| e.character_id),
        );
        Ok(own)
    }

    /// Signs an ACL: whether it is on, and the characters it admits, one
    /// version above every ACL held. Only the owner or a manager can. It is
    /// kept, saved and sent to every connected peer as
    /// [`insert_snapshots`](Self::insert_snapshots) does.
    ///
    /// Test fixture: it doesn't check that a signer keeps a character of
    /// its own on it, and isn't made again if it loses a tie-break, so it
    /// is built only with the `fixtures` feature. The app edits through
    /// [`edit_acl`](Self::edit_acl), which does both.
    #[cfg(feature = "fixtures")]
    pub async fn sign_acl(&self, enabled: bool, characters: Vec<u64>) -> Result<(), SignError> {
        self.sign(|roles, key| {
            let me = key.public();
            if !roles.may_sign_acl(me) {
                return Err(SignError::NotPermitted);
            }
            let version = next(roles.acls().map(Acl::version));
            Ok(vec![Snapshot::Acl(Acl::sign(
                key, version, enabled, characters,
            )?)])
        })
        .await
    }

    /// Signs the list of managers, as the owner, one version above every
    /// list held. If it leaves out the manager who signed the homes in
    /// force, signs those homes again with it, so that they don't go back to
    /// an older list.
    pub async fn sign_managers(&self, managers: Vec<SigningPublicKey>) -> Result<(), SignError> {
        self.sign_with_homes(move |roles, key, homes| {
            let me = key.public();
            if !roles.is_owner(me) {
                return Err(SignError::NotPermitted);
            }
            let version = next_managers_version(roles);
            let list = ManagersList::sign(key, version, managers)?;
            let voids_homes = roles
                .homes()
                .is_some_and(|l| l.signer() != me && !list.contains(l.signer()));
            // The version comes from the lists that still count then, not
            // from the removed manager's, who may have inflated it.
            let mut after = roles.clone();
            after.insert_managers(list.clone());
            let mut signed = vec![Snapshot::Managers(list)];
            // Fails only if another manager inflated a version too. That
            // must not keep the owner from removing this one.
            if voids_homes
                && let Some(homes) = homes
                && let Ok(homes) = after.sign_homes(key, homes)
            {
                signed.push(Snapshot::Homes(homes));
            }
            Ok(signed)
        })
        .await
    }

    /// Hands ownership over to `to`, which must be a current manager, as
    /// the owner: signs the next link of the ownership chain. It carries
    /// this member's own managers list, signed first from the managers in
    /// force if it has none of its own, and the ACL in force, which stays in
    /// force after the handover until a newer one supersedes it. The homes
    /// in force go with it in a snapshot of their own, and stay in force
    /// until the new owner has signed them.
    pub async fn hand_over(&self, to: SigningPublicKey) -> Result<(), SignError> {
        self.sign_with_homes(move |roles, key, homes| {
            let me = key.public();
            if !roles.is_owner(me) {
                return Err(SignError::NotPermitted);
            }
            let mut signed = Vec::new();
            let own = roles.managers_lists().find(|l| l.signer() == me).cloned();
            let list = match own {
                Some(list) => list,
                None => {
                    let version = next_managers_version(roles);
                    let list = ManagersList::sign(key, version, roles.managers().to_vec())?;
                    signed.push(Snapshot::Managers(list.clone()));
                    list
                }
            };
            let acl = roles.acl().cloned();
            let version = next(roles.handovers().map(Handover::version));
            let link = Handover::sign(key, version, to, list, acl)?;
            let carried = homes.map(|homes| roles.sign_carried_homes(key, &link, homes));
            signed.push(Snapshot::Handover(link));
            match carried {
                Some(Ok(carried)) => signed.push(Snapshot::CarriedHomes(carried)),
                // The homes in force are a manager's, who stays one: they
                // stay in force by themselves.
                Some(Err(InvalidSnapshot::NoLaterVersion)) | None => {}
                Some(Err(e)) => return Err(e.into()),
            }
            Ok(signed)
        })
        .await
    }

    /// Test fixture: forks the ownership chain, as the owner, the way a
    /// dishonest or restored-from-backup owner could: hands ownership over
    /// at one version both to `to` and to a stranger's key, making both
    /// managers first. An honest app never signs this, so it is built only
    /// with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn fork_ownership(&self, to: SigningPublicKey) -> Result<(), SignError> {
        self.sign(|roles, key| {
            if !roles.is_owner(key.public()) {
                return Err(SignError::NotPermitted);
            }
            let stranger = SigningKey::generate().public();
            let mut managers = roles.managers().to_vec();
            managers.extend([to, stranger]);
            managers.sort();
            managers.dedup();
            let list = ManagersList::sign(key, next_managers_version(roles), managers)?;
            let acl = roles.acl().cloned();
            let version = next(roles.handovers().map(Handover::version));
            Ok(vec![
                Snapshot::Managers(list.clone()),
                Snapshot::Handover(Handover::sign(key, version, to, list.clone(), acl.clone())?),
                Snapshot::Handover(Handover::sign(key, version, stranger, list, acl)?),
            ])
        })
        .await
    }

    /// Signs with `make`, given what is held, and keeps the result.
    pub(crate) async fn sign(
        &self,
        make: impl FnOnce(&MapRoles, &SigningKey) -> Result<Vec<Snapshot>, SignError>,
    ) -> Result<(), SignError> {
        let shared = self.roles_shared().ok_or(SignError::NoOwnerKey)?;
        if !shared.sign(make)? {
            return Ok(());
        }
        self.saved_snapshots().await.map_err(SignError::Member)
    }

    /// The founding owner's key and this member's signing key, for the
    /// handshake.
    pub(crate) fn owner_and_signing_key(&self) -> Option<(SigningPublicKey, SigningKey)> {
        let shared = self.roles_shared()?;
        Some((shared.founding_owner(), shared.key.clone()))
    }

    /// Binds this member's signing key to `addr`, its own address for the
    /// map, once its service is up.
    pub(crate) async fn bind_own_addr(&self, addr: &OnionAddr) {
        let Some(shared) = self.roles_shared() else {
            return;
        };
        let binding = MemberBinding::sign(&shared.key, self.map_id(), addr.public_key());
        let changed = shared
            .snapshots
            .send_if_modified(|held| held.insert(Snapshot::Binding(binding)));
        if changed {
            // Best effort: it is signed again on the next start.
            let _ = self.saved_snapshots().await;
        }
    }

    /// The snapshots changed: saves the latest in `map.json` and reports
    /// it. Each save takes what is held then, so a failed one is put right
    /// by the next.
    pub(crate) async fn saved_snapshots(&self) -> Result<(), MemberError> {
        self.report(Status::RolesChanged);
        let member = self.clone();
        self.with_files(move |files| {
            let Some(roles) = member.roles_shared() else {
                return Ok(());
            };
            let entries = roles.snapshots.borrow().to_entries();
            files
                .update_record(|r| {
                    if let Some(roles) = &mut r.roles {
                        roles.snapshots = entries;
                    }
                })
                .map_err(MemberError::Store)
        })
        .await?
    }
}
