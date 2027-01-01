//! Bringing imports back (spec #131 §8, #239; D40 of #745): only a re-listing
//! under a greater `id` adds a removed import again, and it is adopted by one
//! on the map. A removed hub or far system is added again and loses its stale
//! signatures (#658), and members holding different stale copies converge.

use std::collections::BTreeSet;
use std::time::Duration;

use polarized_core::cascade::{connection_removal, is_on_map};
use polarized_core::{
    ActorId, ConnectionId, Entry, EntryAction, EntryId, HoleType, HoleTypeInfo, HoleTypes, Homes,
    Listings, MapDocument, MapId, MapName, MassState, PeerSyncState, ScanGroup, SigId, Signature,
    SignatureGroup, SignatureKey, Size, Skip, SourceMarkers, System, SystemId, Timestamp,
};

const MAP: MapId = MapId([9; 16]);
/// The systems with an online character in them, while there are none.
static NOBODY: BTreeSet<SystemId> = BTreeSet::new();
const HOME: SystemId = SystemId(31000123);
const J1: SystemId = SystemId(31000200);
const J2: SystemId = SystemId(31000300);
const J3: SystemId = SystemId(31000400);
const THERA: SystemId = SystemId(31000005);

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

fn key(system: SystemId, id: &str) -> SignatureKey {
    SignatureKey {
        system_id: system,
        sig_id: sig(id),
    }
}

/// Entry `id` from Thera's `hub_sig` to `far`'s `far_sig`: a Q063 on
/// Thera's side, created at 1 000 and expiring well after [`NOW`].
fn entry(id: u64, hub_sig: &str, far: SystemId, far_sig: &str) -> Entry {
    Entry {
        id: EntryId(id),
        hub: THERA,
        hub_sig: sig(hub_sig),
        far,
        far_sig: sig(far_sig),
        wh_type: HoleType::parse("Q063").unwrap(),
        exits_outward: true,
        created_at: t(1_000),
        updated_at: t(2_000),
        expires_at: t(100_000_000),
        lifetime: Duration::from_secs(16 * 3600),
    }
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

/// A map whose home HOME has an open hole into J1, with `entries`
/// imported.
fn imported(entries: &[Entry]) -> MapDocument {
    let mut a = MapDocument::create(MAP, MapName::new("Chain".into()).unwrap(), actor(1));
    a.put_system(&System::new(HOME, t(10))).unwrap();
    a.set_homes(&Homes::new(HOME)).unwrap();
    a.put_system(&System::new(J1, t(10))).unwrap();
    a.add_connection(HOME, J1, t(10)).unwrap();
    a.import_eve_scout(entries, &NOBODY, NOW).unwrap();
    a
}

/// A member's removal of connection `start` at `at`, as the Connection
/// panel's Remove writes it.
fn remove(doc: &mut MapDocument, start: ConnectionId, at: Timestamp) {
    let state = doc.state().unwrap();
    let removal = connection_removal(&state, start).unwrap();
    doc.remove(&removal, at).unwrap();
}

/// Marks everything on the map but the systems `stay` and what joins them, as
/// earlier versions did when a member removed the connection that led there.
fn remove_as_before(doc: &mut MapDocument, stay: &[SystemId], at: Timestamp) {
    let state = doc.state().unwrap();
    let stays = |system: &SystemId| stay.contains(system);
    for c in state.connections.values().filter(|c| is_on_map(&state, c)) {
        if !(stays(&c.id.low()) && stays(&c.id.high())) {
            doc.mark_connection_removed(c.id, at).unwrap();
        }
    }
    let on_map = state.systems.values().filter(|s| s.removed_at.is_none());
    for system in on_map.map(|s| s.id).filter(|id| !stays(id)) {
        doc.mark_system_removed(system, at).unwrap();
    }
}

/// A member jumping HOME → J1 again after the way in was removed.
fn jump_back_in(doc: &mut MapDocument, at: Timestamp) {
    doc.add_system(J1, at).unwrap();
    doc.add_connection(HOME, J1, at).unwrap();
}

/// The Thera fan: an import into J1 (the chain) and one into J2, a dead
/// end only Thera reaches.
fn fan() -> [Entry; 2] {
    [
        entry(1, "THE-001", J1, "JJJ-001"),
        entry(2, "THE-002", J2, "JJJ-002"),
    ]
}

fn removed_at(doc: &MapDocument, id: ConnectionId) -> Option<Timestamp> {
    doc.state().unwrap().connections[&id].removed_at
}

fn system_removed_at(doc: &MapDocument, id: SystemId) -> Option<Timestamp> {
    doc.state().unwrap().systems[&id].removed_at
}

#[test]
fn imports_an_earlier_version_took_along_stay_away_until_listed_again() {
    let feed = fan();
    let mut a = imported(&feed);
    remove_as_before(&mut a, &[HOME], t(3_000));
    jump_back_in(&mut a, t(4_000));

    let plan = a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();

    let stays = |e: &Entry| EntryAction::Skip(e.id, Skip::Removed);
    assert_eq!(plan.actions, feed.each_ref().map(stays));
    assert_eq!(system_removed_at(&a, THERA), Some(t(3_000)));

    let again = [relisted(&feed[0], 7), relisted(&feed[1], 8)];
    a.import_eve_scout(&again, &NOBODY, NOW).unwrap();

    let state = a.state().unwrap();
    for system in [THERA, J2] {
        assert_eq!(state.systems[&system].removed_at, None, "{system}");
    }
    for e in &again {
        let c = &state.connections[&e.connection_id()];
        assert_eq!(c.removed_at, None, "{}", e.id);
        assert_eq!(c.source, Some(format!("eve-scout/{}", e.id)));
        assert_eq!(c.first_seen, e.created_at);
        assert_eq!(c.wormhole_in(e.far).unwrap().sig_id, Some(e.far_sig));
        assert_eq!(c.wormhole_in(THERA).unwrap().sig_id, Some(e.hub_sig));
        assert_eq!(c.markers.updated_at, Some(e.updated_at));
    }
    // Brought back once: the next pass writes nothing.
    let before = a.heads();
    a.import_eve_scout(&again, &NOBODY, NOW).unwrap();
    assert_eq!(a.heads(), before);
}

#[test]
fn an_import_a_member_removed_or_one_retired_does_not_come_back() {
    let into_j3 = entry(3, "THE-003", J3, "JJJ-003");
    let [into_j1, into_j2] = fan();
    let feed = [into_j1, into_j2, into_j3];
    let mut a = imported(&feed);
    // A member removes the import into J2, and the one into J3 is retired:
    // its entry left a newer copy.
    remove(&mut a, feed[1].connection_id(), t(2_500));
    let mut listings = Listings::default();
    listings.record(t(2_550), &feed);
    listings.record(t(2_600), &feed[..2]);
    a.retire_eve_scout(&NoHoles, t(2_600), Some((t(2_600), &listings)))
        .unwrap();
    assert_eq!(removed_at(&a, feed[2].connection_id()), Some(t(2_600)));

    let plan = a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();

    assert_eq!(
        plan.actions,
        [
            EntryAction::Skip(EntryId(1), Skip::Imported),
            EntryAction::Skip(EntryId(2), Skip::Removed),
            EntryAction::Skip(EntryId(3), Skip::Removed),
        ]
    );
    assert_eq!(removed_at(&a, feed[1].connection_id()), Some(t(2_500)));
    assert_eq!(removed_at(&a, feed[2].connection_id()), Some(t(2_600)));
}

/// What versions before #745 wrote on an import removed by itself.
#[test]
fn a_dismissal_an_earlier_version_wrote_changes_nothing() {
    use automerge::transaction::Transactable;
    use automerge::{AutoCommit, ROOT, ReadDoc};
    let [e, _] = fan();
    let id = e.connection_id();
    let mut a = imported(std::slice::from_ref(&e));
    remove(&mut a, id, t(3_000));
    let as_removed = a.state().unwrap();
    let mut raw = AutoCommit::load(&a.save_incremental()).unwrap();
    let (_, connections) = raw.get(ROOT, "connections").unwrap().unwrap();
    raw.put(&connections, format!("{id}/source_dismissed_at"), 3_000_i64)
        .unwrap();

    a.load_incremental(&raw.save_incremental()).unwrap();
    assert_eq!(a.state().unwrap(), as_removed);
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    assert_eq!(b.state().unwrap(), as_removed);

    let before = b.heads();
    b.import_eve_scout(std::slice::from_ref(&e), &NOBODY, NOW)
        .unwrap();
    assert_eq!(b.heads(), before, "the same `id`");
    b.import_eve_scout(&[relisted(&e, 7)], &NOBODY, NOW)
        .unwrap();
    assert_eq!(removed_at(&b, id), None);
}

/// Static data that knows no hole type: nothing expires by the clock.
struct NoHoles;

impl HoleTypes for NoHoles {
    fn lookup(&self, _: &HoleType) -> Option<HoleTypeInfo> {
        None
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

/// `e` re-listed by a scout under `id`, created and updated later.
fn relisted(e: &Entry, id: u64) -> Entry {
    Entry {
        id: EntryId(id),
        created_at: t(5_000),
        updated_at: t(5_000),
        ..e.clone()
    }
}

#[test]
fn an_import_on_the_map_adopts_a_relisting_under_a_greater_id() {
    let [e, _] = fan();
    let mut a = imported(std::slice::from_ref(&e));
    let id = e.connection_id();

    let plan = a
        .import_eve_scout(&[relisted(&e, 7)], &NOBODY, NOW)
        .unwrap();

    assert!(matches!(plan.actions[..], [EntryAction::Adopt(..)]));
    let c = &a.state().unwrap().connections[&id];
    assert_eq!(c.source, Some("eve-scout/7".into()));
    assert_eq!(c.first_seen, t(1_000), "adopting doesn't make a new hole");
    assert_eq!(c.markers.updated_at, Some(t(5_000)));
    let before = a.heads();
    a.import_eve_scout(&[relisted(&e, 7)], &NOBODY, NOW)
        .unwrap();
    assert_eq!(a.heads(), before);
}

#[test]
fn a_smaller_id_changes_nothing() {
    let [e, _] = fan();
    let mut a = imported(&[relisted(&e, 7)]);
    let before = a.heads();

    let plan = a
        .import_eve_scout(std::slice::from_ref(&e), &NOBODY, NOW)
        .unwrap();

    assert_eq!(
        plan.actions,
        [EntryAction::Skip(EntryId(1), Skip::Relisted)]
    );
    assert_eq!(a.heads(), before);
}

#[test]
fn a_removed_import_is_added_again_under_a_greater_id_as_a_new_hole() {
    let [e, _] = fan();
    let mut a = imported(std::slice::from_ref(&e));
    let id = e.connection_id();
    a.report_mass(id, MassState::Critical, t(2_200)).unwrap();
    remove(&mut a, id, t(3_000));
    let before = a.heads();
    // The same `id` leaves it removed.
    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, NOW)
        .unwrap();
    assert_eq!(a.heads(), before);

    a.import_eve_scout(&[relisted(&e, 7)], &NOBODY, NOW)
        .unwrap();

    let state = a.state().unwrap();
    let c = &state.connections[&id];
    assert_eq!(c.removed_at, None);
    assert_eq!(c.source, Some("eve-scout/7".into()));
    assert_eq!(c.first_seen, t(5_000));
    assert_eq!(c.mass, None, "reports cleared");
    assert_eq!(
        c.markers,
        SourceMarkers {
            updated_at: Some(t(5_000)),
            in_system: Some(J1),
            in_sig: Some(sig("JJJ-001")),
            wh_type: Some(HoleType::parse("Q063").unwrap()),
            exits_outward: Some(true),
        }
    );
    assert_eq!(state.systems[&THERA].removed_at, None);
}

#[test]
fn a_relisting_comes_back_whatever_removed_its_far_system() {
    let feed = fan();
    let into_j2 = feed[1].connection_id();
    let mut a = imported(&feed);
    remove(&mut a, into_j2, t(3_000));
    a.mark_system_removed(J2, t(3_500)).unwrap();

    a.import_eve_scout(&[feed[0].clone(), relisted(&feed[1], 7)], &NOBODY, NOW)
        .unwrap();

    assert_eq!(removed_at(&a, into_j2), None);
    assert_eq!(system_removed_at(&a, J2), None);
}

/// A signature in Thera as the import writes a new one: a Cosmic
/// Signature in group Wormhole, signal 100, no name.
fn as_imported(sig_id: &str) -> Signature {
    as_imported_in(THERA, sig_id)
}

/// The same in `system`.
fn as_imported_in(system: SystemId, sig_id: &str) -> Signature {
    Signature {
        system_id: system,
        sig_id: sig(sig_id),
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
}

#[test]
fn a_far_side_touch_adds_a_removed_hub_again_and_cleans_its_stale_signatures() {
    let mut a = imported(&[]);
    // A member's own hole J1–Thera, whose Thera side is THE-100.
    a.add_system(THERA, t(10)).unwrap();
    let mine = a.add_connection(J1, THERA, t(10)).unwrap();
    a.upsert_signature(&as_imported("THE-100")).unwrap();
    a.force_wormhole(
        mine,
        THERA,
        &polarized_core::Wormhole {
            sig_id: Some(sig("THE-100")),
            hole_type: None,
        },
    )
    .unwrap();
    // A signature a member pasted, which nothing claims.
    a.upsert_signature(&Signature {
        name: Some("Unstable Wormhole".into()),
        ..as_imported("THE-777")
    })
    .unwrap();
    // Imports through Thera into J2 and J3; a member pasted over the
    // Thera side of the one into J2.
    let into_j2 = entry(8, "THE-008", J2, "JJJ-008");
    let into_j3 = entry(9, "THE-009", J3, "JJJ-009");
    a.import_eve_scout(&[into_j2.clone(), into_j3.clone()], &NOBODY, NOW)
        .unwrap();
    a.upsert_signature(&Signature {
        name: Some("Unstable Wormhole".into()),
        updated_at: t(2_500),
        ..as_imported("THE-008")
    })
    .unwrap();
    // The member's removal of their hole into Thera took Thera and everything
    // beyond it. Entries 8 and 9 then leave the feed.
    remove_as_before(&mut a, &[HOME, J1], t(3_000));
    assert_eq!(system_removed_at(&a, THERA), Some(t(3_000)));

    // A new entry into J1 touches from the far side, and brings in one
    // from Thera into J4 and one into J3, which the removal took too.
    let into_j1 = entry(5, "THE-005", J1, "JJJ-005");
    let into_j4 = entry(6, "THE-006", SystemId(31000500), "JJJ-006");
    let into_j3 = entry(7, "THE-007", J3, "JJJ-007");
    let feed = [into_j1, into_j4, into_j3];
    a.import_eve_scout(&feed, &NOBODY, NOW).unwrap();

    let state = a.state().unwrap();
    assert_eq!(state.systems[&THERA].removed_at, None);
    for e in &feed {
        assert_eq!(state.connections[&e.connection_id()].removed_at, None);
        assert_eq!(state.systems[&e.far].removed_at, None);
    }
    let in_thera = |id: &str| state.signatures.contains_key(&key(THERA, id));
    assert!(!in_thera("THE-009"), "only a removed import claimed it");
    assert!(in_thera("THE-008"), "a member pasted it");
    assert!(in_thera("THE-777"), "a member pasted it");
    assert!(in_thera("THE-100"), "a member's connection claims it");
    assert!(in_thera("THE-005") && in_thera("THE-006"));
}

#[test]
fn members_holding_different_stale_copies_converge_without_flapping() {
    let [into_j1, into_j2] = fan();
    let mut a = imported(&[into_j1.clone(), into_j2.clone()]);
    remove(&mut a, into_j1.connection_id(), t(3_000));
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    // A holds an old copy; B a newer one, where a scout re-listed the hole
    // into J1 and moved the far signature of the one into J2.
    let old = [into_j1.clone(), into_j2.clone()];
    let newer = [
        relisted(&into_j1, 7),
        Entry {
            far_sig: sig("JJJ-022"),
            updated_at: t(6_000),
            ..into_j2.clone()
        },
    ];

    let mut rounds = Vec::new();
    for _ in 0..4 {
        a.import_eve_scout(&old, &NOBODY, NOW).unwrap();
        b.import_eve_scout(&newer, &NOBODY, NOW).unwrap();
        sync(&mut a, &mut b);
        assert_eq!(a.state().unwrap(), b.state().unwrap());
        rounds.push(a.heads());
    }

    assert_eq!(rounds[2], rounds[3], "nothing more to write");
    let state = a.state().unwrap();
    let j1 = &state.connections[&into_j1.connection_id()];
    assert_eq!(j1.removed_at, None);
    assert_eq!(j1.source, Some("eve-scout/7".into()));
    let j2 = &state.connections[&into_j2.connection_id()];
    assert_eq!(j2.removed_at, None);
    assert_eq!(j2.wormhole_in(J2).unwrap().sig_id, Some(sig("JJJ-022")));
}

#[test]
fn while_the_import_is_off_nothing_comes_back() {
    let [into_j1, into_j2] = fan();
    let mut a = imported(&[into_j1.clone(), into_j2.clone()]);
    // Both imports and Thera went with the way in.
    remove_as_before(&mut a, &[HOME], t(3_000));
    a.set_eve_scout_import(false, t(3_500)).unwrap();
    jump_back_in(&mut a, t(4_000));
    let before = a.heads();

    // An entry already imported, a re-listing of the other, and a new entry
    // whose far side touches and would add Thera again.
    let plan = a
        .import_eve_scout(
            &[
                into_j1.clone(),
                relisted(&into_j2, 7),
                entry(5, "THE-005", J1, "JJJ-005"),
            ],
            &NOBODY,
            NOW,
        )
        .unwrap();

    assert!(
        plan.actions
            .iter()
            .all(|a| matches!(a, EntryAction::Skip(_, Skip::Off)))
    );
    assert!(plan.stale_signatures.is_empty());
    assert_eq!(a.heads(), before);
    assert_eq!(system_removed_at(&a, THERA), Some(t(3_000)));
}

/// A map whose home reaches Thera, after a removal took J2 and two imports
/// from Thera into it. A member had pasted over the J2 side of the second,
/// and pasted a signature in J2 that nothing claims.
fn j2_with_old_signatures() -> MapDocument {
    let mut a = imported(&[]);
    a.add_system(THERA, t(10)).unwrap();
    a.add_connection(HOME, THERA, t(10)).unwrap();
    let old = [
        entry(1, "THE-001", J2, "JJJ-001"),
        entry(2, "THE-002", J2, "JJJ-002"),
    ];
    a.import_eve_scout(&old, &NOBODY, NOW).unwrap();
    a.upsert_signature(&Signature {
        name: Some("Unstable Wormhole".into()),
        updated_at: t(2_500),
        ..as_imported_in(J2, "JJJ-002")
    })
    .unwrap();
    a.upsert_signature(&Signature {
        name: Some("Unstable Wormhole".into()),
        ..as_imported_in(J2, "JJJ-777")
    })
    .unwrap();
    remove_as_before(&mut a, &[HOME], t(3_000));
    assert_eq!(system_removed_at(&a, J2), Some(t(3_000)));
    a.add_system(THERA, t(4_000)).unwrap();
    a.add_connection(HOME, THERA, t(4_000)).unwrap();
    assert_eq!(signatures_in(&a, J2), ["JJJ-001", "JJJ-002", "JJJ-777"]);
    a
}

fn signatures_in(doc: &MapDocument, system: SystemId) -> Vec<String> {
    let state = doc.state().unwrap();
    let keys = state.signatures.keys().filter(|k| k.system_id == system);
    keys.map(|k| k.sig_id.to_string()).collect()
}

#[test]
fn a_far_system_added_again_loses_its_stale_signatures() {
    let mut a = j2_with_old_signatures();

    a.import_eve_scout(&[entry(3, "THE-003", J2, "JJJ-003")], &NOBODY, NOW)
        .unwrap();

    assert_eq!(system_removed_at(&a, J2), None);
    assert_eq!(signatures_in(&a, J2), ["JJJ-002", "JJJ-003", "JJJ-777"]);
}

#[test]
fn a_far_system_a_re_point_adds_again_loses_its_stale_signatures() {
    let mut a = j2_with_old_signatures();
    let e = entry(3, "THE-003", J3, "JJJ-003");
    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, NOW)
        .unwrap();

    let moved = Entry {
        far: J2,
        updated_at: t(4_000),
        ..e
    };
    a.import_eve_scout(&[moved], &NOBODY, NOW).unwrap();

    assert_eq!(system_removed_at(&a, J2), None);
    assert_eq!(signatures_in(&a, J2), ["JJJ-002", "JJJ-003", "JJJ-777"]);
}

#[test]
fn imports_restored_beside_a_new_one_keep_their_signatures() {
    let feed = fan();
    let mut a = imported(&feed);
    a.set_eve_scout_import(false, t(3_000)).unwrap();
    a.set_eve_scout_import(true, t(4_000)).unwrap();

    // A new hole into J2 was listed meanwhile.
    let [into_j1, into_j2] = feed;
    let new = entry(3, "THE-003", J2, "JJJ-003");
    a.import_eve_scout(&[into_j1, into_j2, new], &NOBODY, NOW)
        .unwrap();

    assert_eq!(signatures_in(&a, THERA), ["THE-001", "THE-002", "THE-003"]);
    assert_eq!(signatures_in(&a, J2), ["JJJ-002", "JJJ-003"]);
}

#[test]
fn members_adding_a_far_system_again_concurrently_converge() {
    let mut a = j2_with_old_signatures();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    let new = entry(3, "THE-003", J2, "JJJ-003");

    a.import_eve_scout(std::slice::from_ref(&new), &NOBODY, NOW)
        .unwrap();
    b.import_eve_scout(std::slice::from_ref(&new), &NOBODY, NOW)
        .unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    assert_eq!(state, b.state().unwrap());
    assert_eq!(state.systems[&J2].removed_at, None);
    let shown = |c: &&polarized_core::Connection| c.removed_at.is_none();
    let into_j2 = state.connections.values().filter(shown);
    let into_j2 = into_j2.filter(|c| c.other_end(J2).is_some());
    assert_eq!(
        into_j2.map(|c| c.id).collect::<Vec<_>>(),
        [new.connection_id()]
    );
    let before = a.heads();
    a.import_eve_scout(std::slice::from_ref(&new), &NOBODY, NOW)
        .unwrap();
    assert_eq!(a.heads(), before);
}

#[test]
fn a_far_system_added_again_keeps_a_signature_whose_size_a_member_set() {
    let mut a = j2_with_old_signatures();
    a.set_signature_size(&key(J2, "JJJ-001"), Some(Size::M))
        .unwrap();

    a.import_eve_scout(&[entry(3, "THE-003", J2, "JJJ-003")], &NOBODY, NOW)
        .unwrap();

    assert!(signatures_in(&a, J2).contains(&"JJJ-001".to_string()));
}
