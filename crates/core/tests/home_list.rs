//! A gated map's signed home list (ADR 0018, #465): its byte form, and the
//! homes in force that a member resolves from the lists it holds.

use polarized_core::{
    CarriedHomes, Handover, HomeList, InvalidSnapshot, ManagersList, MapId, MapRoles, Ownership,
    RoleSnapshots, SigningKey, Snapshot, SystemId,
};

const MAP: MapId = MapId([7; 16]);
const A: SystemId = SystemId(31000001);
const B: SystemId = SystemId(31000002);
const C: SystemId = SystemId(31000003);

fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes([n; 32])
}

fn homes(signer: &SigningKey, version: u64, homes: &[SystemId]) -> Snapshot {
    Snapshot::Homes(HomeList::sign(signer, version, 0, homes.to_vec()).unwrap())
}

fn list(owner: &SigningKey, version: u64, managers: &[&SigningKey]) -> ManagersList {
    let managers = managers.iter().map(|m| m.public()).collect();
    ManagersList::sign(owner, version, managers).unwrap()
}

fn managers(owner: &SigningKey, version: u64, keys: &[&SigningKey]) -> Snapshot {
    Snapshot::Managers(list(owner, version, keys))
}

fn held(founder: &SigningKey, snapshots: &[Snapshot]) -> RoleSnapshots {
    let entries: Vec<Vec<u8>> = snapshots.iter().map(Snapshot::to_bytes).collect();
    RoleSnapshots::from_entries(MAP, founder.public(), entries.iter().map(Vec::as_slice))
}

/// The homes in force, if a signed list counts.
fn in_force(held: &RoleSnapshots) -> Option<Vec<SystemId>> {
    Some(held.roles().homes()?.homes().to_vec())
}

/// Link `version`, by which `from` hands ownership to `to`, with the homes
/// carried as `from`'s app signs them, given what it holds.
fn hand_over(
    held: &RoleSnapshots,
    from: &SigningKey,
    to: &SigningKey,
    version: u64,
    carried: &[SystemId],
) -> [Snapshot; 2] {
    let managers = list(from, version, &[to]);
    let link = Handover::sign(from, version, to.public(), managers, None).unwrap();
    let homes = held
        .roles()
        .sign_carried_homes(from, &link, carried.to_vec())
        .unwrap();
    [Snapshot::Handover(link), Snapshot::CarriedHomes(homes)]
}

#[test]
fn a_home_list_is_laid_out_in_a_fixed_order_and_keeps_the_homes_order() {
    let owner = key(1);
    let list = HomeList::sign(&owner, 0x0102, 3, vec![C, A]).unwrap();
    assert_eq!(list.signer(), owner.public());
    assert_eq!(list.version(), 0x0102);
    assert_eq!(list.homes(), [C, A]);
    let bytes = list.to_bytes();
    assert_eq!(bytes[..32], owner.public().to_bytes());
    assert_eq!(
        bytes[32..bytes.len() - 64],
        [
            0, 0, 0, 0, 0, 0, 1, 2, // version
            3, // handovers seen
            2, // count
            0x01, 0xd9, 0x05, 0xc3, // the homes, in their order
            0x01, 0xd9, 0x05, 0xc1,
        ]
    );
    assert_eq!(HomeList::from_bytes(&bytes), Ok(list));
}

#[test]
fn a_home_list_may_be_empty_and_holds_at_most_100_different_homes() {
    let sign = |homes| HomeList::sign(&key(1), 1, 0, homes);
    assert!(sign(vec![]).unwrap().homes().is_empty());
    let many = |n: u32| (0..n).map(|i| SystemId(31000001 + i)).collect::<Vec<_>>();
    assert_eq!(sign(many(100)).unwrap().homes().len(), 100);
    assert_eq!(sign(many(101)), Err(InvalidSnapshot::TooMany(101)));
    assert_eq!(sign(vec![A, B, A]), Err(InvalidSnapshot::NotCanonical));
}

#[test]
fn a_home_list_or_carried_homes_with_any_byte_changed_is_refused() {
    let owner = key(1);
    let (_, carried) = {
        let [link, carried] = hand_over(&held(&owner, &[]), &owner, &key(2), 1, &[A, B]);
        (link, carried)
    };
    for bytes in [homes(&owner, 7, &[A, B]).to_bytes(), carried.to_bytes()] {
        assert!(Snapshot::from_bytes(&bytes).is_ok());
        for at in 0..bytes.len() {
            let mut tampered = bytes.clone();
            tampered[at] ^= 1;
            assert!(Snapshot::from_bytes(&tampered).is_err(), "byte {at}");
        }
        assert!(Snapshot::from_bytes(&bytes[..bytes.len() - 1]).is_err());
        assert!(Snapshot::from_bytes(&[bytes.as_slice(), &[0]].concat()).is_err());
    }
}

#[test]
fn the_highest_version_from_the_owner_or_a_manager_is_in_force() {
    let (owner, manager) = (key(1), key(2));
    let mut all = vec![managers(&owner, 1, &[&manager]), homes(&owner, 1, &[A])];
    assert_eq!(in_force(&held(&owner, &all)), Some(vec![A]));
    all.push(homes(&manager, 2, &[A, B]));
    assert_eq!(in_force(&held(&owner, &all)), Some(vec![A, B]));
    all.push(homes(&owner, 3, &[]));
    assert_eq!(in_force(&held(&owner, &all)), Some(vec![]));
}

#[test]
fn a_list_by_a_stranger_or_a_removed_manager_never_counts_and_is_dropped() {
    let (owner, manager, stranger) = (key(1), key(2), key(9));
    let mut held = held(
        &owner,
        &[
            managers(&owner, 1, &[&manager]),
            homes(&owner, 1, &[A]),
            homes(&manager, u64::MAX, &[C]),
        ],
    );
    assert!(!held.insert(homes(&stranger, u64::MAX, &[C])));
    assert_eq!(in_force(&held), Some(vec![C]));
    held.insert(managers(&owner, 2, &[]));
    assert_eq!(in_force(&held), Some(vec![A]));
    assert_eq!(held.to_entries().len(), 2, "the void list is dropped");
}

#[test]
fn no_signed_list_counts_until_one_is_signed() {
    let (owner, stranger) = (key(1), key(9));
    let mut held = held(&owner, &[homes(&stranger, 1, &[C])]);
    assert_eq!(in_force(&held), None);
    held.insert(homes(&owner, 1, &[]));
    assert_eq!(in_force(&held), Some(vec![]));
}

#[test]
fn the_homes_a_handover_carries_stay_in_force_until_the_new_owner_signs() {
    let (founder, heir) = (key(1), key(2));
    // The heir signed an older list as a manager, which isn't one of its
    // own as the owner.
    let mut held = held(
        &founder,
        &[
            managers(&founder, 1, &[&heir]),
            homes(&heir, 1, &[C]),
            homes(&founder, 2, &[A, B]),
        ],
    );
    let [link, carried] = hand_over(&held, &founder, &heir, 1, &[A, B]);
    held.insert(link.clone());
    held.insert(carried.clone());
    assert_eq!(held.roles().owner(), Some(heir.public()));
    assert_eq!(in_force(&held), Some(vec![A, B]));
    assert!(held.roles().owes_homes(heir.public()));

    let by_heir = held.roles().sign_homes(&heir, vec![A, B, C]).unwrap();
    held.insert(Snapshot::Homes(by_heir));
    assert!(!held.roles().owes_homes(heir.public()));
    // The old owner signs more, as both kinds, at any version.
    let Snapshot::Handover(link) = link else {
        unreachable!()
    };
    let late = CarriedHomes::sign(&founder, &link, u64::MAX, 0, vec![C]).unwrap();
    assert!(!held.insert(Snapshot::CarriedHomes(late)));
    assert!(!held.insert(homes(&founder, u64::MAX, &[C])));
    assert_eq!(in_force(&held), Some(vec![A, B, C]));
}

#[test]
fn carried_homes_count_only_for_the_exact_latest_link_and_from_its_signer() {
    let (founder, heir, other) = (key(1), key(2), key(3));
    let base = held(&founder, &[homes(&founder, 1, &[A])]);
    let [link, _] = hand_over(&base, &founder, &heir, 1, &[A]);
    let Snapshot::Handover(genuine) = &link else {
        unreachable!()
    };
    // Signed by someone else, for the right link.
    let forged = CarriedHomes::sign(&other, genuine, 9, 0, vec![C]).unwrap();
    assert_eq!(
        in_force(&held(
            &founder,
            &[link.clone(), Snapshot::CarriedHomes(forged)]
        )),
        None
    );
    // By the right signer, for another link than the one that counts.
    let elsewhere = Handover::sign(
        &founder,
        1,
        heir.public(),
        list(&founder, 7, &[&heir, &other]),
        None,
    )
    .unwrap();
    let stray = CarriedHomes::sign(&founder, &elsewhere, 9, 0, vec![C]).unwrap();
    assert_eq!(
        in_force(&held(
            &founder,
            &[link.clone(), Snapshot::CarriedHomes(stray)]
        )),
        None
    );
}

#[test]
fn ownership_coming_back_to_a_key_carries_the_homes_over_its_older_lists() {
    let (a, b) = (key(1), key(2));
    let mut held = held(&a, &[homes(&a, 1, &[A])]);
    for s in hand_over(&held, &a, &b, 1, &[A]) {
        held.insert(s);
    }
    let by_b = held.roles().sign_homes(&b, vec![A, B]).unwrap();
    held.insert(managers(&b, 2, &[&a]));
    held.insert(Snapshot::Homes(by_b));
    for s in hand_over(&held, &b, &a, 2, &[A, B]) {
        held.insert(s);
    }
    // A's list from its first time as the owner isn't newer than B's.
    held.insert(homes(&a, 1, &[A]));
    assert_eq!(held.roles().owner(), Some(a.public()));
    assert_eq!(in_force(&held), Some(vec![A, B]));
    assert!(held.roles().owes_homes(a.public()));
}

#[test]
fn while_forked_the_managers_in_force_and_the_fork_point_key_sign_homes() {
    let (founder, a, b, stranger) = (key(1), key(2), key(3), key(9));
    let both = list(&founder, 1, &[&a, &b]);
    let to = |k: &SigningKey| {
        Snapshot::Handover(Handover::sign(&founder, 1, k.public(), both.clone(), None).unwrap())
    };
    let mut held = held(&founder, &[homes(&founder, 1, &[A]), to(&a), to(&b)]);
    assert_eq!(
        held.roles().ownership(),
        Ownership::Forked(founder.public())
    );
    assert_eq!(in_force(&held), Some(vec![A]));
    assert!(held.insert(homes(&a, 2, &[A, B])));
    assert_eq!(in_force(&held), Some(vec![A, B]));
    assert!(held.insert(homes(&founder, 3, &[B])));
    assert_eq!(in_force(&held), Some(vec![B]));
    assert!(!held.insert(homes(&stranger, 4, &[C])));
}

#[test]
fn a_fork_seen_one_link_at_a_time_keeps_the_homes_in_force() {
    let (founder, a, b) = (key(1), key(2), key(3));
    let mut held = held(&founder, &[homes(&founder, 1, &[A])]);
    for s in hand_over(&held, &founder, &a, 1, &[A]) {
        held.insert(s);
    }
    let [fork, _] = hand_over(&held, &founder, &b, 1, &[A]);
    held.insert(fork);
    assert_eq!(
        held.roles().ownership(),
        Ownership::Forked(founder.public())
    );
    assert_eq!(in_force(&held), Some(vec![A]));
}

/// Every home list of a busy map: a handover with managers coming and
/// going, a tie, a stranger's list, and the old owner's later ones.
fn busy_map() -> (SigningKey, Vec<Snapshot>) {
    let (founder, heir, manager) = (key(1), key(2), key(3));
    let mut parts = vec![
        managers(&founder, 1, &[&heir, &manager]),
        homes(&founder, 2, &[A]),
        homes(&heir, 1, &[C]),
        homes(&key(9), 99, &[C]),
        homes(&founder, 98, &[C]),
    ];
    let start = held(&founder, &parts[..3]);
    parts.extend(hand_over(&start, &founder, &heir, 1, &[A]));
    parts.push(managers(&heir, 9, &[&manager]));
    parts.push(homes(&manager, 4, &[A, B]));
    parts.push(Snapshot::Homes(
        HomeList::sign(&heir, 4, 1, vec![B, A]).unwrap(),
    ));
    (founder, parts)
}

#[test]
fn merging_in_any_order_gives_the_same_homes() {
    let (founder, parts) = busy_map();
    let roles = |parts: &mut dyn Iterator<Item = &Snapshot>| {
        let mut roles = MapRoles::new(founder.public());
        for part in parts {
            match part.clone() {
                Snapshot::Handover(s) => roles.insert_handover(s),
                Snapshot::Managers(s) => roles.insert_managers(s),
                Snapshot::Homes(s) => roles.insert_homes(s),
                Snapshot::CarriedHomes(s) => roles.insert_carried_homes(s),
                Snapshot::Acl(_) | Snapshot::Binding(_) => unreachable!(),
            };
        }
        roles
    };
    let forwards = roles(&mut parts.iter());
    let first = held(&founder, &parts);
    for turn in 0..parts.len() {
        let mut order = parts.clone();
        order.rotate_left(turn);
        for order in [order.clone(), order.into_iter().rev().collect()] {
            assert_eq!(roles(&mut order.iter()), forwards);
            assert_eq!(held(&founder, &order), first);
        }
    }
    // Two peers that each merged half, then merged each other.
    let (left, right) = parts.split_at(parts.len() / 2);
    let (mut x, mut y) = (roles(&mut left.iter()), roles(&mut right.iter()));
    x.merge(&y).unwrap();
    y.merge(&x).unwrap();
    assert_eq!((&x, &y), (&forwards, &forwards));

    // The tie at version 4 goes to one of its two signers everywhere.
    let winner = first.roles().homes().unwrap();
    assert_eq!(winner.version(), 4);
    assert_eq!(forwards.homes(), Some(winner));
}

#[test]
fn the_homes_go_out_as_entries_and_read_back_the_same() {
    let owner = key(1);
    let mut original = held(&owner, &[homes(&owner, 1, &[B, A])]);
    for s in hand_over(&original, &owner, &key(2), 1, &[B, A]) {
        original.insert(s);
    }
    let entries = original.to_entries();
    let read = RoleSnapshots::from_entries(MAP, owner.public(), entries.iter().map(Vec::as_slice));
    assert_eq!(read, original);
    assert_eq!(in_force(&read), Some(vec![B, A]));
}

#[test]
fn a_new_list_is_signed_one_version_above_every_one_held() {
    let (owner, manager) = (key(1), key(2));
    let held = held(
        &owner,
        &[
            managers(&owner, 1, &[&manager]),
            homes(&owner, 4, &[A]),
            homes(&manager, 6, &[B]),
        ],
    );
    let next = held.roles().sign_homes(&owner, vec![A, B]).unwrap();
    assert_eq!(next.version(), 7);
    let [_, Snapshot::CarriedHomes(carried)] = hand_over(&held, &owner, &manager, 1, &[B]) else {
        unreachable!()
    };
    assert_eq!(carried.list().version(), 7);
}

#[test]
fn homes_carried_at_an_inflated_version_do_not_bind_the_new_owner() {
    let (founder, heir) = (key(1), key(2));
    let managers = list(&founder, 1, &[&heir]);
    let link = Handover::sign(&founder, 1, heir.public(), managers, None).unwrap();
    let carried = CarriedHomes::sign(&founder, &link, u64::MAX, 0, vec![A]).unwrap();
    let mut held = held(
        &founder,
        &[Snapshot::Handover(link), Snapshot::CarriedHomes(carried)],
    );
    assert_eq!(in_force(&held), Some(vec![A]));
    for homes in [vec![A], vec![A, B], vec![B]] {
        let next = held.roles().sign_homes(&heir, homes.clone()).unwrap();
        assert!(next.version() < 10);
        held.insert(Snapshot::Homes(next));
        assert_eq!(in_force(&held), Some(homes));
    }
}

#[test]
fn peers_that_get_the_snapshots_one_at_a_time_agree_once_they_swap_them() {
    let (founder, parts) = busy_map();
    let all = held(&founder, &parts);
    for turn in 0..parts.len() {
        let mut order = parts.clone();
        order.rotate_left(turn);
        // What doesn't count yet is dropped at each step.
        let mut x = held(&founder, &[]);
        let mut y = held(&founder, &[]);
        for part in &order {
            x.insert(part.clone());
        }
        for part in order.iter().rev() {
            y.insert(part.clone());
        }
        let mut complete = all.clone();
        for _ in 0..2 {
            x.merge(&y).unwrap();
            y.merge(&x).unwrap();
        }
        assert_eq!(x, y);
        x.merge(&all).unwrap();
        complete.merge(&y).unwrap();
        assert_eq!(x, complete);
        assert_eq!(in_force(&x), in_force(&all));
    }
}
