//! A map's homes as this member edits and keeps them (ADR 0018, #465).
//!
//! In a map with an owner key the homes are a signed list, which only the
//! owner and the managers can change; peers ignore any other. In a map
//! without one they are in the shared document, and any member edits them.
//!
//! Signing runs on the member's actor, so that it sees the document as it
//! is: until a signed list counts, the homes in force are the document's.
//! The same edit copies what was signed into the document, for clients from
//! before signed homes. Nothing else writes them there.
//!
//! An edit that adds or removes a home also deletes that system's map-wide
//! entry, signed homes or not (spec #614, D6). Signing the same homes again
//! deletes none.
//!
//! Besides the edits a member asks for, a list is signed:
//!
//! - by a member that [owes](polarized_core::MapRoles::owes_homes) one, as
//!   soon as it does ([`keep_homes_signed`]): no signed list counts yet, or
//!   it has just been handed the map (at once, if the homes the handover
//!   carried didn't come with it: [`Member::insert_snapshots`]);
//! - with a handover, to carry the homes to the new owner
//!   ([`Member::hand_over`]);
//! - with a managers list that removes the manager who signed the homes in
//!   force ([`Member::sign_managers`]);
//! - when this member's edit loses the tie-break against another signer's at
//!   the same version, to make it again on top of the winner.

use std::fmt;

use polarized_core::{
    EditError, Epoch, HomeList, Homes, InvalidSnapshot, LastHome, MapDocument, MapRoles,
    SigningKey, Snapshot, SystemId, Timestamp,
};
use tokio::sync::{broadcast, watch};

use crate::MemberError;
use crate::member::Member;
use crate::roles::{PendingEdits, RolesShared, SignError};

/// Why a member can't change the homes of a map with an owner key. Nothing
/// was written or sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomesRefused {
    /// It is neither the owner nor a manager.
    NotPermitted,
    /// There would be more than [`HomeList::MAX_HOMES`].
    TooMany,
    /// The manager who signed the homes in force inflated the list's
    /// version, so that no later one can follow it.
    NoLaterVersion,
}

impl fmt::Display for HomesRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPermitted => {
                f.write_str("only the map's owner or a manager can change its homes")
            }
            Self::TooMany => write!(
                f,
                "a map can have at most {} homes; remove one first",
                HomeList::MAX_HOMES
            ),
            Self::NoLaterVersion => f.write_str(
                "the homes were signed with a version number that leaves no room for changes; \
                 the map's owner has to remove the manager who signed them",
            ),
        }
    }
}

impl std::error::Error for HomesRefused {}

/// [`Member::sign_with_homes`] and the edits here only fail to sign in
/// these ways.
fn refused(e: SignError) -> MemberError {
    match e {
        SignError::Member(e) => e,
        SignError::Invalid(InvalidSnapshot::NoLaterVersion) => {
            MemberError::Homes(HomesRefused::NoLaterVersion)
        }
        SignError::Invalid(_) => MemberError::Homes(HomesRefused::TooMany),
        SignError::NotPermitted | SignError::NoOwnerKey | SignError::LocksYouOut => {
            MemberError::Homes(HomesRefused::NotPermitted)
        }
    }
}

/// A home that was taken off the list, for its undo (ADR 0016 rule 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovedHome {
    /// The epoch it was removed in; undo is refused in another.
    epoch: Epoch,
    system: SystemId,
}

/// One change to a map's homes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HomeEdit {
    Add(SystemId),
    Remove(SystemId),
    Replace(Homes),
}

impl HomeEdit {
    /// `homes` with this edit made. Refuses to remove the only home.
    fn on(&self, homes: &[SystemId]) -> Result<Vec<SystemId>, LastHome> {
        let mut homes = homes.to_vec();
        match self {
            Self::Add(system) => {
                if !homes.contains(system) {
                    homes.push(*system);
                }
            }
            Self::Remove(system) => {
                if homes == [*system] {
                    return Err(LastHome(*system));
                }
                homes.retain(|h| h != system);
            }
            Self::Replace(with) => homes = with.as_slice().to_vec(),
        }
        Ok(homes)
    }
}

/// Signs with `make`, given what is held and the homes in force (`None` if
/// they are in a document that hasn't arrived). If that signed any homes,
/// copies the ones then in force into `doc`, and deletes the map-wide
/// entries of those that the new list adds or removes. Returns whether what
/// is held changed.
fn sign_on(
    doc: &mut MapDocument,
    shared: &RolesShared,
    make: impl FnOnce(&MapRoles, &SigningKey, Option<Vec<SystemId>>) -> Result<Vec<Snapshot>, SignError>,
) -> Result<bool, SignError> {
    let document = doc.document_homes();
    let mut signed_homes = false;
    let mut edited = None;
    let changed = shared.sign(|roles, key| {
        let homes = match roles.homes() {
            Some(list) => Some(list.homes().to_vec()),
            // More homes than a list holds are cut to its first ones.
            None => document.map(|mut homes| {
                homes.truncate(HomeList::MAX_HOMES);
                homes
            }),
        };
        let before = homes.clone();
        let signed = make(roles, key, homes)?;
        signed_homes = signed
            .iter()
            .any(|s| matches!(s, Snapshot::Homes(_) | Snapshot::CarriedHomes(_)));
        // What a handover carries are the homes in force.
        let list = signed.iter().find_map(|s| match s {
            Snapshot::Homes(list) => Some(list.homes().to_vec()),
            _ => None,
        });
        edited = before.zip(list);
        Ok(signed)
    })?;
    // Both fail only if the map hasn't arrived: there is nothing to copy to,
    // and no entry.
    if signed_homes && let Some(homes) = shared.signed_homes() {
        let _ = doc.write_homes(&homes);
    }
    if let Some((before, after)) = edited {
        let _ = doc.clear_changed_homes(&before, &after);
    }
    Ok(changed)
}

impl Member {
    /// Whether this member can change the map's homes: anyone can in a map
    /// without an owner key; in one with it, the owner and the managers, as
    /// for the ACL (ADR 0018). Changes come with a
    /// [`Status::RolesChanged`](crate::Status::RolesChanged) event.
    pub fn may_edit_homes(&self) -> bool {
        self.roles_shared().is_none_or(RolesShared::may_sign)
    }

    /// Replaces the map's homes. In a map with an owner key this signs a new
    /// list, as [`add_home`](Self::add_home) does.
    pub async fn set_homes(&self, homes: Homes) -> Result<(), MemberError> {
        if self.roles_shared().is_some() {
            // Only removing a home can leave none.
            let _ = self
                .sign_home_edit(HomeEdit::Replace(homes), |_| Ok(true), None)
                .await?;
            return Ok(());
        }
        self.edit(move |doc| doc.set_homes(&homes)).await
    }

    /// Adds `system` to the end of the home list, first adding it to the map
    /// if it isn't there (or restoring it if removed). Does nothing if it
    /// is already a home.
    ///
    /// In a map with an owner key, this signs a new home list, which is
    /// saved and sent to every connected peer. Refused with
    /// [`MemberError::Homes`] unless this member
    /// [may edit homes](Self::may_edit_homes), or if the list is full.
    pub async fn add_home(&self, system: SystemId, at: Timestamp) -> Result<(), MemberError> {
        if self.roles_shared().is_some() {
            // Only removing a home can leave none.
            let _ = self
                .sign_home_edit(HomeEdit::Add(system), |_| Ok(true), Some(at))
                .await?;
            return Ok(());
        }
        self.edit(move |doc| {
            doc.add_system(system, at)?;
            let homes = HomeEdit::Add(system).on(&document_homes(doc)?);
            doc.edit_homes(&homes.expect("only removing a home can leave none"))
        })
        .await
    }

    /// Takes `system` off the home list. The system stays on the map. Does
    /// nothing if it isn't a home, and refuses to remove the only home.
    /// Returns what [`undo_remove_home`](Self::undo_remove_home) needs if it
    /// was one.
    ///
    /// In a map with an owner key, this signs a new home list, or is
    /// refused, as [`add_home`](Self::add_home).
    pub async fn remove_home(
        &self,
        system: SystemId,
    ) -> Result<Result<Option<RemovedHome>, LastHome>, MemberError> {
        let edit = HomeEdit::Remove(system);
        let edited = if self.roles_shared().is_some() {
            self.sign_home_edit(edit, |_| Ok(true), None).await?
        } else {
            self.edit(move |doc| {
                let before = document_homes(doc)?;
                let after = match edit.on(&before) {
                    Ok(after) => after,
                    Err(last) => return Ok(Err(last)),
                };
                doc.edit_homes(&after)?;
                Ok(Ok((after != before).then_some(doc.id().epoch)))
            })
            .await?
        };
        Ok(edited.map(|epoch| epoch.map(|epoch| RemovedHome { epoch, system })))
    }

    /// Adds the home that `removed` took off to the end of the home list as it
    /// is now (D23 of #745). Does nothing if the system is a home again, or
    /// isn't on the map any more. Refused with [`EditError::OtherEpoch`] once
    /// the map has started a new epoch.
    ///
    /// In a map with an owner key, this signs a new home list, or is
    /// refused, as [`add_home`](Self::add_home).
    pub async fn undo_remove_home(&self, removed: RemovedHome) -> Result<(), MemberError> {
        let RemovedHome { epoch, system } = removed;
        let is_due = move |doc: &mut MapDocument| {
            if doc.id().epoch != epoch {
                return Err(EditError::OtherEpoch);
            }
            let state = doc.state().map_err(|_| EditError::NotInitialised)?;
            Ok((state.systems.get(&system)).is_some_and(|s| s.removed_at.is_none()))
        };
        let edit = HomeEdit::Add(system);
        if self.roles_shared().is_some() {
            // Only removing a home can leave none.
            let _ = self.sign_home_edit(edit, is_due, None).await?;
            return Ok(());
        }
        self.edit(move |doc| {
            if !is_due(doc)? {
                return Ok(());
            }
            let homes = edit.on(&document_homes(doc)?);
            doc.edit_homes(&homes.expect("only removing a home can leave none"))
        })
        .await
    }

    /// Test fixture: writes `homes` straight into the document, as a
    /// modified client, or one from before signed homes, could. Built only
    /// with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn set_document_homes(&self, homes: Homes) -> Result<(), MemberError> {
        self.edit(move |doc| doc.write_homes(homes.as_slice()))
            .await
    }

    /// Test fixture: signs `homes` without copying them into the document, so
    /// that the snapshots are all that brings them, as when a peer's come
    /// before its document. Built only with the `fixtures` feature.
    #[cfg(feature = "fixtures")]
    pub async fn sign_homes_alone(&self, homes: Vec<SystemId>) -> Result<(), SignError> {
        self.sign(|roles, key| Ok(vec![Snapshot::Homes(roles.sign_homes(key, homes)?)]))
            .await
    }

    /// Test fixture: the homes in the document itself, as a client from
    /// before signed homes sees them. Built only with the `fixtures`
    /// feature.
    #[cfg(feature = "fixtures")]
    pub async fn document_homes(&self) -> Result<Vec<SystemId>, MemberError> {
        self.edit(|doc| document_homes(doc)).await
    }

    /// Makes `edit` to the homes in force and signs the result, in a map
    /// with an owner key. A home added is also put on the map, as at
    /// `add_at`, in the same edit of the document. An edit that changes
    /// nothing signs nothing, nor does one that by then isn't `is_due`.
    /// Returns the epoch it signed in, if it did.
    ///
    /// The edit is remembered: if another signer's list at the same version
    /// wins the tie-break, it is made again on top of the winner.
    async fn sign_home_edit(
        &self,
        edit: HomeEdit,
        is_due: impl FnOnce(&mut MapDocument) -> Result<bool, EditError> + Send + 'static,
        add_at: Option<Timestamp>,
    ) -> Result<Result<Option<Epoch>, LastHome>, MemberError> {
        let member = self.clone();
        let signed = self
            .edit(move |doc| {
                if !doc.is_initialised() {
                    return Err(EditError::NotInitialised);
                }
                if !is_due(doc)? {
                    return Ok(Ok((false, Ok(None))));
                }
                let shared = member.roles_shared().expect("checked by the caller");
                let mut only_home = None;
                let signed = sign_on(doc, shared, |roles, key, homes| {
                    if !roles.may_sign_acl(key.public()) {
                        return Err(SignError::NotPermitted);
                    }
                    let homes = homes.unwrap_or_default();
                    let after = match edit.on(&homes) {
                        Ok(after) => after,
                        Err(last) => {
                            only_home = Some(last);
                            return Ok(Vec::new());
                        }
                    };
                    if after == homes {
                        return Ok(Vec::new());
                    }
                    let list = roles.sign_homes(key, after)?;
                    let in_force = roles.homes().map(|l| (l.version(), l.signer()));
                    PendingEdits::add(
                        &mut shared.pending_homes(),
                        edit.clone(),
                        list.version(),
                        in_force,
                        key.public(),
                    );
                    Ok(vec![Snapshot::Homes(list)])
                });
                if signed.is_ok()
                    && let (HomeEdit::Add(system), Some(at)) = (&edit, add_at)
                {
                    doc.add_system(*system, at)?;
                }
                let epoch = doc.id().epoch;
                Ok(signed.map(|changed| {
                    let edited = only_home.map_or(Ok(changed.then_some(epoch)), Err);
                    (changed, edited)
                }))
            })
            .await;
        let (signed, edited) = match signed {
            Ok(Ok((changed, edited))) => (Ok(Ok(changed)), edited),
            Ok(Err(e)) => (Ok(Err(e)), Ok(None)),
            Err(e) => (Err(e), Ok(None)),
        };
        self.save_signed(signed).await.map_err(refused)?;
        Ok(edited)
    }

    /// Signs with `make`, given what is held and the homes in force, and
    /// saves and sends the result. See [`sign_on`].
    pub(crate) async fn sign_with_homes(
        &self,
        make: impl FnOnce(
            &MapRoles,
            &SigningKey,
            Option<Vec<SystemId>>,
        ) -> Result<Vec<Snapshot>, SignError>
        + Send
        + 'static,
    ) -> Result<(), SignError> {
        let member = self.clone();
        let signed = self
            .edit(move |doc| {
                Ok(match member.roles_shared() {
                    Some(shared) => sign_on(doc, shared, make),
                    None => Err(SignError::NoOwnerKey),
                })
            })
            .await;
        self.save_signed(signed).await
    }

    /// Saves and reports the snapshots, if signing on the actor changed
    /// them.
    async fn save_signed(
        &self,
        signed: Result<Result<bool, SignError>, MemberError>,
    ) -> Result<(), SignError> {
        match signed {
            Ok(Ok(false)) => Ok(()),
            Ok(Ok(true)) => self.saved_snapshots().await.map_err(SignError::Member),
            Ok(Err(e)) => Err(e),
            Err(e) => {
                // The document couldn't be saved, but what was signed is in
                // force and has been sent.
                if matches!(e, MemberError::Store(_)) {
                    let _ = self.saved_snapshots().await;
                }
                Err(SignError::Member(e))
            }
        }
    }

    /// If another signer's home list at the version of this member's latest
    /// edits won the tie-break, makes those edits again on top of it. One
    /// that would now remove the only home is left out. They are dropped if
    /// this member may no longer sign.
    pub(crate) async fn reapply_lost_home_edits(&self) -> Result<(), MemberError> {
        let Some(shared) = self.roles_shared() else {
            return Ok(());
        };
        if !shared.lost_home_edits() {
            return Ok(());
        }
        let member = self.clone();
        let signed = self
            .sign_with_homes(move |roles, key, homes| {
                let shared = member.roles_shared().expect("checked above");
                let mut pending = shared.pending_homes();
                let me = key.public();
                let in_force = roles.homes().map(|l| (l.version(), l.signer()));
                if !PendingEdits::lost(&mut pending, in_force, me) || !roles.may_sign_acl(me) {
                    return Ok(Vec::new());
                }
                let (Some(p), Some(homes)) = (pending.take(), homes) else {
                    return Ok(Vec::new());
                };
                let after = p.edits.iter().fold(homes.clone(), |homes, edit| {
                    edit.on(&homes).unwrap_or(homes)
                });
                if after == homes {
                    return Ok(Vec::new());
                }
                let list = roles.sign_homes(key, after)?;
                *pending = Some(PendingEdits {
                    version: list.version(),
                    edits: p.edits,
                });
                Ok(vec![Snapshot::Homes(list)])
            })
            .await;
        match signed {
            Err(SignError::Member(e)) => Err(e),
            // The two signers' homes don't fit in one list, or no later
            // version can follow the winner's: the winner's stay.
            Ok(()) | Err(_) => Ok(()),
        }
    }

    /// Signs the homes in force if this member owes the map a list of them.
    /// Waits for the map if they are in a document that hasn't arrived.
    async fn sign_owed_homes(&self) -> Result<(), SignError> {
        self.sign_with_homes(|roles, key, homes| match homes {
            Some(homes) if roles.owes_homes(key.public()) => {
                Ok(vec![Snapshot::Homes(roles.sign_homes(key, homes)?)])
            }
            _ => Ok(Vec::new()),
        })
        .await
    }
}

/// The document's own homes, in an edit of a map without an owner key.
fn document_homes(doc: &MapDocument) -> Result<Vec<SystemId>, EditError> {
    doc.document_homes().ok_or(EditError::NotInitialised)
}

/// Signs the homes in force whenever `member` owes the map a list of them:
/// a map from before signed homes gets its first list, and a new owner takes
/// over the one the handover carried. Runs until `closing`, or until the
/// member's actor stops.
pub(crate) async fn keep_homes_signed(member: Member, mut closing: watch::Receiver<bool>) {
    let Some(mut roles) = member.roles_changed() else {
        return;
    };
    let mut status = member.own_status();
    let owes = |member: &Member| member.roles_shared().is_some_and(RolesShared::owes_homes);
    loop {
        roles.mark_unchanged();
        if owes(&member)
            && let Err(SignError::Member(MemberError::Stopped)) = member.sign_owed_homes().await
        {
            return;
        }
        tokio::select! {
            Ok(()) = roles.changed() => {}
            // The map hasn't arrived: tried again when it next changes.
            received = status.recv(), if owes(&member) => {
                if let Err(broadcast::error::RecvError::Closed) = received {
                    return;
                }
            }
            _ = closing.wait_for(|c| *c) => return,
        }
    }
}
