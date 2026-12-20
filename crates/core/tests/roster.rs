//! The roster (ADR 0017): every character switched on in the map, with the
//! member it belongs to and when it joined.

use polarized_core::{
    ActorId, EditError, MapDocument, MapId, MapName, PeerSyncState, RosterEntry, System, SystemId,
    Timestamp,
};

const ALICE: &str = "alice.onion";
const BOB: &str = "bob.onion";

fn actor(byte: u8) -> ActorId {
    ActorId(vec![byte; 16])
}

fn create(byte: u8) -> MapDocument {
    let name = MapName::new("Chain".to_owned()).unwrap();
    MapDocument::create(MapId([7; 16]), name, actor(byte))
}

fn entry(member: &str, character_id: u64, name: &str, joined_at: i64) -> RosterEntry {
    RosterEntry {
        character_id,
        name: name.to_owned(),
        member: member.to_owned(),
        joined_at: Timestamp(joined_at),
    }
}

fn sync(a: &mut MapDocument, b: &mut MapDocument) {
    let (mut to_b, mut to_a) = (PeerSyncState::new(), PeerSyncState::new());
    loop {
        let from_a = a.generate_sync_message(&mut to_b);
        if let Some(m) = &from_a {
            b.receive_sync_message(&mut to_a, m).unwrap();
        }
        let from_b = b.generate_sync_message(&mut to_a);
        if let Some(m) = &from_b {
            a.receive_sync_message(&mut to_b, m).unwrap();
        }
        if from_a.is_none() && from_b.is_none() {
            return;
        }
    }
}

/// Alice's map, and Bob's synced copy of it.
fn two_members() -> (MapDocument, MapDocument) {
    let mut alice = create(1);
    let mut bob = MapDocument::empty(alice.id(), actor(2));
    sync(&mut alice, &mut bob);
    (alice, bob)
}

#[test]
fn an_added_character_is_on_the_roster_for_every_member() {
    let (mut alice, mut bob) = two_members();
    let arr = entry(ALICE, 1, "Arr Glarks", 1_000);
    alice.add_to_roster(&arr).unwrap();
    sync(&mut alice, &mut bob);
    assert_eq!(bob.state().unwrap().roster, [arr]);
}

#[test]
fn adding_a_character_again_writes_nothing() {
    let mut doc = create(1);
    let first = entry(ALICE, 1, "Arr Glarks", 1_000);
    doc.add_to_roster(&first).unwrap();
    let heads = doc.heads();
    doc.add_to_roster(&entry(ALICE, 1, "Renamed", 2_000))
        .unwrap();
    assert_eq!(doc.heads(), heads);
    assert_eq!(doc.state().unwrap().roster, [first]);
}

#[test]
fn two_members_filling_the_roster_of_an_existing_map_at_once_keep_every_entry() {
    // A map has no roster until its members add to it, as one made by an
    // older version.
    let (mut alice, mut bob) = two_members();
    assert_eq!(alice.state().unwrap().roster, []);
    let entries = [
        entry(ALICE, 1, "Arr", 1_000),
        entry(ALICE, 2, "Bee", 1_000),
        entry(BOB, 1, "Arr", 1_001),
        entry(BOB, 3, "Cee", 1_001),
    ];
    for e in &entries {
        let doc = if e.member == ALICE {
            &mut alice
        } else {
            &mut bob
        };
        doc.add_to_roster(e).unwrap();
    }
    sync(&mut alice, &mut bob);
    assert_eq!(alice.state().unwrap().roster, entries);
    assert_eq!(bob.state().unwrap().roster, entries);
}

#[test]
fn a_member_leaving_takes_only_its_own_entries() {
    let (mut alice, mut bob) = two_members();
    alice.add_to_roster(&entry(ALICE, 1, "Arr", 1)).unwrap();
    alice.add_to_roster(&entry(ALICE, 2, "Bee", 1)).unwrap();
    let cee = entry(BOB, 3, "Cee", 2);
    bob.add_to_roster(&cee).unwrap();
    sync(&mut alice, &mut bob);

    alice.remove_from_roster(ALICE).unwrap();
    sync(&mut alice, &mut bob);
    assert_eq!(bob.state().unwrap().roster, [cee]);
}

#[test]
fn the_roster_is_saved_and_leaves_the_rest_of_the_map_alone() {
    let mut doc = create(1);
    let arr = entry(ALICE, 1, "Arr", 1_000);
    doc.add_to_roster(&arr).unwrap();
    doc.put_system(&System::new(SystemId(31000005), Timestamp(5)))
        .unwrap();
    let bytes = doc.save();
    let state = MapDocument::load(doc.id(), actor(1), &bytes)
        .unwrap()
        .state()
        .unwrap();
    assert_eq!(state.roster, [arr]);
    assert_eq!(state.systems.len(), 1);
    assert_eq!(state.meta.name.as_str(), "Chain");
}

#[test]
fn a_roster_read_from_one_document_can_be_carried_into_another() {
    // What a re-base does with the roster, and a revocation without the
    // revoked member's entries (ADR 0017).
    let mut old = create(1);
    let arr = entry(ALICE, 1, "Arr", 1_000);
    old.add_to_roster(&arr).unwrap();
    old.add_to_roster(&entry(BOB, 3, "Cee", 2_000)).unwrap();

    let mut new = create(1);
    for e in old.state().unwrap().roster {
        if e.member != BOB {
            new.add_to_roster(&e).unwrap();
        }
    }
    assert_eq!(new.state().unwrap().roster, [arr]);
}

#[test]
fn a_joiner_cannot_add_to_the_roster_before_the_map_arrives() {
    let id = create(1).id();
    let mut joiner = MapDocument::empty(id, actor(2));
    let refused = Err(EditError::NotInitialised);
    assert_eq!(joiner.add_to_roster(&entry(BOB, 3, "Cee", 1)), refused);
    assert_eq!(joiner.remove_from_roster(BOB), refused);
}
