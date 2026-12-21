//! How a member resolves a gated map's owner, managers and ACL from the
//! signed snapshots it holds, and merges a peer's (ADR 0018).

use polarized_core::{Acl, Handover, ManagersList, MapRoles, Ownership, SigningKey};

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

#[test]
fn a_new_map_is_owned_by_its_founder_with_no_managers_and_no_acl() {
    let owner = key(1);
    let roles = MapRoles::new(owner.public());
    assert_eq!(roles.owner(), Some(owner.public()));
    assert_eq!(roles.ownership(), Ownership::Owned(owner.public()));
    assert!(roles.managers().is_empty());
    assert_eq!(roles.acl(), None);
}

#[test]
fn the_owners_acl_is_in_force() {
    let owner = key(1);
    let mut roles = MapRoles::new(owner.public());
    let signed = acl(&owner, 1, &[100]);
    assert!(roles.insert_acl(signed.clone()));
    assert_eq!(roles.acl(), Some(&signed));
}

#[test]
fn an_acl_signed_by_a_stranger_is_not_in_force() {
    let owner = key(1);
    let mut roles = MapRoles::new(owner.public());
    roles.insert_acl(acl(&owner, 1, &[100]));
    roles.insert_acl(acl(&key(9), 50, &[666]));
    assert_eq!(roles.acl().unwrap().character_ids(), [100]);
}

#[test]
fn replaying_an_older_acl_changes_nothing() {
    let owner = key(1);
    let mut roles = MapRoles::new(owner.public());
    let old = acl(&owner, 1, &[100, 200]);
    let new = acl(&owner, 2, &[100]);
    roles.insert_acl(old.clone());
    roles.insert_acl(new.clone());
    assert!(!roles.insert_acl(old));
    assert_eq!(roles.acl(), Some(&new));
}

#[test]
fn the_highest_version_wins_whoever_of_the_owner_and_managers_signed_it() {
    let (owner, manager) = (key(1), key(2));
    let mut roles = MapRoles::new(owner.public());
    roles.insert_managers(managers(&owner, 1, &[&manager]));
    assert_eq!(roles.managers(), [manager.public()]);
    roles.insert_acl(acl(&owner, 1, &[100]));
    let by_manager = acl(&manager, 2, &[100, 200]);
    roles.insert_acl(by_manager.clone());
    assert_eq!(roles.acl(), Some(&by_manager));
}

#[test]
fn a_managers_list_signed_by_anyone_but_the_owner_is_not_in_force() {
    let (owner, manager) = (key(1), key(2));
    let mut roles = MapRoles::new(owner.public());
    roles.insert_managers(managers(&owner, 1, &[&manager]));
    roles.insert_managers(managers(&manager, 9, &[&manager, &key(3)]));
    assert_eq!(roles.managers(), [manager.public()]);
}

#[test]
fn removing_a_manager_voids_every_acl_they_signed_even_an_inflated_one() {
    let (owner, honest, rogue) = (key(1), key(2), key(3));
    let mut roles = MapRoles::new(owner.public());
    roles.insert_managers(managers(&owner, 1, &[&honest, &rogue]));
    let fair = acl(&honest, 3, &[100, 200]);
    roles.insert_acl(fair.clone());
    // The rogue signs far ahead, so its ACL would beat any honest edit.
    let inflated = acl(&rogue, 1_000_000, &[300]);
    roles.insert_acl(inflated.clone());
    assert_eq!(roles.acl(), Some(&inflated));

    roles.insert_managers(managers(&owner, 2, &[&honest]));
    assert_eq!(roles.managers(), [honest.public()]);
    assert_eq!(roles.acl(), Some(&fair));
}

#[test]
fn two_managers_editing_at_the_same_version_resolve_the_same_way_in_any_order() {
    let (owner, a, b) = (key(1), key(2), key(3));
    let list = managers(&owner, 1, &[&a, &b]);
    let (by_a, by_b) = (acl(&a, 5, &[100]), acl(&b, 5, &[200]));

    let mut first = MapRoles::new(owner.public());
    first.insert_managers(list.clone());
    first.insert_acl(by_a.clone());
    first.insert_acl(by_b.clone());

    let mut second = MapRoles::new(owner.public());
    second.insert_acl(by_b.clone());
    second.insert_managers(list);
    second.insert_acl(by_a.clone());

    let winner = first.acl().unwrap();
    assert!(winner == &by_a || winner == &by_b);
    assert_eq!(second.acl(), Some(winner));
}

#[test]
fn a_valid_handover_makes_the_manager_owner() {
    let (founder, heir, other) = (key(1), key(2), key(3));
    let mut roles = MapRoles::new(founder.public());
    let list = managers(&founder, 1, &[&heir, &other]);
    roles.insert_managers(list.clone());
    roles.insert_acl(acl(&other, 1, &[100]));
    roles.insert_handover(Handover::sign(&founder, 1, heir.public(), list, None).unwrap());

    assert_eq!(roles.owner(), Some(heir.public()));
    // The list handed over stays in force until the new owner signs one.
    assert_eq!(roles.managers().len(), 2);

    // The previous owner's signatures stop counting.
    roles.insert_managers(managers(&founder, 2, &[&founder]));
    roles.insert_acl(acl(&founder, 2, &[666]));
    assert_eq!(roles.managers().len(), 2);
    assert_eq!(roles.acl().unwrap().character_ids(), [100]);

    roles.insert_managers(managers(&heir, 1, &[&other]));
    assert_eq!(roles.managers(), [other.public()]);
    let by_heir = acl(&heir, 3, &[100, 200]);
    roles.insert_acl(by_heir.clone());
    assert_eq!(roles.acl(), Some(&by_heir));
}

#[test]
fn a_chain_follows_each_link_to_its_latest() {
    let (a, b, c) = (key(1), key(2), key(3));
    let mut roles = MapRoles::new(a.public());
    let by_b = managers(&b, 1, &[&a, &c]);
    roles.insert_handover(Handover::sign(&b, 2, c.public(), by_b, None).unwrap());
    // Link 2 counts only once link 1 hands ownership to its signer.
    assert_eq!(roles.owner(), Some(a.public()));
    let by_a = managers(&a, 1, &[&b]);
    roles.insert_handover(Handover::sign(&a, 1, b.public(), by_a, None).unwrap());
    assert_eq!(roles.owner(), Some(c.public()));
}

#[test]
fn a_handover_signed_by_anyone_but_the_owner_before_it_is_ignored() {
    let (owner, manager) = (key(1), key(2));
    let mut roles = MapRoles::new(owner.public());
    let own_list = managers(&manager, 1, &[&manager]);
    roles.insert_handover(Handover::sign(&manager, 1, manager.public(), own_list, None).unwrap());
    assert_eq!(roles.owner(), Some(owner.public()));
}

#[test]
fn a_forked_handover_freezes_owner_actions() {
    let (founder, a, b, c) = (key(1), key(2), key(3), key(4));
    let mut roles = MapRoles::new(founder.public());
    let before = managers(&founder, 1, &[&a, &b, &c]);
    roles.insert_managers(before.clone());
    roles.insert_handover(Handover::sign(&founder, 1, a.public(), before.clone(), None).unwrap());
    let later = managers(&founder, 2, &[&b]);
    roles.insert_handover(Handover::sign(&founder, 1, b.public(), later.clone(), None).unwrap());

    assert_eq!(roles.ownership(), Ownership::Forked(founder.public()));
    assert_eq!(roles.owner(), None);
    // The latest list from before the fork stays in force, and no list
    // signed since counts.
    roles.insert_managers(later);
    roles.insert_managers(managers(&founder, 3, &[]));
    roles.insert_managers(managers(&a, 1, &[]));
    assert_eq!(roles.managers(), before.managers());

    // Managers and the key the chain forked at can still edit the ACL;
    // nobody else can.
    let by_c = acl(&c, 2, &[100]);
    roles.insert_acl(by_c.clone());
    roles.insert_acl(acl(&key(9), 9, &[666]));
    assert_eq!(roles.acl(), Some(&by_c));
    let by_founder = acl(&founder, 3, &[100, 200]);
    roles.insert_acl(by_founder.clone());
    assert_eq!(roles.acl(), Some(&by_founder));

    // The chain doesn't go on past the fork.
    let by_a = managers(&a, 1, &[&c]);
    roles.insert_handover(Handover::sign(&a, 2, c.public(), by_a, None).unwrap());
    assert_eq!(roles.ownership(), Ownership::Forked(founder.public()));
}

/// Every snapshot of a busy map: a handover, managers coming and going, and
/// ACLs from the owners and managers and a stranger.
fn snapshots() -> (SigningKey, Vec<MapRoles>) {
    let (founder, a, b, c) = (key(1), key(2), key(3), key(4));
    let first = managers(&founder, 1, &[&a, &b]);
    let mut each = Vec::new();
    let mut one = |f: &dyn Fn(&mut MapRoles)| {
        let mut roles = MapRoles::new(founder.public());
        f(&mut roles);
        each.push(roles);
    };
    one(&|r| {
        r.insert_managers(first.clone());
    });
    one(&|r| {
        r.insert_managers(managers(&founder, 2, &[&a, &b, &c]));
    });
    one(&|r| {
        r.insert_handover(Handover::sign(&founder, 1, a.public(), first.clone(), None).unwrap());
    });
    one(&|r| {
        r.insert_managers(managers(&a, 1, &[&c]));
    });
    one(&|r| {
        r.insert_acl(acl(&founder, 1, &[100]));
    });
    one(&|r| {
        r.insert_acl(acl(&b, 7, &[100, 200]));
    });
    one(&|r| {
        r.insert_acl(acl(&c, 4, &[100, 300]));
    });
    one(&|r| {
        r.insert_acl(acl(&c, 3, &[100]));
    });
    one(&|r| {
        r.insert_acl(acl(&key(9), 99, &[666]));
    });
    (founder, each)
}

#[test]
fn merging_gives_the_same_result_whatever_the_order() {
    let (founder, parts) = snapshots();
    let mut forwards = MapRoles::new(founder.public());
    for part in &parts {
        forwards.merge(part).unwrap();
    }
    let mut backwards = MapRoles::new(founder.public());
    for part in parts.iter().rev() {
        backwards.merge(part).unwrap();
    }
    // Two peers that each merged half, then merged each other.
    let (left, right) = parts.split_at(parts.len() / 2);
    let mut x = MapRoles::new(founder.public());
    left.iter().for_each(|p| assert!(x.merge(p).unwrap()));
    let mut y = MapRoles::new(founder.public());
    right
        .iter()
        .rev()
        .for_each(|p| assert!(y.merge(p).unwrap()));
    x.merge(&y).unwrap();
    y.merge(&x).unwrap();

    for roles in [&backwards, &x, &y] {
        assert_eq!(roles, &forwards);
    }
    assert_eq!(forwards.owner(), Some(key(2).public()));
    assert_eq!(forwards.managers(), [key(4).public()]);
    assert_eq!(forwards.acl().unwrap().character_ids(), [100, 300]);
}

#[test]
fn merging_never_goes_backwards() {
    let (founder, parts) = snapshots();
    let mut all = MapRoles::new(founder.public());
    parts.iter().for_each(|p| {
        all.merge(p).unwrap();
    });
    let before = all.clone();
    for part in &parts {
        assert!(!all.merge(part).unwrap(), "nothing new to merge");
    }
    assert_eq!(all, before);
}

#[test]
fn merging_a_different_maps_roles_is_refused() {
    let mut roles = MapRoles::new(key(1).public());
    assert!(roles.merge(&MapRoles::new(key(2).public())).is_err());
}

#[test]
fn the_acl_in_force_survives_the_owner_handing_ownership_over() {
    let (founder, heir) = (key(1), key(2));
    let mut roles = MapRoles::new(founder.public());
    let list = managers(&founder, 1, &[&heir]);
    roles.insert_managers(list.clone());
    let by_founder = acl(&founder, 1, &[100]);
    roles.insert_acl(by_founder.clone());
    let link = Handover::sign(&founder, 1, heir.public(), list, roles.acl().cloned()).unwrap();
    roles.insert_handover(link);

    // The founder is no longer owner or manager, but the ACL it had in
    // force when it handed over stays in force.
    assert_eq!(roles.owner(), Some(heir.public()));
    assert_eq!(roles.acl(), Some(&by_founder));

    // A peer that gets the snapshots in any order resolves the same.
    let mut other = MapRoles::new(founder.public());
    other.insert_handover(roles.handovers().next().unwrap().clone());
    assert_eq!(other.acl(), Some(&by_founder));

    // Until a newer ACL from the new owner supersedes it.
    let by_heir = acl(&heir, 2, &[100, 200]);
    roles.insert_acl(by_heir.clone());
    assert_eq!(roles.acl(), Some(&by_heir));
}

#[test]
fn a_managers_acl_a_link_carried_is_void_once_the_new_owner_removes_them() {
    let (a, b, c, removed) = (key(1), key(2), key(3), key(4));
    let mut roles = MapRoles::new(a.public());
    let first = managers(&a, 1, &[&b, &removed]);
    let by_removed = acl(&removed, 5, &[666]);
    let link = Handover::sign(&a, 1, b.public(), first, Some(by_removed)).unwrap();
    roles.insert_handover(link);
    // B removes the manager, signs its own ACL, then hands over to C.
    let by_b = acl(&b, 2, &[100]);
    roles.insert_acl(by_b.clone());
    let second = managers(&b, 1, &[&c]);
    roles.insert_managers(second.clone());
    assert_eq!(roles.acl(), Some(&by_b));
    let link = Handover::sign(&b, 2, c.public(), second, Some(by_b.clone())).unwrap();
    roles.insert_handover(link);
    assert_eq!(
        roles.acl(),
        Some(&by_b),
        "the removed manager's ACL stays void"
    );
}

#[test]
fn the_acl_in_force_survives_a_fork_and_the_fork_point_key_can_still_edit_it() {
    let (founder, a, b) = (key(1), key(2), key(3));
    let mut roles = MapRoles::new(founder.public());
    let list = managers(&founder, 1, &[&a, &b]);
    roles.insert_managers(list.clone());
    let by_founder = acl(&founder, 1, &[100]);
    roles.insert_acl(by_founder.clone());
    let carried = roles.acl().cloned();
    roles.insert_handover(
        Handover::sign(&founder, 1, a.public(), list.clone(), carried.clone()).unwrap(),
    );
    roles.insert_handover(Handover::sign(&founder, 1, b.public(), list, carried).unwrap());

    assert_eq!(roles.ownership(), Ownership::Forked(founder.public()));
    assert_eq!(roles.acl(), Some(&by_founder));
    assert!(roles.may_sign_acl(founder.public()));
    assert!(!roles.is_owner(founder.public()));
    let again = acl(&founder, 2, &[100, 200]);
    roles.insert_acl(again.clone());
    assert_eq!(roles.acl(), Some(&again));
}
