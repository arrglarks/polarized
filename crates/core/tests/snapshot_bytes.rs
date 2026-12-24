//! The byte forms of the signed snapshots (ADR 0018). Old clients read and
//! check them, so a kind's bytes never change once released: a change here
//! would make them reject a link and disagree about who the owner is.

use polarized_core::{
    Acl, Handover, ManagersList, MapId, MemberBinding, RoleSnapshots, SigningKey, Snapshot,
};

const MAP: MapId = MapId([7; 16]);

fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes([n; 32])
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn existing_kinds() -> [Snapshot; 4] {
    let (owner, manager) = (key(1), key(2));
    let list = ManagersList::sign(&owner, 3, vec![manager.public()]).unwrap();
    let acl = Acl::sign(&manager, 5, true, vec![90_000_001, 90_000_002]).unwrap();
    let link =
        Handover::sign(&owner, 1, manager.public(), list.clone(), Some(acl.clone())).unwrap();
    [
        Snapshot::Handover(link),
        Snapshot::Managers(list),
        Snapshot::Acl(acl),
        Snapshot::Binding(MemberBinding::sign(&owner, MAP, [9; 32])),
    ]
}

/// Each kind as every released version writes and reads it.
const HANDOVER: &str = "\
     008a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c00000000000000\
     018139770ea87d175f56a35466c34c7ecccb8d8a91b4ee37a25df60f5b8fc9b3948a88e3dd7409f1\
     95fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c0000000000000003018139770ea87d\
     175f56a35466c34c7ecccb8d8a91b4ee37a25df60f5b8fc9b3942cc02785bc1149ff200eaa0e997a\
     53fb3b1e94a8f1960c91322a51da4bf7f9e50a51d683f1ab88c4ce33ce599d2afe2173692f189b29\
     00b801afc7618a819e0e018139770ea87d175f56a35466c34c7ecccb8d8a91b4ee37a25df60f5b8f\
     c9b394000000000000000501000200000000055d4a8100000000055d4a82266216c5f415bd68f0ea\
     2ac186a3d5f8fa93e0a4c122a05333f1cf109947078d7d53cd0d98e7fe74408c467b727644638f1a\
     e857c8c9fe4592babd2b46fd8c064411b80ee751009c1f287edbf583d5651e2dd95049ceda9ccaa6\
     3caefbc03af2f997a87c965a29ed4dbafedd186376cc14fc474fddbe7a1614ef96e574ebea09\
     ";
const MANAGERS: &str = "\
     018a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c00000000000000\
     03018139770ea87d175f56a35466c34c7ecccb8d8a91b4ee37a25df60f5b8fc9b3942cc02785bc11\
     49ff200eaa0e997a53fb3b1e94a8f1960c91322a51da4bf7f9e50a51d683f1ab88c4ce33ce599d2a\
     fe2173692f189b2900b801afc7618a819e0e\
     ";
const ACL: &str = "\
     028139770ea87d175f56a35466c34c7ecccb8d8a91b4ee37a25df60f5b8fc9b39400000000000000\
     0501000200000000055d4a8100000000055d4a82266216c5f415bd68f0ea2ac186a3d5f8fa93e0a4\
     c122a05333f1cf109947078d7d53cd0d98e7fe74408c467b727644638f1ae857c8c9fe4592babd2b\
     46fd8c06\
     ";
const BINDING: &str = "\
     038a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c07070707070707\
     07070707070707070709090909090909090909090909090909090909090909090909090909090909\
     09b5a083545b7eaca8d04a34eebed845fd557422ab39ab90b48427cddacf73abb6a9d919e21f572b\
     dee1702f713bc583bc9343c94c4baca15eaca4889ea65e220d\
     ";

#[test]
fn the_existing_kinds_keep_their_byte_forms() {
    for (snapshot, bytes) in existing_kinds()
        .iter()
        .zip([HANDOVER, MANAGERS, ACL, BINDING])
    {
        assert_eq!(hex(&snapshot.to_bytes()), bytes);
    }
}

#[test]
fn an_entry_of_an_unknown_kind_is_skipped_without_dropping_the_others() {
    let mut entries: Vec<Vec<u8>> = existing_kinds().iter().map(Snapshot::to_bytes).collect();
    let all = RoleSnapshots::from_entries(MAP, key(1).public(), entries.iter().map(Vec::as_slice));
    entries.insert(1, [&[200], &entries[1][1..]].concat());
    let read = RoleSnapshots::from_entries(MAP, key(1).public(), entries.iter().map(Vec::as_slice));
    assert_eq!(read, all);
    assert_eq!(read.roles().owner(), Some(key(2).public()));
    assert!(read.roles().acl().is_some());
}
