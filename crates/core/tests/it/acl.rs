//! A gated map's ACL, owner and managers (ADR 0018): signed snapshots and
//! how a member resolves them.

use polarized_core::{Acl, Handover, InvalidSnapshot, ManagersList, SigningKey};

fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes([n; 32])
}

#[test]
fn an_acl_reads_back_from_its_canonical_bytes() {
    let manager = key(1);
    let acl = Acl::sign(&manager, 7, true, vec![2_112_000_002, 2_112_000_001]).unwrap();
    assert_eq!(acl.version(), 7);
    assert!(acl.enabled());
    assert_eq!(acl.character_ids(), [2_112_000_001, 2_112_000_002]);
    assert_eq!(acl.signer(), manager.public());
    assert_eq!(Acl::from_bytes(&acl.to_bytes()), Ok(acl));
}

#[test]
fn an_acls_body_is_laid_out_in_a_fixed_order() {
    let manager = key(1);
    let acl = Acl::sign(&manager, 0x0102, false, vec![5, 3]).unwrap();
    let bytes = acl.to_bytes();
    assert_eq!(bytes.len(), 32 + 8 + 1 + 2 + 2 * 8 + 64);
    assert_eq!(bytes[..32], manager.public().to_bytes());
    assert_eq!(
        bytes[32..59],
        [
            0, 0, 0, 0, 0, 0, 1, 2, // version
            0, // off
            0, 2, // count
            0, 0, 0, 0, 0, 0, 0, 3, // characters, ascending
            0, 0, 0, 0, 0, 0, 0, 5,
        ]
    );
}

#[test]
fn an_acl_with_any_byte_changed_is_refused() {
    let bytes = Acl::sign(&key(1), 7, true, vec![1, 2]).unwrap().to_bytes();
    // Flip the version, the flag and the signature in turn.
    for at in [39, 40, bytes.len() - 1] {
        let mut tampered = bytes.clone();
        tampered[at] ^= 1;
        assert!(Acl::from_bytes(&tampered).is_err(), "byte {at}");
    }
    // Claim another signer.
    let mut stranger = bytes.clone();
    stranger[..32].copy_from_slice(&key(2).public().to_bytes());
    assert_eq!(
        Acl::from_bytes(&stranger),
        Err(InvalidSnapshot::BadSignature)
    );
    assert_eq!(
        Acl::from_bytes(&bytes[..bytes.len() - 1]),
        Err(InvalidSnapshot::Truncated)
    );
    assert_eq!(
        Acl::from_bytes(&[bytes.as_slice(), &[0]].concat()),
        Err(InvalidSnapshot::TrailingBytes)
    );
}

#[test]
fn an_acl_holds_at_most_a_thousand_characters() {
    assert!(Acl::sign(&key(1), 1, true, (1..=1000).collect()).is_ok());
    assert_eq!(
        Acl::sign(&key(1), 1, true, (1..=1001).collect()),
        Err(InvalidSnapshot::TooMany(1001))
    );
    // Duplicates count once.
    assert!(Acl::sign(&key(1), 1, true, vec![7; 2000]).is_ok());
}

#[test]
fn an_acl_read_with_over_a_thousand_characters_is_refused() {
    let mut bytes = Acl::sign(&key(1), 1, true, vec![]).unwrap().to_bytes();
    bytes.truncate(41);
    bytes.extend_from_slice(&1001u16.to_be_bytes());
    bytes.extend((1..=1001u64).flat_map(u64::to_be_bytes));
    bytes.extend_from_slice(&[0; 64]);
    assert_eq!(Acl::from_bytes(&bytes), Err(InvalidSnapshot::TooMany(1001)));
}

#[test]
fn an_acl_read_unsorted_is_refused() {
    let mut bytes = Acl::sign(&key(1), 1, true, vec![1, 2]).unwrap().to_bytes();
    bytes[43..59].rotate_left(8);
    assert_eq!(Acl::from_bytes(&bytes), Err(InvalidSnapshot::NotCanonical));
}

#[test]
fn a_managers_list_reads_back_from_its_canonical_bytes() {
    let owner = key(1);
    let (a, b) = (key(2).public(), key(3).public());
    let list = ManagersList::sign(&owner, 4, vec![b, a, b]).unwrap();
    assert_eq!(list.signer(), owner.public());
    assert_eq!(list.version(), 4);
    let mut sorted = vec![a, b];
    sorted.sort();
    assert_eq!(list.managers(), sorted);
    assert!(list.contains(a));
    assert!(!list.contains(owner.public()));
    assert_eq!(list.to_bytes().len(), 32 + 8 + 1 + 2 * 32 + 64);
    assert_eq!(ManagersList::from_bytes(&list.to_bytes()), Ok(list.clone()));

    let mut tampered = list.to_bytes();
    tampered[40] ^= 1;
    assert!(ManagersList::from_bytes(&tampered).is_err());
}

#[test]
fn a_handover_carries_the_managers_list_it_hands_over_under() {
    let (owner, next) = (key(1), key(2));
    let list = ManagersList::sign(&owner, 3, vec![next.public()]).unwrap();
    let link = Handover::sign(&owner, 1, next.public(), list.clone(), None).unwrap();
    assert_eq!(link.signer(), owner.public());
    assert_eq!(link.version(), 1);
    assert_eq!(link.to(), next.public());
    assert_eq!(link.managers(), &list);
    assert_eq!(Handover::from_bytes(&link.to_bytes()), Ok(link.clone()));

    let mut tampered = link.to_bytes();
    tampered[39] ^= 1;
    assert!(Handover::from_bytes(&tampered).is_err());
}

#[test]
fn a_handover_carries_the_acl_in_force_and_any_change_to_it_is_refused() {
    let (owner, next, manager) = (key(1), key(2), key(3));
    let list = ManagersList::sign(&owner, 3, vec![next.public()]).unwrap();
    let acl = Acl::sign(&manager, 7, true, vec![100, 200]).unwrap();
    let link = Handover::sign(&owner, 1, next.public(), list.clone(), Some(acl.clone())).unwrap();
    assert_eq!(link.acl(), Some(&acl));
    let bytes = link.to_bytes();
    assert_eq!(Handover::from_bytes(&bytes), Ok(link));

    // Right after the managers list: the flag, then the ACL.
    let flag = 32 + 8 + 32 + list.to_bytes().len();
    assert_eq!(bytes[flag], 1);
    assert_eq!(&bytes[flag + 1..bytes.len() - 64], acl.to_bytes());
    for at in [flag, flag + 1 + 50, bytes.len() - 70] {
        let mut tampered = bytes.clone();
        tampered[at] ^= 1;
        assert!(Handover::from_bytes(&tampered).is_err(), "byte {at}");
    }

    let none = Handover::sign(&owner, 1, next.public(), list, None).unwrap();
    assert_eq!(none.to_bytes()[flag], 0);
    assert_eq!(none.to_bytes().len(), flag + 1 + 64);
}

#[test]
fn a_handover_is_only_to_a_manager_on_the_signers_own_list() {
    let (owner, next) = (key(1), key(2));
    let without = ManagersList::sign(&owner, 3, vec![key(3).public()]).unwrap();
    assert_eq!(
        Handover::sign(&owner, 1, next.public(), without, None),
        Err(InvalidSnapshot::NotAManager)
    );
    let someone_elses = ManagersList::sign(&key(4), 3, vec![next.public()]).unwrap();
    assert_eq!(
        Handover::sign(&owner, 1, next.public(), someone_elses, None),
        Err(InvalidSnapshot::NotAManager)
    );
}

#[test]
fn a_signature_over_one_kind_of_snapshot_does_not_pass_as_another() {
    let owner = key(1);
    let list = ManagersList::sign(&owner, 1, vec![]).unwrap().to_bytes();
    let acl = Acl::sign(&owner, 1, false, vec![]).unwrap().to_bytes();
    // Drop the ACL's flag and count, leaving a zero count of managers.
    let forged = [&acl[..41], &acl[43..]].concat();
    assert_eq!(forged.len(), list.len());
    assert_eq!(
        ManagersList::from_bytes(&forged),
        Err(InvalidSnapshot::BadSignature)
    );
}
