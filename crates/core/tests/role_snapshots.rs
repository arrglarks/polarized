//! What a member of a gated map keeps and passes on of the signed snapshots
//! (ADR 0018): only those that count or could count, with each member's
//! binding of its signing key to its onion address.

use polarized_core::{
    Acl, Handover, HomeList, InvalidSnapshot, ManagersList, MapId, MemberBinding, RoleSnapshots,
    SigningKey, Snapshot, SystemId,
};

const MAP: MapId = MapId([7; 16]);

fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes([n; 32])
}

fn acl(signer: &SigningKey, version: u64, characters: &[u64]) -> Acl {
    Acl::sign(signer, version, true, characters.to_vec()).unwrap()
}

fn managers(owner: &SigningKey, version: u64, managers: &[&SigningKey]) -> ManagersList {
    ManagersList::sign(
        owner,
        version,
        managers.iter().map(|m| m.public()).collect(),
    )
    .unwrap()
}

fn snapshots(owner: &SigningKey) -> RoleSnapshots {
    RoleSnapshots::new(MAP, owner.public())
}

#[test]
fn a_binding_reads_back_and_a_tampered_one_is_refused() {
    let binding = MemberBinding::sign(&key(1), MAP, [9; 32]);
    assert_eq!(binding.signer(), key(1).public());
    assert_eq!(binding.map_id(), MAP);
    assert_eq!(binding.onion_key(), [9; 32]);
    let bytes = binding.to_bytes();
    assert_eq!(bytes.len(), MemberBinding::BYTES);
    assert_eq!(MemberBinding::from_bytes(&bytes), Ok(binding));

    let mut tampered = bytes.clone();
    tampered[40] ^= 1;
    assert_eq!(
        MemberBinding::from_bytes(&tampered),
        Err(InvalidSnapshot::BadSignature)
    );
    assert_eq!(
        MemberBinding::from_bytes(&bytes[..100]),
        Err(InvalidSnapshot::Truncated)
    );
}

#[test]
fn bindings_name_a_members_address_and_the_members_at_an_address() {
    let owner = key(1);
    let mut held = snapshots(&owner);
    assert!(held.insert(Snapshot::Binding(MemberBinding::sign(&owner, MAP, [9; 32]))));
    assert!(held.insert(Snapshot::Binding(MemberBinding::sign(
        &key(2),
        MAP,
        [8; 32]
    ))));
    assert_eq!(held.address_of(owner.public()), Some([9; 32]));
    assert_eq!(held.address_of(key(3).public()), None);
    assert_eq!(held.members_at([8; 32]), [key(2).public()]);
    assert!(held.members_at([5; 32]).is_empty());
}

#[test]
fn a_binding_for_another_map_is_not_kept() {
    let mut held = snapshots(&key(1));
    let elsewhere = MemberBinding::sign(&key(2), MapId([6; 16]), [8; 32]);
    assert!(!held.insert(Snapshot::Binding(elsewhere)));
    assert_eq!(held.address_of(key(2).public()), None);
}

#[test]
fn the_snapshots_held_go_out_as_entries_and_read_back_the_same() {
    let (owner, manager) = (key(1), key(2));
    let mut held = snapshots(&owner);
    held.insert(Snapshot::Managers(managers(&owner, 1, &[&manager])));
    held.insert(Snapshot::Acl(acl(&owner, 1, &[100])));
    held.insert(Snapshot::Acl(acl(&manager, 2, &[100, 200])));
    held.insert(Snapshot::Binding(MemberBinding::sign(
        &manager, MAP, [8; 32],
    )));
    let entries = held.to_entries();
    assert_eq!(entries.len(), 4);
    let read = RoleSnapshots::from_entries(MAP, owner.public(), entries.iter().map(Vec::as_slice));
    assert_eq!(read, held);
    assert_eq!(read.roles().acl().unwrap().character_ids(), [100, 200]);
}

#[test]
fn entries_that_do_not_read_are_skipped() {
    let owner = key(1);
    let good = Snapshot::Acl(acl(&owner, 1, &[100])).to_bytes();
    let mut forged = good.clone();
    *forged.last_mut().unwrap() ^= 1;
    let entries: [&[u8]; 4] = [&[], &[99, 1, 2], &forged, &good];
    let read = RoleSnapshots::from_entries(MAP, owner.public(), entries);
    assert_eq!(read.roles().acl().unwrap().version(), 1);
    assert_eq!(read.to_entries(), [good]);
}

#[test]
fn a_strangers_acl_and_managers_list_are_neither_kept_nor_passed_on() {
    let (owner, stranger) = (key(1), key(9));
    let mut held = snapshots(&owner);
    assert!(!held.insert(Snapshot::Acl(acl(&stranger, 50, &[666]))));
    assert!(!held.insert(Snapshot::Managers(managers(&stranger, 5, &[&stranger]))));
    assert!(held.to_entries().is_empty());
}

#[test]
fn a_removed_managers_acl_is_dropped_and_the_owners_is_in_force_again() {
    let (owner, manager) = (key(1), key(2));
    let mut held = snapshots(&owner);
    held.insert(Snapshot::Managers(managers(&owner, 1, &[&manager])));
    held.insert(Snapshot::Acl(acl(&owner, 1, &[100])));
    held.insert(Snapshot::Acl(acl(&manager, 2, &[200])));
    assert_eq!(held.roles().acl().unwrap().character_ids(), [200]);

    assert!(held.insert(Snapshot::Managers(managers(&owner, 2, &[]))));
    assert_eq!(held.roles().acl().unwrap().character_ids(), [100]);
    assert_eq!(
        held.roles().acls().count(),
        1,
        "the manager's ACL is dropped"
    );
}

#[test]
fn an_older_snapshot_never_replaces_a_newer_one_in_a_merge() {
    let owner = key(1);
    let mut old = snapshots(&owner);
    old.insert(Snapshot::Acl(acl(&owner, 1, &[100, 200])));
    let mut new = snapshots(&owner);
    new.insert(Snapshot::Acl(acl(&owner, 2, &[100])));

    let before = new.clone();
    assert_eq!(new.merge(&old), Ok(false));
    assert_eq!(new, before);
    assert_eq!(old.merge(&new), Ok(true));
    assert_eq!(old, before);
}

#[test]
fn a_merge_keeps_an_acl_whose_signer_the_same_merge_makes_a_manager() {
    let (owner, manager) = (key(1), key(2));
    let mut theirs = snapshots(&owner);
    theirs.insert(Snapshot::Managers(managers(&owner, 1, &[&manager])));
    theirs.insert(Snapshot::Acl(acl(&manager, 1, &[100])));
    let mut ours = snapshots(&owner);
    assert_eq!(ours.merge(&theirs), Ok(true));
    assert_eq!(ours.roles().acl().unwrap().signer(), manager.public());
}

#[test]
fn merging_another_maps_snapshots_fails() {
    let mut ours = snapshots(&key(1));
    assert!(ours.merge(&snapshots(&key(2))).is_err());
    assert!(
        ours.merge(&RoleSnapshots::new(MapId([6; 16]), key(1).public()))
            .is_err()
    );
}

#[test]
fn the_chain_is_kept_up_to_its_cap_and_no_further() {
    // Ownership passes back and forth between two keys.
    let (a, b) = (key(1), key(2));
    let mut held = snapshots(&a);
    let cap = RoleSnapshots::MAX_HANDOVERS as u64;
    for version in 1..=cap + 1 {
        let (from, to) = if version % 2 == 1 { (&a, &b) } else { (&b, &a) };
        let list = managers(from, version, &[to]);
        let link = Handover::sign(from, version, to.public(), list, None).unwrap();
        assert_eq!(held.insert(Snapshot::Handover(link)), version <= cap);
    }
    assert_eq!(
        held.roles().handovers().count(),
        RoleSnapshots::MAX_HANDOVERS
    );
    // After an even number of links, `a` owns it again.
    assert_eq!(held.roles().owner(), Some(a.public()));
}

#[test]
fn bindings_are_capped_keeping_the_role_holders() {
    let (owner, manager) = (key(1), key(2));
    let mut held = snapshots(&owner);
    held.insert(Snapshot::Managers(managers(&owner, 1, &[&manager])));
    for n in 0..RoleSnapshots::MAX_BINDINGS as u32 {
        let mut secret = [0xee; 32];
        secret[..4].copy_from_slice(&n.to_be_bytes());
        let member = SigningKey::from_bytes(secret);
        held.insert(Snapshot::Binding(MemberBinding::sign(
            &member, MAP, [3; 32],
        )));
    }
    assert!(held.insert(Snapshot::Binding(MemberBinding::sign(&owner, MAP, [1; 32]))));
    assert!(held.insert(Snapshot::Binding(MemberBinding::sign(
        &manager, MAP, [2; 32]
    ))));
    assert_eq!(held.bindings().count(), RoleSnapshots::MAX_BINDINGS);
    assert_eq!(held.address_of(owner.public()), Some([1; 32]));
    assert_eq!(held.address_of(manager.public()), Some([2; 32]));
}

#[test]
fn a_full_set_fits_the_documented_size() {
    // Every manager and the owner with a full ACL, and every binding.
    let owner = key(1);
    let all: Vec<SigningKey> = (0..ManagersList::MAX_MANAGERS as u32)
        .map(|n| {
            let mut secret = [0xaa; 32];
            secret[..4].copy_from_slice(&n.to_be_bytes());
            SigningKey::from_bytes(secret)
        })
        .collect();
    let mut held = snapshots(&owner);
    held.insert(Snapshot::Managers(managers(
        &owner,
        1,
        &all.iter().collect::<Vec<_>>(),
    )));
    let full: Vec<u64> = (0..Acl::MAX_CHARACTERS as u64)
        .map(|c| u64::MAX - c)
        .collect();
    for signer in all.iter().chain([&owner]) {
        held.insert(Snapshot::Acl(
            Acl::sign(signer, u64::MAX, true, full.clone()).unwrap(),
        ));
    }
    let homes: Vec<SystemId> = (0..HomeList::MAX_HOMES as u32).map(SystemId).collect();
    for signer in all.iter().chain([&owner]) {
        held.insert(Snapshot::Homes(
            HomeList::sign(signer, u64::MAX, 0, homes.clone()).unwrap(),
        ));
    }
    let entries = held.to_entries();
    assert!(entries.len() <= RoleSnapshots::MAX_ENTRIES);
    let total: usize = entries.iter().map(Vec::len).sum();
    assert!(total <= RoleSnapshots::MAX_ENTRIES_BYTES, "{total}");
    assert!(
        entries
            .iter()
            .all(|e| e.len() <= RoleSnapshots::MAX_ENTRY_BYTES)
    );
}

#[test]
fn the_acl_in_force_survives_a_handover_on_every_peer_that_gets_it() {
    let (founder, heir) = (key(1), key(2));
    let mut old_owner = snapshots(&founder);
    let list = managers(&founder, 1, &[&heir]);
    let by_founder = acl(&founder, 1, &[100]);
    old_owner.insert(Snapshot::Managers(list.clone()));
    old_owner.insert(Snapshot::Acl(by_founder.clone()));
    let carried = old_owner.roles().acl().cloned();
    let link = Handover::sign(&founder, 1, heir.public(), list, carried).unwrap();
    assert!(old_owner.insert(Snapshot::Handover(link)));
    assert_eq!(old_owner.roles().acl(), Some(&by_founder));

    // A peer that held the old ACL, and one that held nothing.
    let mut held = snapshots(&founder);
    held.insert(Snapshot::Acl(by_founder.clone()));
    let entries = old_owner.to_entries();
    let sent =
        RoleSnapshots::from_entries(MAP, founder.public(), entries.iter().map(Vec::as_slice));
    held.merge(&sent).unwrap();
    let fresh =
        RoleSnapshots::from_entries(MAP, founder.public(), entries.iter().map(Vec::as_slice));
    for peer in [&old_owner, &held, &fresh] {
        assert_eq!(peer.roles().owner(), Some(heir.public()));
        assert_eq!(peer.roles().acl(), Some(&by_founder));
    }
}
