//! Map-wide destinations in the map document (spec #614, D3, D4 and D6):
//! what concurrent edits come to, and what an edit to the homes deletes. The
//! scenario numbers are the spec's.

use polarized_core::hex::from_hex;
use polarized_core::{
    ActorId, DocumentId, EditError, Epoch, Homes, MapDocument, MapId, MapName, PeerSyncState,
    SystemId, Timestamp,
};

const JITA: SystemId = SystemId(30_000_142);
const AMARR: SystemId = SystemId(30_002_187);
const PERIMETER: SystemId = SystemId(30_000_144);
const DODIXIE: SystemId = SystemId(30_002_659);

/// A map called "Chain" with the home Jita, as saved by 0.11.0, which knew
/// no map-wide destinations.
const FROM_BEFORE: &str = "\
     505a4d4401070707070707070707070707070707070000000089a3719e3fe02ce390f5951414fb9c42\
     856f4a83f15e9ebd00da0101100101010101010101010101010101010101df8daa3ab1ff8d2e70aed0\
     12330c3c510354e71542f08bc4837ae9f659449c74060102030213022302400256020b010402051304\
     153f21022308340242085609570a8001027f007f017f077f007f007f070005020000057e020600067f\
     007a0b636f6e6e656374696f6e7305686f6d6573046e616d650a7369676e6174757265730773797374\
     656d731133303030303134322f61646465645f61740001070002037b7b037e030206017d0002010200\
     020102007f5602007e1444436861696e058e88a70e070000";

fn actor(byte: u8) -> ActorId {
    ActorId(vec![byte; 16])
}

fn create(byte: u8) -> MapDocument {
    let name = MapName::new("Chain".to_owned()).unwrap();
    MapDocument::create(MapId([7; 16]), name, actor(byte))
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

/// `alice`'s map, and Bob's synced copy of it.
fn with_bob(mut alice: MapDocument) -> (MapDocument, MapDocument) {
    let mut bob = MapDocument::empty(alice.id(), actor(2));
    sync(&mut alice, &mut bob);
    (alice, bob)
}

fn homes(systems: &[SystemId]) -> Homes {
    Homes::try_from(systems.to_vec()).unwrap()
}

fn listed(doc: &MapDocument) -> Vec<SystemId> {
    let state = doc.state().unwrap();
    state.map_destinations.into_keys().collect()
}

// 27
#[test]
fn two_members_adding_different_systems_at_once_list_both() {
    let (mut alice, mut bob) = with_bob(create(1));
    alice.add_map_destination(AMARR, Timestamp(1_000)).unwrap();
    bob.add_map_destination(DODIXIE, Timestamp(2_000)).unwrap();
    sync(&mut alice, &mut bob);
    for doc in [&alice, &bob] {
        let destinations = doc.state().unwrap().map_destinations;
        assert_eq!(
            Vec::from_iter(destinations),
            [(AMARR, Timestamp(1_000)), (DODIXIE, Timestamp(2_000))]
        );
    }
}

// 28
#[test]
fn two_members_adding_the_first_to_a_map_from_before_list_both() {
    let id = DocumentId {
        map_id: MapId([7; 16]),
        epoch: Epoch {
            seq: 0,
            id: [
                137, 163, 113, 158, 63, 224, 44, 227, 144, 245, 149, 20, 20, 251, 156, 66,
            ],
        },
    };
    let saved = from_hex(FROM_BEFORE).unwrap();
    let from_before = MapDocument::load(id, actor(1), &saved).unwrap();
    assert_eq!(from_before.document_homes(), Some(vec![JITA]));
    let (mut alice, mut bob) = with_bob(from_before);
    assert_eq!(listed(&alice), []);

    alice.add_map_destination(AMARR, Timestamp(1_000)).unwrap();
    bob.add_map_destination(DODIXIE, Timestamp(2_000)).unwrap();
    sync(&mut alice, &mut bob);
    assert_eq!(listed(&alice), [AMARR, DODIXIE]);
    assert_eq!(listed(&bob), [AMARR, DODIXIE]);
}

// 29
#[test]
fn an_add_wins_over_a_remove_that_hadnt_seen_it() {
    let (mut alice, mut bob) = with_bob(create(1));
    alice.add_map_destination(AMARR, Timestamp(1_000)).unwrap();
    sync(&mut alice, &mut bob);

    alice.remove_map_destination(AMARR).unwrap();
    bob.remove_map_destination(AMARR).unwrap();
    bob.add_map_destination(AMARR, Timestamp(2_000)).unwrap();
    assert_eq!(listed(&alice), []);
    sync(&mut alice, &mut bob);
    assert_eq!(listed(&alice), [AMARR]);
    assert_eq!(listed(&bob), [AMARR]);
}

// 30
#[test]
fn one_made_a_home_and_map_wide_at_once_is_a_home_and_gone_once_it_stops_being_one() {
    let mut alice = create(1);
    alice.set_homes(&Homes::new(JITA)).unwrap();
    let (mut alice, mut bob) = with_bob(alice);
    alice.set_homes(&homes(&[JITA, AMARR])).unwrap();
    bob.add_map_destination(AMARR, Timestamp(1_000)).unwrap();
    sync(&mut alice, &mut bob);
    for doc in [&alice, &bob] {
        // It has an entry, which doesn't count while it is a home.
        assert!(doc.state().unwrap().is_home(AMARR));
        assert_eq!(listed(doc), [AMARR]);
    }

    alice.set_homes(&Homes::new(JITA)).unwrap();
    sync(&mut alice, &mut bob);
    for doc in [&alice, &bob] {
        assert!(!doc.state().unwrap().is_home(AMARR));
        assert_eq!(listed(doc), []);
    }
}

#[test]
fn an_edit_to_the_homes_deletes_only_the_entries_of_those_it_adds_or_removes() {
    let mut doc = create(1);
    doc.set_homes(&homes(&[JITA, DODIXIE])).unwrap();
    for system in [JITA, AMARR, DODIXIE, PERIMETER] {
        doc.add_map_destination(system, Timestamp(1_000)).unwrap();
    }
    // Dodixie goes, Amarr comes, and Jita stays.
    doc.set_homes(&homes(&[AMARR, JITA])).unwrap();
    assert_eq!(listed(&doc), [JITA, PERIMETER]);
}

// D9: the copy of a signed list isn't an edit to the homes.
#[test]
fn copying_the_homes_into_the_document_deletes_no_entry() {
    let mut doc = create(1);
    doc.add_map_destination(AMARR, Timestamp(1_000)).unwrap();
    doc.write_homes(&[AMARR]).unwrap();
    assert_eq!(listed(&doc), [AMARR]);
}

// 31
#[test]
fn adding_a_listed_one_or_removing_one_that_isnt_writes_nothing() {
    let mut doc = create(1);
    doc.add_map_destination(AMARR, Timestamp(1_000)).unwrap();
    let heads = doc.heads();
    doc.add_map_destination(AMARR, Timestamp(2_000)).unwrap();
    assert_eq!(doc.remove_map_destination(DODIXIE), Ok(None));
    assert_eq!(doc.heads(), heads);
    assert_eq!(
        doc.state().unwrap().map_destinations[&AMARR],
        Timestamp(1_000)
    );
}

// One edit has to put right what a modified client writes, and could only
// remove an entry written as the app writes it.
#[test]
fn an_entry_whose_system_is_written_another_way_is_not_listed() {
    let mut doc = create(1);
    let mut raw = automerge::AutoCommit::load(&doc.save_incremental()).unwrap();
    for system in ["+30002187", "030002659"] {
        use automerge::transaction::Transactable;
        let key = format!("destinations/{system}/added_at");
        raw.put(automerge::ROOT, key, 1_000_i64).unwrap();
    }
    doc.load_incremental(&raw.save_incremental()).unwrap();
    doc.add_map_destination(PERIMETER, Timestamp(1_000))
        .unwrap();
    assert_eq!(listed(&doc), [PERIMETER]);

    // Nor is one in the way of an entry that counts.
    doc.add_map_destination(AMARR, Timestamp(2_000)).unwrap();
    assert_eq!(listed(&doc), [PERIMETER, AMARR]);
    doc.remove_map_destination(AMARR).unwrap();
    assert_eq!(listed(&doc), [PERIMETER]);
}

#[test]
fn a_joiner_cannot_edit_them_before_the_map_arrives() {
    let mut joiner = MapDocument::empty(create(1).id(), actor(2));
    let refused = EditError::NotInitialised;
    assert_eq!(
        joiner.add_map_destination(AMARR, Timestamp(1)),
        Err(refused.clone())
    );
    assert_eq!(joiner.remove_map_destination(AMARR), Err(refused));
}
