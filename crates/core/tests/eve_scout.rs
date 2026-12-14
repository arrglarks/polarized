//! The EVE-Scout import (spec #131 §2.3–§5.1, #235): members write the
//! feed entries that touch their map as imported connections, and members
//! importing the same copy concurrently converge.

use polarized_core::{
    ActorId, Connection, ConnectionId, Entry, EntryId, HoleType, Homes, MapDocument, MapId,
    MapName, PeerSyncState, ScanGroup, SigId, Signature, SignatureGroup, SignatureKey, System,
    SystemId, Timestamp, Wormhole,
};

const MAP: MapId = MapId([9; 16]);
const HOME: SystemId = SystemId(31000123);
const J1: SystemId = SystemId(31000200);
const J2: SystemId = SystemId(31000300);
const J3: SystemId = SystemId(31000400);
const THERA: SystemId = SystemId(31000005);
const TURNUR: SystemId = SystemId(30002086);

/// When the tests run: every entry is still live.
const NOW: Timestamp = Timestamp(50_000_000);

fn t(millis: i64) -> Timestamp {
    Timestamp(millis)
}

fn actor(byte: u8) -> ActorId {
    ActorId(vec![byte; 16])
}

fn sig(id: &str) -> SigId {
    SigId::parse(id).unwrap()
}

fn hole(name: &str) -> HoleType {
    HoleType::parse(name).unwrap()
}

/// Entry `id` from `hub`'s `hub_sig` to `far`'s `far_sig`: a Q063 on the
/// hub's side, created at 1 000 and expiring well after [`NOW`].
fn entry(id: u64, hub: SystemId, hub_sig: &str, far: SystemId, far_sig: &str) -> Entry {
    Entry {
        id: EntryId(id),
        hub,
        hub_sig: sig(hub_sig),
        far,
        far_sig: sig(far_sig),
        wh_type: hole("Q063"),
        exits_outward: true,
        created_at: t(1_000),
        updated_at: t(2_000),
        expires_at: t(100_000_000),
    }
}

fn key(system: SystemId, id: &str) -> SignatureKey {
    SignatureKey {
        system_id: system,
        sig_id: sig(id),
    }
}

fn founded(hub: SystemId, hub_sig: &str, far: SystemId) -> ConnectionId {
    ConnectionId::founded(hub, far, key(hub, hub_sig)).unwrap()
}

/// Exchanges sync messages both ways until neither side has anything left.
fn sync(a: &mut MapDocument, b: &mut MapDocument) {
    let mut a_to_b = PeerSyncState::new();
    let mut b_to_a = PeerSyncState::new();
    for _ in 0..100 {
        let from_a = a.generate_sync_message(&mut a_to_b);
        if let Some(msg) = &from_a {
            b.receive_sync_message(&mut b_to_a, msg).unwrap();
        }
        let from_b = b.generate_sync_message(&mut b_to_a);
        if let Some(msg) = &from_b {
            a.receive_sync_message(&mut a_to_b, msg).unwrap();
        }
        if from_a.is_none() && from_b.is_none() {
            return;
        }
    }
    panic!("sync did not settle");
}

/// Two members of a map whose home HOME has an open hole into J1.
fn two_members() -> (MapDocument, MapDocument) {
    let mut a = MapDocument::create(MAP, MapName::new("Chain".into()).unwrap(), actor(1));
    a.put_system(&System::new(HOME, t(10))).unwrap();
    a.set_homes(&Homes::new(HOME)).unwrap();
    a.put_system(&System::new(J1, t(10))).unwrap();
    a.add_connection(HOME, J1, t(10)).unwrap();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    (a, b)
}

fn connection(doc: &MapDocument, id: ConnectionId) -> Option<Connection> {
    doc.state().unwrap().connections.get(&id).cloned()
}

#[test]
fn an_entry_into_the_chain_becomes_an_imported_connection() {
    let (mut a, _) = two_members();
    let e = entry(4242, THERA, "ABC-123", J1, "XYZ-789");

    a.import_eve_scout(std::slice::from_ref(&e), NOW).unwrap();

    let state = a.state().unwrap();
    let id = founded(THERA, "ABC-123", J1);
    // Thera is the low end: its Q063 leads out, K162 on J1.
    assert_eq!(
        state.connections[&id],
        Connection {
            id,
            low_wormhole: Wormhole {
                sig_id: Some(sig("ABC-123")),
                hole_type: Some(hole("Q063")),
            },
            high_wormhole: Wormhole {
                sig_id: Some(sig("XYZ-789")),
                hole_type: Some(hole("K162")),
            },
            first_seen: t(1_000),
            eol: None,
            mass: None,
            collapsed: None,
            removed_at: None,
            source: Some("eve-scout/4242".into()),
            source_dismissed_at: None,
        }
    );
    assert_eq!(state.systems[&THERA], System::new(THERA, t(1_000)));
    assert_eq!(
        state.systems[&J1],
        System::new(J1, t(10)),
        "J1 is untouched"
    );
    for k in [key(THERA, "ABC-123"), key(J1, "XYZ-789")] {
        assert_eq!(
            state.signatures[&k],
            Signature {
                system_id: k.system_id,
                sig_id: k.sig_id,
                scan_group: ScanGroup::CosmicSignature,
                group: SignatureGroup::Wormhole,
                name: None,
                signal_strength: 100.0,
                created_at: t(1_000),
                updated_at: t(2_000),
                hole_type: None,
                class: None,
                eol: None,
                mass: None,
            }
        );
    }
}

#[test]
fn a_hole_type_leading_in_goes_on_the_far_side() {
    let (mut a, _) = two_members();
    let e = Entry {
        exits_outward: false,
        ..entry(1, THERA, "ABC-123", J1, "XYZ-789")
    };

    a.import_eve_scout(&[e], NOW).unwrap();

    let c = connection(&a, founded(THERA, "ABC-123", J1)).unwrap();
    assert_eq!(c.wormhole_in(THERA).unwrap().hole_type, Some(hole("K162")));
    assert_eq!(c.wormhole_in(J1).unwrap().hole_type, Some(hole("Q063")));
}

#[test]
fn touch_is_transitive_through_hubs_and_shared_far_systems() {
    let (mut a, _) = two_members();
    let feed = [
        // Turnur reaches the map only through J3, which only Thera reaches.
        entry(1, TURNUR, "TUR-001", J3, "JJJ-003"),
        entry(2, THERA, "THE-002", J2, "JJJ-002"),
        entry(3, THERA, "THE-003", J3, "JJJ-033"),
        entry(4, TURNUR, "TUR-004", SystemId(31000500), "JJJ-005"),
        // The one into the chain.
        entry(5, THERA, "THE-005", J1, "JJJ-001"),
    ];

    let plan = a.import_eve_scout(&feed, NOW).unwrap();

    assert_eq!(plan.created().count(), 5);
    let state = a.state().unwrap();
    for e in &feed {
        assert_eq!(
            state.connections[&e.connection_id()].source,
            Some(format!("eve-scout/{}", e.id))
        );
    }
}

#[test]
fn entries_touching_only_pins_islands_collapsed_or_removed_systems_are_left_out() {
    let (mut a, _) = two_members();
    let pinned = SystemId(31000600);
    let island = SystemId(31000700);
    let beyond_collapse = SystemId(31000800);
    let removed = SystemId(31000900);
    let mut pin = System::new(pinned, t(10));
    pin.pinned = true;
    a.put_system(&pin).unwrap();
    a.put_system(&System::new(island, t(10))).unwrap();
    a.put_system(&System::new(J2, t(10))).unwrap();
    a.add_connection(island, J2, t(10)).unwrap();
    a.put_system(&System::new(beyond_collapse, t(10))).unwrap();
    let collapsed = a.add_connection(J1, beyond_collapse, t(10)).unwrap();
    a.mark_collapsed(collapsed, t(20)).unwrap();
    a.put_system(&System::new(removed, t(10))).unwrap();
    a.add_connection(J1, removed, t(10)).unwrap();
    a.mark_system_removed(removed, t(20)).unwrap();
    let before = a.heads();

    let plan = a
        .import_eve_scout(
            &[
                entry(1, THERA, "THE-001", pinned, "JJJ-001"),
                entry(2, THERA, "THE-002", island, "JJJ-002"),
                entry(3, TURNUR, "TUR-003", beyond_collapse, "JJJ-003"),
                entry(4, TURNUR, "TUR-004", removed, "JJJ-004"),
            ],
            NOW,
        )
        .unwrap();

    assert_eq!(plan.created().count(), 0);
    assert_eq!(a.heads(), before, "nothing is written");
}

#[test]
fn members_importing_the_same_copy_concurrently_converge_on_one_connection() {
    let (mut a, mut b) = two_members();
    let feed = [
        entry(1, THERA, "THE-001", J1, "JJJ-001"),
        entry(2, THERA, "THE-002", J2, "JJJ-002"),
    ];

    a.import_eve_scout(&feed, NOW).unwrap();
    b.import_eve_scout(&feed, NOW).unwrap();
    let alone = a.state().unwrap();
    sync(&mut a, &mut b);

    let merged = a.state().unwrap();
    assert_eq!(merged, b.state().unwrap());
    assert_eq!(merged, alone, "the merge is what either wrote alone");
    assert_eq!(merged.connections.len(), 3, "HOME–J1 and the two imports");
    for k in [key(THERA, "THE-001"), key(J1, "JJJ-001")] {
        assert_eq!(polarized_core::claimants(&merged, &k).len(), 1);
    }
    let before = a.heads();
    a.import_eve_scout(&feed, NOW).unwrap();
    assert_eq!(a.heads(), before, "nothing left to write after the merge");
}

#[test]
fn re_importing_the_same_copy_writes_nothing() {
    let (mut a, _) = two_members();
    let feed = [entry(1, THERA, "THE-001", J1, "JJJ-001")];
    a.import_eve_scout(&feed, NOW).unwrap();
    let before = a.heads();

    let plan = a.import_eve_scout(&feed, NOW).unwrap();

    assert_eq!(plan.created().count(), 0);
    assert_eq!(a.heads(), before);
}

#[test]
fn an_entry_whose_signature_a_member_connection_claims_leaves_the_map_alone() {
    let (mut a, _) = two_members();
    // A member founded J1's side from J1: "Leads to Thera" on JJJ-001.
    a.upsert_signature(&Signature {
        system_id: J1,
        sig_id: sig("JJJ-001"),
        scan_group: ScanGroup::CosmicSignature,
        group: SignatureGroup::Wormhole,
        name: None,
        signal_strength: 50.0,
        created_at: t(500),
        updated_at: t(500),
        hole_type: None,
        class: None,
        eol: None,
        mass: None,
    })
    .unwrap();
    a.name_unknown_system(&key(J1, "JJJ-001"), THERA, t(600))
        .unwrap();
    let before = a.heads();

    let plan = a
        .import_eve_scout(&[entry(1, THERA, "THE-001", J1, "JJJ-001")], NOW)
        .unwrap();

    assert_eq!(plan.created().count(), 0);
    assert_eq!(a.heads(), before);
}

#[test]
fn a_member_connection_founded_on_the_hub_signature_is_left_alone() {
    let (mut a, _) = two_members();
    a.put_system(&System::new(THERA, t(10))).unwrap();
    a.upsert_signature(&Signature {
        system_id: THERA,
        sig_id: sig("THE-001"),
        scan_group: ScanGroup::CosmicSignature,
        group: SignatureGroup::Wormhole,
        name: None,
        signal_strength: 50.0,
        created_at: t(500),
        updated_at: t(500),
        hole_type: None,
        class: None,
        eol: None,
        mass: None,
    })
    .unwrap();
    a.name_unknown_system(&key(THERA, "THE-001"), J1, t(600))
        .unwrap();
    let before = a.heads();

    a.import_eve_scout(&[entry(1, THERA, "THE-001", J1, "JJJ-001")], NOW)
        .unwrap();

    assert_eq!(a.heads(), before);
    let c = connection(&a, founded(THERA, "THE-001", J1)).unwrap();
    assert_eq!(c.source, None, "the member's connection stays theirs");
}

#[test]
fn a_removed_connection_or_far_system_blocks_its_entry() {
    let (mut a, _) = two_members();
    let feed = [
        entry(1, THERA, "THE-001", J1, "JJJ-001"),
        entry(2, THERA, "THE-002", J2, "JJJ-002"),
    ];
    a.import_eve_scout(&feed[..1], NOW).unwrap();
    a.mark_connection_removed(feed[0].connection_id(), t(3_000))
        .unwrap();
    a.put_system(&System::new(J2, t(10))).unwrap();
    a.mark_system_removed(J2, t(3_000)).unwrap();
    let before = a.heads();

    let plan = a.import_eve_scout(&feed, NOW).unwrap();

    assert_eq!(plan.created().count(), 0);
    assert_eq!(a.heads(), before);
}

#[test]
fn a_jump_mapped_pair_merges_with_the_import() {
    let (mut a, _) = two_members();
    a.put_system(&System::new(THERA, t(10))).unwrap();
    let bare = a.add_connection(THERA, J1, t(500)).unwrap();

    a.import_eve_scout(&[entry(1, THERA, "THE-001", J1, "JJJ-001")], NOW)
        .unwrap();

    let state = a.state().unwrap();
    let id = founded(THERA, "THE-001", J1);
    assert_eq!(polarized_core::merged_twin(&state, &bare), Some(id));
    assert_eq!(polarized_core::listed_as(&state, bare), id);
}

#[test]
fn a_signature_already_on_the_map_keeps_its_fields_but_unknown_becomes_wormhole() {
    let (mut a, _) = two_members();
    let pasted = Signature {
        system_id: J1,
        sig_id: sig("JJJ-001"),
        scan_group: ScanGroup::CosmicSignature,
        group: SignatureGroup::Unknown,
        name: None,
        signal_strength: 37.5,
        created_at: t(500),
        updated_at: t(600),
        hole_type: None,
        class: None,
        eol: None,
        mass: None,
    };
    a.upsert_signature(&pasted).unwrap();

    a.import_eve_scout(&[entry(1, THERA, "THE-001", J1, "JJJ-001")], NOW)
        .unwrap();

    assert_eq!(
        a.state().unwrap().signatures[&key(J1, "JJJ-001")],
        Signature {
            group: SignatureGroup::Wormhole,
            ..pasted
        }
    );
}

#[test]
fn an_expired_entry_is_skipped() {
    let (mut a, _) = two_members();
    let e = Entry {
        expires_at: NOW,
        ..entry(1, THERA, "THE-001", J1, "JJJ-001")
    };
    let before = a.heads();

    a.import_eve_scout(&[e], NOW).unwrap();

    assert_eq!(a.heads(), before);
}
