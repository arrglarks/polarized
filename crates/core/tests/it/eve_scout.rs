//! The EVE-Scout import (spec #131 §2.3–§6, #235, #237, #238): members write the
//! feed entries that touch their map as imported connections, and members
//! importing the same copy concurrently converge.

use std::collections::BTreeSet;
use std::time::Duration;

use polarized_core::{
    ActorId, Connection, ConnectionId, Entry, EntryAction, EntryId, EolStage, HoleSpawns, HoleType,
    HoleTypeInfo, HoleTypes, Homes, Listings, MapDocument, MapId, MapName, MassState,
    PeerSyncState, Repoint, Report, ScanGroup, SigId, Signature, SignatureGroup, SignatureKey,
    Skip, SourceMarkers, SpawnClass, System, SystemClasses, SystemId, TargetClass, Timestamp,
    Wormhole, estimate, eve_scout_actor,
};

use crate::no_data::NoData;

const MAP: MapId = MapId([9; 16]);
/// The systems with an online character in them, while there are none.
static NOBODY: BTreeSet<SystemId> = BTreeSet::new();
const HOME: SystemId = SystemId(31000123);
const J1: SystemId = SystemId(31000200);
const J2: SystemId = SystemId(31000300);
const J3: SystemId = SystemId(31000400);
const THERA: SystemId = SystemId(31000005);
const TURNUR: SystemId = SystemId(30002086);

/// Q063's lifetime in the static data.
const Q063_LIFETIME: Duration = Duration::from_secs(16 * 3600);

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
        lifetime: Q063_LIFETIME,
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

    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, NOW)
        .unwrap();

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
            size: None,
            collapsed: None,
            removed_at: None,
            source: Some("eve-scout/4242".into()),
            source_off_at: None,
            source_eol_at: None,
            markers: SourceMarkers {
                updated_at: Some(t(2_000)),
                in_system: Some(J1),
                in_sig: Some(sig("XYZ-789")),
                wh_type: Some(hole("Q063")),
                exits_outward: Some(true),
            },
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
                size: None,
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

    a.import_eve_scout(&[e], &NOBODY, NOW).unwrap();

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

    let plan = a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();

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
fn entries_touching_only_hidden_chains_or_removed_systems_are_left_out() {
    let (mut a, _) = two_members();
    let hidden = SystemId(31000700);
    let removed = SystemId(31000900);
    a.put_system(&System::new(hidden, t(10))).unwrap();
    a.put_system(&System::new(J2, t(10))).unwrap();
    a.add_connection(hidden, J2, t(10)).unwrap();
    a.put_system(&System::new(removed, t(10))).unwrap();
    a.add_connection(J1, removed, t(10)).unwrap();
    a.mark_system_removed(removed, t(20)).unwrap();
    let before = a.heads();

    // Somebody docked in Turnur, by itself in K-space, anchors nothing.
    let plan = a
        .import_eve_scout(
            &[
                entry(1, THERA, "THE-001", hidden, "JJJ-001"),
                entry(2, TURNUR, "TUR-002", removed, "JJJ-002"),
            ],
            &BTreeSet::from([TURNUR]),
            NOW,
        )
        .unwrap();

    assert_eq!(plan.created().count(), 0);
    assert_eq!(a.heads(), before, "nothing is written");
}

/// A map with neither homes nor pins, nor any system.
fn bare_map() -> MapDocument {
    MapDocument::create(MAP, MapName::new("Bare".into()).unwrap(), actor(1))
}

#[test]
fn a_character_in_thera_brings_in_its_connections_on_a_map_without_homes() {
    let mut a = bare_map();
    let feed = [
        entry(1, THERA, "THE-001", J1, "JJJ-001"),
        entry(2, THERA, "THE-002", J2, "JJJ-002"),
        // It touches only through the second.
        entry(3, TURNUR, "TUR-003", J2, "JJJ-003"),
        entry(4, SystemId(31000500), "FAR-004", J3, "JJJ-004"),
    ];

    let online = BTreeSet::from([THERA]);
    let plan = a.import_eve_scout(&feed, &online, NOW).unwrap();

    assert_eq!(
        plan.actions[3],
        EntryAction::Skip(EntryId(4), Skip::NotTouching)
    );
    let on_map: Vec<_> = a.state().unwrap().connections.into_keys().collect();
    let mut added = [&feed[0], &feed[1], &feed[2]].map(Entry::connection_id);
    added.sort();
    assert_eq!(on_map, added);
}

#[test]
fn members_who_know_of_different_characters_end_up_with_both_sets_of_imports() {
    let mut a = bare_map();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    let mut both = MapDocument::empty(a.id(), actor(3));
    sync(&mut a, &mut both);
    let feed = [
        entry(1, THERA, "THE-001", J1, "JJJ-001"),
        entry(2, TURNUR, "TUR-002", J2, "JJJ-002"),
    ];

    let by_a = a
        .import_eve_scout(&feed, &BTreeSet::from([THERA]), NOW)
        .unwrap();
    let by_b = b
        .import_eve_scout(&feed, &BTreeSet::from([J2]), NOW)
        .unwrap();
    both.import_eve_scout(&feed, &BTreeSet::from([THERA, J2]), NOW)
        .unwrap();
    assert!(by_a.created().eq([feed[0].connection_id()]));
    assert!(by_b.created().eq([feed[1].connection_id()]));
    sync(&mut a, &mut b);

    let merged = a.state().unwrap();
    assert_eq!(merged, b.state().unwrap());
    assert_eq!(merged, both.state().unwrap(), "as if one knew of both");
}

#[test]
fn an_import_stays_on_the_map_when_its_chain_hides() {
    let mut a = bare_map();
    let feed = [entry(1, THERA, "THE-001", J1, "JJJ-001")];
    a.import_eve_scout(&feed, &BTreeSet::from([THERA]), NOW)
        .unwrap();
    let before = a.heads();

    // Nobody is in it any more, and the next copy still lists it.
    a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();
    let mut listings = Listings::default();
    listings.record(NOW, &feed);
    a.retire_eve_scout(&NoHoleTypes, NOW, Some((NOW, &listings)))
        .unwrap();

    assert_eq!(a.heads(), before, "nothing is written");
    assert!(connection(&a, feed[0].connection_id()).is_some());
}

#[test]
fn members_importing_the_same_copy_concurrently_converge_on_one_connection() {
    let (mut a, mut b) = two_members();
    let feed = [
        entry(1, THERA, "THE-001", J1, "JJJ-001"),
        entry(2, THERA, "THE-002", J2, "JJJ-002"),
    ];

    a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();
    b.import_eve_scout(&feed, &NOBODY, NOW).unwrap();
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
    a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();
    assert_eq!(a.heads(), before, "nothing left to write after the merge");
}

#[test]
fn re_importing_the_same_copy_writes_nothing() {
    let (mut a, _) = two_members();
    let feed = [entry(1, THERA, "THE-001", J1, "JJJ-001")];
    a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();
    let before = a.heads();

    let plan = a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();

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
        size: None,
        eol: None,
        mass: None,
    })
    .unwrap();
    a.name_unknown_system(&key(J1, "JJJ-001"), THERA, t(600))
        .unwrap();
    let before = a.heads();

    let plan = a
        .import_eve_scout(&[entry(1, THERA, "THE-001", J1, "JJJ-001")], &NOBODY, NOW)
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
        size: None,
        eol: None,
        mass: None,
    })
    .unwrap();
    a.name_unknown_system(&key(THERA, "THE-001"), J1, t(600))
        .unwrap();
    let before = a.heads();

    a.import_eve_scout(&[entry(1, THERA, "THE-001", J1, "JJJ-001")], &NOBODY, NOW)
        .unwrap();

    assert_eq!(a.heads(), before);
    let c = connection(&a, founded(THERA, "THE-001", J1)).unwrap();
    assert_eq!(c.source, None, "the member's connection stays theirs");
}

#[test]
fn only_the_removal_of_its_own_connection_blocks_an_entry() {
    let (mut a, _) = two_members();
    a.put_system(&System::new(THERA, t(10))).unwrap();
    a.add_connection(HOME, THERA, t(10)).unwrap();
    let feed = [
        entry(1, THERA, "THE-001", J3, "JJJ-001"),
        entry(2, THERA, "THE-002", J2, "JJJ-002"),
    ];
    a.import_eve_scout(&feed[..1], &NOBODY, NOW).unwrap();
    // A member removes the import itself.
    let state = a.state().unwrap();
    let removal = polarized_core::connection_removal(&state, feed[0].connection_id()).unwrap();
    a.remove(&removal, t(3_000)).unwrap();
    // J2 was on the map before, and was removed.
    a.put_system(&System::new(J2, t(10))).unwrap();
    a.mark_system_removed(J2, t(3_000)).unwrap();

    let plan = a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();

    assert_eq!(
        plan.actions[0],
        EntryAction::Skip(EntryId(1), Skip::Removed)
    );
    let state = a.state().unwrap();
    assert_eq!(
        state.connections[&feed[0].connection_id()].removed_at,
        Some(t(3_000))
    );
    assert_eq!(state.connections[&feed[1].connection_id()].removed_at, None);
    assert_eq!(state.systems[&J2].removed_at, None);
}

#[test]
fn a_jump_mapped_pair_merges_with_the_import() {
    let (mut a, _) = two_members();
    a.put_system(&System::new(THERA, t(10))).unwrap();
    let bare = a.add_connection(THERA, J1, t(500)).unwrap();

    a.import_eve_scout(&[entry(1, THERA, "THE-001", J1, "JJJ-001")], &NOBODY, NOW)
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
        size: None,
        eol: None,
        mass: None,
    };
    a.upsert_signature(&pasted).unwrap();

    a.import_eve_scout(&[entry(1, THERA, "THE-001", J1, "JJJ-001")], &NOBODY, NOW)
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

    a.import_eve_scout(&[e], &NOBODY, NOW).unwrap();

    assert_eq!(a.heads(), before);
}

/// Static data that knows no hole type: an estimate comes from an EOL
/// report alone.
struct NoHoleTypes;

impl HoleTypes for NoHoleTypes {
    fn lookup(&self, _: &HoleType) -> Option<HoleTypeInfo> {
        None
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

impl HoleSpawns for NoHoleTypes {
    fn hole_type_codes(&self) -> Vec<HoleType> {
        Vec::new()
    }

    fn spawn_classes(&self, _: &HoleType) -> Option<Vec<SpawnClass>> {
        None
    }

    fn statics_of(&self, _: SystemId) -> Vec<HoleType> {
        Vec::new()
    }
}

impl SystemClasses for NoHoleTypes {
    fn class_of(&self, _: SystemId) -> Option<TargetClass> {
        None
    }
}

/// Entry 7 from Thera into J1, created at 1 000 as a Q063 (16 h), whose
/// natural `expires_at` (with EVE-Scout's 1 h margin) is 61 201 000. A
/// scout's EOL moved it to `expires_at`.
fn scout_eol(expires_at: i64) -> Entry {
    Entry {
        expires_at: t(expires_at),
        ..entry(7, THERA, "ABC-123", J1, "XYZ-789")
    }
}

fn thera_j1() -> ConnectionId {
    founded(THERA, "ABC-123", J1)
}

#[test]
fn a_scout_eol_becomes_one_eol_4h_report_that_expires_at_expires_at() {
    let (mut a, mut b) = two_members();
    let e = scout_eol(55_000_000);

    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, NOW)
        .unwrap();
    b.import_eve_scout(std::slice::from_ref(&e), &NOBODY, NOW)
        .unwrap();

    let eol = connection(&a, thera_j1()).unwrap().eol;
    assert_eq!(
        eol,
        Some(Report {
            value: EolStage::Eol4h,
            at: t(55_000_000 - 4 * 3_600_000),
            by: eve_scout_actor(),
        })
    );
    assert_eq!(connection(&b, thera_j1()).unwrap().eol, eol, "identical");
    let estimate = estimate(&connection(&a, thera_j1()).unwrap(), &NoHoleTypes, NOW).unwrap();
    assert_eq!(estimate.expires_at, t(55_000_000));
    sync(&mut a, &mut b);
    assert_eq!(connection(&a, thera_j1()).unwrap().eol, eol);
    let state = a.state().unwrap();
    for k in [key(THERA, "ABC-123"), key(J1, "XYZ-789")] {
        assert_eq!(state.signatures[&k].eol, None, "not on its signatures");
    }
}

/// The EOL report by EVE-Scout for a scout EOL moving `expires_at` there.
fn by_eve_scout(expires_at: i64) -> Report<EolStage> {
    Report {
        value: EolStage::Eol4h,
        at: t(expires_at - 4 * 3_600_000),
        by: eve_scout_actor(),
    }
}

#[test]
fn a_newer_member_report_is_not_replaced_but_an_older_one_is() {
    let (mut a, _) = two_members();
    a.import_eve_scout(&[entry(7, THERA, "ABC-123", J1, "XYZ-789")], &NOBODY, NOW)
        .unwrap();
    // The scout's report will be dated 40 600 000.
    a.report_eol(thera_j1(), EolStage::Eol1h, t(45_000_000))
        .unwrap();
    let newer = connection(&a, thera_j1()).unwrap().eol;

    a.import_eve_scout(&[scout_eol(55_000_000)], &NOBODY, NOW)
        .unwrap();
    assert_eq!(connection(&a, thera_j1()).unwrap().eol, newer);

    let (mut a, _) = two_members();
    a.import_eve_scout(&[entry(7, THERA, "ABC-123", J1, "XYZ-789")], &NOBODY, NOW)
        .unwrap();
    a.report_eol(thera_j1(), EolStage::Eol4h, t(30_000_000))
        .unwrap();

    a.import_eve_scout(&[scout_eol(55_000_000)], &NOBODY, NOW)
        .unwrap();
    assert_eq!(
        connection(&a, thera_j1()).unwrap().eol,
        Some(by_eve_scout(55_000_000))
    );
}

#[test]
fn a_member_undo_eol_holds_until_the_scout_eol_moves() {
    let (mut a, _) = two_members();
    a.import_eve_scout(&[scout_eol(55_000_000)], &NOBODY, NOW)
        .unwrap();
    a.clear_eol(thera_j1()).unwrap();

    a.import_eve_scout(&[scout_eol(55_000_000)], &NOBODY, NOW)
        .unwrap();
    assert_eq!(connection(&a, thera_j1()).unwrap().eol, None, "undo holds");

    a.import_eve_scout(&[scout_eol(56_000_000)], &NOBODY, NOW)
        .unwrap();
    assert_eq!(
        connection(&a, thera_j1()).unwrap().eol,
        Some(by_eve_scout(56_000_000)),
        "a scout reported EOL again"
    );
}

#[test]
fn an_entry_without_a_scout_eol_writes_no_report() {
    let (mut a, _) = two_members();
    // Created at 1 000 as a Q063: it naturally expires at 61 201 000, and
    // a scout's EOL must move that more than 10 minutes earlier.
    let natural = scout_eol(61_201_000 - 10 * 60_000);

    a.import_eve_scout(std::slice::from_ref(&natural), &NOBODY, NOW)
        .unwrap();
    let before = a.heads();
    a.import_eve_scout(&[natural], &NOBODY, NOW).unwrap();

    let c = connection(&a, thera_j1()).unwrap();
    assert_eq!(c.eol, None);
    assert_eq!(c.source_eol_at, None);
    assert_eq!(a.heads(), before);
}

#[test]
fn re_importing_a_scout_eol_writes_nothing() {
    let (mut a, _) = two_members();
    a.import_eve_scout(&[scout_eol(55_000_000)], &NOBODY, NOW)
        .unwrap();
    let before = a.heads();

    a.import_eve_scout(&[scout_eol(55_000_000)], &NOBODY, NOW)
        .unwrap();

    assert_eq!(a.heads(), before);
}

// ----- Following scouts' edits (spec #131 §6, #238) -----

/// `e` as a scout's later edit leaves it: `updated_at` moved on to `at`.
fn edited(e: &Entry, at: i64) -> Entry {
    Entry {
        updated_at: t(at),
        ..e.clone()
    }
}

/// `e` imported into a fresh map of two members: the importer first.
fn imported(e: &Entry) -> (MapDocument, MapDocument) {
    let (mut a, mut b) = two_members();
    a.import_eve_scout(std::slice::from_ref(e), &NOBODY, NOW)
        .unwrap();
    sync(&mut a, &mut b);
    (a, b)
}

#[test]
fn a_scouts_change_to_the_far_signature_is_applied() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, _) = imported(&e);

    let moved = Entry {
        far_sig: sig("JJJ-999"),
        ..edited(&e, 3_000)
    };
    a.import_eve_scout(&[moved], &NOBODY, NOW).unwrap();

    let state = a.state().unwrap();
    let c = &state.connections[&e.connection_id()];
    assert_eq!(c.wormhole_in(J1).unwrap().sig_id, Some(sig("JJJ-999")));
    assert_eq!(c.source, Some("eve-scout/1".into()));
    assert_eq!(
        state.signatures[&key(J1, "JJJ-999")].group,
        SignatureGroup::Wormhole
    );
    assert!(
        !state.signatures.contains_key(&key(J1, "JJJ-001")),
        "nothing else claims the old far signature"
    );
}

#[test]
fn a_scouts_change_to_the_hole_type_or_direction_is_applied() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, _) = imported(&e);

    let flipped = Entry {
        wh_type: hole("T458"),
        exits_outward: false,
        ..edited(&e, 3_000)
    };
    a.import_eve_scout(&[flipped], &NOBODY, NOW).unwrap();

    let c = connection(&a, e.connection_id()).unwrap();
    assert_eq!(c.wormhole_in(THERA).unwrap().hole_type, Some(hole("K162")));
    assert_eq!(c.wormhole_in(J1).unwrap().hole_type, Some(hole("T458")));
}

#[test]
fn a_members_edit_stands_until_a_scout_changes_that_field_again() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, mut b) = imported(&e);
    let id = e.connection_id();
    // A member corrects the far side, and the J1 signature.
    b.set_hole_type(id, J1, Some(&hole("C247"))).unwrap();
    sync(&mut a, &mut b);

    // A scout edits something else: the far signature.
    let far_sig_moved = Entry {
        far_sig: sig("JJJ-002"),
        ..edited(&e, 3_000)
    };
    a.import_eve_scout(std::slice::from_ref(&far_sig_moved), &NOBODY, NOW)
        .unwrap();
    a.import_eve_scout(&[edited(&far_sig_moved, 4_000)], &NOBODY, NOW)
        .unwrap();
    let c = connection(&a, id).unwrap();
    assert_eq!(c.wormhole_in(J1).unwrap().hole_type, Some(hole("C247")));
    assert_eq!(c.wormhole_in(J1).unwrap().sig_id, Some(sig("JJJ-002")));

    // Then changes the hole type itself.
    let retyped = Entry {
        wh_type: hole("T458"),
        ..edited(&far_sig_moved, 5_000)
    };
    a.import_eve_scout(&[retyped], &NOBODY, NOW).unwrap();
    let c = connection(&a, id).unwrap();
    assert_eq!(c.wormhole_in(THERA).unwrap().hole_type, Some(hole("T458")));
    assert_eq!(c.wormhole_in(J1).unwrap().hole_type, Some(hole("K162")));
}

#[test]
fn a_copy_with_an_older_updated_at_changes_nothing() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let newer = Entry {
        far_sig: sig("JJJ-002"),
        ..edited(&e, 5_000)
    };
    let (mut a, _) = imported(&newer);
    let before = a.heads();

    // A stale CDN copy still lists the scout's first version.
    let plan = a
        .import_eve_scout(&[edited(&e, 3_000)], &NOBODY, NOW)
        .unwrap();

    assert_eq!(a.heads(), before);
    assert_eq!(
        plan.actions,
        vec![EntryAction::Skip(EntryId(1), Skip::Imported)]
    );
}

#[test]
fn a_scout_moving_the_far_system_re_points_the_connection() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, mut b) = imported(&e);
    let moved = Entry {
        far: J2,
        far_sig: sig("JJJ-002"),
        ..edited(&e, 3_000)
    };

    // Both members follow the move concurrently.
    a.import_eve_scout(std::slice::from_ref(&moved), &NOBODY, NOW)
        .unwrap();
    b.import_eve_scout(std::slice::from_ref(&moved), &NOBODY, NOW)
        .unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    assert_eq!(state, b.state().unwrap());
    let new = &state.connections[&founded(THERA, "THE-001", J2)];
    assert_eq!(new.removed_at, None);
    assert_eq!(new.source, Some("eve-scout/1".into()));
    assert_eq!(new.first_seen, t(1_000));
    assert_eq!(new.wormhole_in(THERA).unwrap().sig_id, Some(sig("THE-001")));
    assert_eq!(new.wormhole_in(J2).unwrap().sig_id, Some(sig("JJJ-002")));
    assert_eq!(new.wormhole_in(J2).unwrap().hole_type, Some(hole("K162")));
    assert_eq!(new.markers.in_system, Some(J2));
    assert_eq!(
        state.connections[&e.connection_id()].removed_at,
        Some(t(3_000)),
        "the old hole goes, as a re-point removes it"
    );
    assert_eq!(state.systems[&J1].removed_at, None, "J1 is in the chain");
    assert_eq!(state.systems[&J2].removed_at, None);
    let before = a.heads();
    a.import_eve_scout(&[moved], &NOBODY, NOW).unwrap();
    assert_eq!(a.heads(), before, "nothing left to follow");
}

/// D37 of #745.
#[test]
fn a_scout_moving_the_far_system_takes_the_old_ends_signature_unless_it_is_used() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let moved = Entry {
        far: J2,
        far_sig: sig("JJJ-002"),
        ..edited(&e, 3_000)
    };
    let another = entry(2, THERA, "THE-002", J1, "JJJ-001");
    let following = |a: &mut MapDocument, feed: &[Entry]| -> Vec<SignatureKey> {
        a.import_eve_scout(feed, &NOBODY, NOW).unwrap();
        a.state().unwrap().signatures.keys().copied().collect()
    };

    let (mut a, _) = imported(&e);
    let left = following(&mut a, std::slice::from_ref(&moved));
    assert_eq!(left, [moved.hub_key(), moved.far_key()]);

    let (mut a, _) = imported(&e);
    a.set_signature_size(&e.far_key(), Some(polarized_core::Size::M))
        .unwrap();
    let left = following(&mut a, std::slice::from_ref(&moved));
    assert_eq!(
        left,
        [moved.hub_key(), e.far_key(), moved.far_key()],
        "edited"
    );

    // The same copy lists another hole with that signature, imported once the
    // moved one has given it up.
    let (mut a, _) = imported(&e);
    let feed = [moved.clone(), another.clone()];
    following(&mut a, &feed);
    let left = following(&mut a, &feed);
    assert_eq!(
        left,
        [
            moved.hub_key(),
            another.hub_key(),
            another.far_key(),
            moved.far_key()
        ]
    );
}

/// D12 and D37 of #745.
#[test]
fn a_scout_moving_the_far_system_leaves_what_lies_beyond_the_old_hole() {
    let e = entry(1, THERA, "THE-001", J2, "JJJ-001");
    let (mut a, _) = two_members();
    let in_thera = BTreeSet::from([THERA]);
    a.import_eve_scout(std::slice::from_ref(&e), &in_thera, NOW)
        .unwrap();
    // A member maps on from J2, which only the import connects.
    a.add_system(J3, t(2_500)).unwrap();
    let beyond = a.add_connection(J2, J3, t(2_500)).unwrap();
    let moved = Entry {
        far: J1,
        far_sig: sig("JJJ-002"),
        ..edited(&e, 3_000)
    };

    a.import_eve_scout(std::slice::from_ref(&moved), &in_thera, NOW)
        .unwrap();

    let state = a.state().unwrap();
    let removed: Vec<_> = (state.connections.values())
        .filter(|c| c.removed_at.is_some())
        .map(|c| c.id)
        .collect();
    assert_eq!(removed, [e.connection_id()]);
    assert!(state.connections.contains_key(&moved.connection_id()));
    assert!(state.connections.contains_key(&beyond));
    assert!(state.systems.values().all(|s| s.removed_at.is_none()));
}

#[test]
fn a_scout_moving_the_far_system_to_a_removed_one_re_points_the_connection() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, _) = imported(&e);
    a.put_system(&System::new(J2, t(10))).unwrap();
    a.mark_system_removed(J2, t(2_500)).unwrap();
    let moved = Entry {
        far: J2,
        far_sig: sig("JJJ-002"),
        ..edited(&e, 3_000)
    };

    a.import_eve_scout(std::slice::from_ref(&moved), &NOBODY, NOW)
        .unwrap();

    let state = a.state().unwrap();
    let new = &state.connections[&founded(THERA, "THE-001", J2)];
    assert_eq!(new.removed_at, None);
    assert_eq!(new.source, Some("eve-scout/1".into()));
    assert_eq!(state.systems[&J2].removed_at, None);
    assert_eq!(
        state.connections[&e.connection_id()].removed_at,
        Some(t(3_000))
    );
}

#[test]
fn a_collapsed_import_is_frozen() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, _) = imported(&e);
    a.mark_collapsed(e.connection_id(), t(2_500)).unwrap();
    let before = a.heads();

    let plan = a
        .import_eve_scout(
            &[Entry {
                far: J2,
                ..edited(&e, 3_000)
            }],
            &NOBODY,
            NOW,
        )
        .unwrap();
    a.import_eve_scout(
        &[Entry {
            far_sig: sig("JJJ-002"),
            ..edited(&e, 3_000)
        }],
        &NOBODY,
        NOW,
    )
    .unwrap();

    assert_eq!(
        plan.actions,
        vec![EntryAction::Skip(EntryId(1), Skip::Collapsed)]
    );
    assert_eq!(a.heads(), before, "no follow-up and no re-point");
}

#[test]
fn after_a_members_re_point_the_entry_is_skipped() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, _) = imported(&e);
    a.put_system(&System::new(J2, t(10))).unwrap();
    a.repoint_founding(
        &key(THERA, "THE-001"),
        Repoint::To {
            target: J2,
            onto: None,
        },
        t(2_500),
        &NoData,
    )
    .unwrap()
    .unwrap();
    let mine = founded(THERA, "THE-001", J2);
    assert_eq!(connection(&a, mine).unwrap().source, None);
    let before = a.heads();

    let plan = a
        .import_eve_scout(
            &[Entry {
                far_sig: sig("JJJ-002"),
                ..edited(&e, 3_000)
            }],
            &NOBODY,
            NOW,
        )
        .unwrap();

    assert_eq!(
        plan.actions,
        vec![EntryAction::Skip(EntryId(1), Skip::ClaimedElsewhere(mine))]
    );
    assert_eq!(a.heads(), before);
}

#[test]
fn undoing_a_members_re_point_resumes_following() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, _) = imported(&e);
    a.put_system(&System::new(J2, t(10))).unwrap();
    let repointed = a
        .repoint_founding(
            &key(THERA, "THE-001"),
            Repoint::To {
                target: J2,
                onto: None,
            },
            t(2_500),
            &NoData,
        )
        .unwrap()
        .unwrap();

    a.undo_removal(&repointed).unwrap();
    a.import_eve_scout(
        &[Entry {
            far_sig: sig("JJJ-002"),
            ..edited(&e, 3_000)
        }],
        &NOBODY,
        NOW,
    )
    .unwrap();

    let c = connection(&a, e.connection_id()).unwrap();
    assert_eq!(c.removed_at, None);
    assert_eq!(c.source, Some("eve-scout/1".into()));
    assert_eq!(c.wormhole_in(J1).unwrap().sig_id, Some(sig("JJJ-002")));
}

#[test]
fn a_member_adding_a_removed_import_again_makes_it_their_own() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, _) = imported(&e);
    let id = e.connection_id();
    a.mark_connection_removed(id, t(2_500)).unwrap();

    a.add_connection_by_id(id, t(2_600)).unwrap();

    let c = connection(&a, id).unwrap();
    assert_eq!(c.source, None);
    assert_eq!(c.markers, SourceMarkers::default());
    let before = a.heads();
    let plan = a
        .import_eve_scout(&[edited(&e, 3_000)], &NOBODY, NOW)
        .unwrap();
    assert_eq!(
        plan.actions,
        vec![EntryAction::Skip(EntryId(1), Skip::ClaimedElsewhere(id))]
    );
    assert_eq!(a.heads(), before);
}

#[test]
fn editing_an_import_keeps_it_imported() {
    let e = entry(1, THERA, "THE-001", J1, "JJJ-001");
    let (mut a, _) = imported(&e);
    let id = e.connection_id();

    a.set_hole_type(id, J1, Some(&hole("C247"))).unwrap();
    a.set_first_seen(id, t(900)).unwrap();
    a.report_eol(id, EolStage::Eol4h, t(2_100)).unwrap();
    a.clear_eol(id).unwrap();
    a.report_mass(id, MassState::Reduced, t(2_200)).unwrap();
    a.unclaim_signature(id, J1).unwrap();

    let c = connection(&a, id).unwrap();
    assert_eq!(c.source, Some("eve-scout/1".into()));
    assert_eq!(c.markers.updated_at, Some(t(2_000)));
}

#[test]
fn a_collapsed_import_gets_no_scout_eol() {
    let (mut a, _) = two_members();
    a.import_eve_scout(&[scout_eol(100_000_000)], &NOBODY, NOW)
        .unwrap();
    a.mark_collapsed(thera_j1(), t(2_500)).unwrap();
    let before = a.heads();

    let plan = a
        .import_eve_scout(&[edited(&scout_eol(55_000_000), 3_000)], &NOBODY, NOW)
        .unwrap();

    assert_eq!(
        plan.actions,
        vec![EntryAction::Skip(EntryId(7), Skip::Collapsed)]
    );
    assert_eq!(a.heads(), before);
}

#[test]
fn a_scouts_edit_and_eol_in_one_copy_are_both_applied() {
    let (mut a, _) = two_members();
    a.import_eve_scout(&[scout_eol(100_000_000)], &NOBODY, NOW)
        .unwrap();

    a.import_eve_scout(
        &[Entry {
            far_sig: sig("XYZ-999"),
            ..edited(&scout_eol(55_000_000), 3_000)
        }],
        &NOBODY,
        NOW,
    )
    .unwrap();

    let c = connection(&a, thera_j1()).unwrap();
    assert_eq!(c.wormhole_in(J1).unwrap().sig_id, Some(sig("XYZ-999")));
    assert_eq!(c.eol, Some(by_eve_scout(55_000_000)));
}
