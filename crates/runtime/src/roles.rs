//! A gated map's owner, managers and ACL as this member keeps them
//! (ADR 0018): its own signing key for the map, and the signed snapshots it
//! holds, in its local map record and shared with its sessions.
//!
//! Snapshots come in three ways: signed here ([`Member::sign_acl`],
//! [`Member::sign_managers`], [`Member::hand_over`]), shown by a peer in the
//! handshake, or sent by a peer during a session. Each way ends in
//! [`Member::insert_snapshots`]: what changes is saved in `map.json`, sent
//! to every connected peer (each session watches
//! [`Member::roles_changed`]) and reported as [`Status::RolesChanged`].
//! Merging an older or equal snapshot changes nothing, so a snapshot passed
//! back to its sender stops there.
//!
//! This member also binds its signing key to its onion address for the map
//! once its service is up, so others can name its key by its characters.

use std::fmt;

use polarized_core::{
    Acl, Handover, InvalidSnapshot, ManagersList, MapRoles, MemberBinding, MemberKey,
    MemberPublicKey, RoleSnapshots, Snapshot,
};
use polarized_net::OnionAddr;
use polarized_store::{AclRecord, MapRecord};
use tokio::sync::watch;

use crate::MemberError;
use crate::member::{Member, Status};

/// What a member shares with its sessions about a map with an owner key.
#[derive(Debug)]
pub(crate) struct AclShared {
    key: MemberKey,
    snapshots: watch::Sender<RoleSnapshots>,
}

impl AclShared {
    /// Read from `record`, for a gated map with an owner key. Stored
    /// snapshots that don't read are dropped.
    pub fn of(record: &MapRecord) -> Option<Self> {
        let acl = record.acl.as_ref()?;
        let founding = MemberPublicKey::from_bytes(acl.founding_owner);
        let entries = acl.snapshots.iter().map(Vec::as_slice);
        Some(Self {
            key: MemberKey::from_bytes(acl.member_key.0),
            snapshots: watch::Sender::new(RoleSnapshots::from_entries(
                record.map_id,
                founding,
                entries,
            )),
        })
    }

    /// A new map's record part, with `key` as this member's signing key.
    pub fn record(founding_owner: MemberPublicKey, key: &MemberKey) -> AclRecord {
        AclRecord {
            founding_owner: founding_owner.to_bytes(),
            member_key: polarized_store::MemberSecret(key.to_bytes()),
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
    /// It was signed and is in force, but couldn't be saved.
    Member(MemberError),
}

impl fmt::Display for SignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoOwnerKey => f.write_str("this map has no owner, so it can't have an ACL"),
            Self::NotPermitted => f.write_str("only the map's owner or a manager can do that"),
            Self::Invalid(e) => e.fmt(f),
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
    pub fn owner_key(&self) -> Option<MemberPublicKey> {
        let acl = self.acl_shared()?;
        Some(acl.snapshots.borrow().roles().founding_owner())
    }

    /// This member's own public signing key for the map, in a gated map
    /// with an owner key.
    pub fn own_signing_key(&self) -> Option<MemberPublicKey> {
        Some(self.acl_shared()?.key.public())
    }

    /// The signed snapshots this member keeps, with the members' bindings
    /// of keys to addresses ([`RoleSnapshots::address_of`],
    /// [`RoleSnapshots::members_at`]). `None` without an owner key.
    pub fn role_snapshots(&self) -> Option<RoleSnapshots> {
        Some(self.acl_shared()?.snapshots.borrow().clone())
    }

    /// The owner, managers and ACL in force. `None` without an owner key.
    pub fn roles(&self) -> Option<MapRoles> {
        Some(self.acl_shared()?.snapshots.borrow().roles().clone())
    }

    /// Whether the map's ACL admits `character_id`: it has none, the ACL
    /// is off, or the ACL lists it (ADR 0018). A map without an owner key
    /// admits every character. The access policy is checked apart from
    /// this.
    pub fn admits(&self, character_id: u64) -> bool {
        self.acl_shared()
            .is_none_or(|acl| admits(&acl.snapshots.borrow(), character_id))
    }

    /// Changes whenever the snapshots this member keeps change. `None`
    /// without an owner key.
    pub fn roles_changed(&self) -> Option<watch::Receiver<RoleSnapshots>> {
        Some(self.acl_shared()?.snapshots.subscribe())
    }

    /// Keeps the latest valid of each snapshot in `theirs` (see
    /// [`RoleSnapshots`]). If that changes what this member keeps, it is
    /// saved in `map.json`, sent to every connected peer and reported as
    /// [`Status::RolesChanged`]. Returns whether it changed. Snapshots of
    /// another map, or a map without an owner key, change nothing.
    pub async fn insert_snapshots(&self, theirs: &RoleSnapshots) -> Result<bool, MemberError> {
        let Some(acl) = self.acl_shared() else {
            return Ok(false);
        };
        let mut changed = false;
        acl.snapshots.send_if_modified(|held| {
            changed = held.merge(theirs).unwrap_or(false);
            changed
        });
        if changed {
            self.saved_snapshots().await?;
        }
        Ok(changed)
    }

    /// Signs an ACL: whether it is on, and the characters it admits, one
    /// version above every ACL held. Only the owner or a manager can. It is
    /// kept, saved and sent to every connected peer as
    /// [`insert_snapshots`](Self::insert_snapshots) does.
    ///
    /// It doesn't check that a signer keeps a character of its own on it;
    /// that is the app's to refuse.
    pub async fn sign_acl(&self, enabled: bool, characters: Vec<u64>) -> Result<(), SignError> {
        self.sign(|roles, key| {
            let me = key.public();
            if roles.owner() != Some(me) && !roles.managers().contains(&me) {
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
    /// list held.
    pub async fn sign_managers(&self, managers: Vec<MemberPublicKey>) -> Result<(), SignError> {
        self.sign(|roles, key| {
            if roles.owner() != Some(key.public()) {
                return Err(SignError::NotPermitted);
            }
            let version = next_managers_version(roles);
            Ok(vec![Snapshot::Managers(ManagersList::sign(
                key, version, managers,
            )?)])
        })
        .await
    }

    /// Hands ownership over to `to`, which must be a current manager, as
    /// the owner: signs the next link of the ownership chain. It carries
    /// this member's own managers list, signed first from the managers in
    /// force if it has none of its own.
    pub async fn hand_over(&self, to: MemberPublicKey) -> Result<(), SignError> {
        self.sign(|roles, key| {
            let me = key.public();
            if roles.owner() != Some(me) {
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
            let version = next(roles.handovers().map(Handover::version));
            signed.push(Snapshot::Handover(Handover::sign(key, version, to, list)?));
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
    pub async fn fork_ownership(&self, to: MemberPublicKey) -> Result<(), SignError> {
        self.sign(|roles, key| {
            if roles.owner() != Some(key.public()) {
                return Err(SignError::NotPermitted);
            }
            let stranger = MemberKey::generate().public();
            let mut managers = roles.managers().to_vec();
            managers.extend([to, stranger]);
            managers.sort();
            managers.dedup();
            let list = ManagersList::sign(key, next_managers_version(roles), managers)?;
            let version = next(roles.handovers().map(Handover::version));
            Ok(vec![
                Snapshot::Managers(list.clone()),
                Snapshot::Handover(Handover::sign(key, version, to, list.clone())?),
                Snapshot::Handover(Handover::sign(key, version, stranger, list)?),
            ])
        })
        .await
    }

    /// Signs with `make`, given what is held, and keeps the result.
    async fn sign(
        &self,
        make: impl FnOnce(&MapRoles, &MemberKey) -> Result<Vec<Snapshot>, SignError>,
    ) -> Result<(), SignError> {
        let acl = self.acl_shared().ok_or(SignError::NoOwnerKey)?;
        let mut outcome = Ok(());
        acl.snapshots.send_if_modified(|held| {
            let signed = match make(held.roles(), &acl.key) {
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
        outcome?;
        self.saved_snapshots().await.map_err(SignError::Member)
    }

    /// The founding owner's key and this member's signing key, for the
    /// handshake.
    pub(crate) fn acl_identity(&self) -> Option<(MemberPublicKey, MemberKey)> {
        let acl = self.acl_shared()?;
        let owner = acl.snapshots.borrow().roles().founding_owner();
        Some((owner, acl.key.clone()))
    }

    /// Binds this member's signing key to `addr`, its own address for the
    /// map, once its service is up.
    pub(crate) async fn bind_own_addr(&self, addr: &OnionAddr) {
        let Some(acl) = self.acl_shared() else {
            return;
        };
        let binding = MemberBinding::sign(&acl.key, self.map_id(), addr.public_key());
        let changed = acl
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
    async fn saved_snapshots(&self) -> Result<(), MemberError> {
        self.report(Status::RolesChanged);
        let member = self.clone();
        self.with_files(move |files| {
            let Some(acl) = member.acl_shared() else {
                return Ok(());
            };
            let entries = acl.snapshots.borrow().to_entries();
            files
                .update_record(|r| {
                    if let Some(acl) = &mut r.acl {
                        acl.snapshots = entries;
                    }
                })
                .map_err(MemberError::Store)
        })
        .await?
    }
}
