//! A live import off the map only because an end is removed (#660): a member
//! with an app from before #745 removed that end without this import on view,
//! and it merged later. The import adds the end again, and leaves everything
//! else on the connection as it was.

use std::collections::BTreeSet;
use std::time::Duration;

use polarized_core::cascade::{connection_removal, is_on_map};

use crate::no_data::NoData;
use polarized_core::{
    ActorId, Connection, ConnectionId, Entry, EntryAction, EntryId, EolStage, HoleType,
    HoleTypeInfo, HoleTypes, Homes, MapDocument, MapId, MapName, MassState, PeerSyncState, Repoint,
    SigId, Signature, Skip, System, SystemId, Timestamp, claimed_by, eve_scout_actor,
    plan_retirement,
};

const MAP: MapId = MapId([9; 16]);
/// The systems with an online character in them, while there are none.
static NOBODY: BTreeSet<SystemId> = BTreeSet::new();
const HOME: SystemId = SystemId(31000123);
const X: SystemId = SystemId(31000300);
const Y: SystemId = SystemId(31000400);
const THERA: SystemId = SystemId(31000005);

const HOUR: i64 = 3_600_000;

/// When the map's clock expires the old import.
const EXPIRES: Timestamp = Timestamp(1_000 + 16 * HOUR);

/// After the old import expired, with the new one live.
const NOW: Timestamp = Timestamp(18 * HOUR);

/// Fixture static data: a Q063 lives 16 h, a K162 24 h.
struct Holes;

impl HoleTypes for Holes {
    fn lookup(&self, hole_type: &HoleType) -> Option<HoleTypeInfo> {
        let hours = match hole_type.as_str() {
            "Q063" => 16,
            "K162" => 24,
            _ => return None,
        };
        Some(HoleTypeInfo {
            lifetime: Duration::from_secs(hours * 3600),
            max_mass_kg: 500_000_000,
            max_jump_mass_kg: 62_000_000,
            target: None,
        })
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

fn t(millis: i64) -> Timestamp {
    Timestamp(millis)
}

fn actor(byte: u8) -> ActorId {
    ActorId(vec![byte; 16])
}

fn sig(id: &str) -> SigId {
    SigId::parse(id).unwrap()
}

/// Entry `id` from Thera's `hub_sig` to X's `far_sig`: a Q063 on Thera's
/// side, created at `created`, that the feed lists for 17 h.
fn entry(id: u64, hub_sig: &str, far_sig: &str, created: Timestamp) -> Entry {
    Entry {
        id: EntryId(id),
        hub: THERA,
        hub_sig: sig(hub_sig),
        far: X,
        far_sig: sig(far_sig),
        wh_type: HoleType::parse("Q063").unwrap(),
        exits_outward: true,
        created_at: created,
        updated_at: created,
        expires_at: t(created.0 + 17 * HOUR),
        lifetime: Duration::from_secs(16 * 3600),
    }
}

/// The import that expires at [`EXPIRES`].
fn old() -> Entry {
    entry(1, "THE-001", "XXX-001", t(1_000))
}

/// The hole scouted since, between the same systems.
fn new() -> Entry {
    entry(2, "THE-002", "XXX-002", t(15 * HOUR))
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

/// Two members, with actor IDs `ids`, of a map whose home HOME has an open
/// hole into `reached` (Thera or X), both holding the old import.
fn two_members(ids: [u8; 2], reached: SystemId) -> (MapDocument, MapDocument) {
    let mut a = MapDocument::create(MAP, MapName::new("Chain".into()).unwrap(), actor(ids[0]));
    a.put_system(&System::new(HOME, t(10))).unwrap();
    a.set_homes(&Homes::new(HOME)).unwrap();
    a.put_system(&System::new(reached, t(10))).unwrap();
    a.add_connection(HOME, reached, t(10)).unwrap();
    a.import_eve_scout(&[old()], &NOBODY, t(2 * HOUR)).unwrap();
    let mut b = MapDocument::empty(a.id(), actor(ids[1]));
    sync(&mut a, &mut b);
    (a, b)
}

/// The far end of the old import from `reached`: what removing it removes.
fn beyond(reached: SystemId) -> SystemId {
    if reached == THERA { X } else { THERA }
}

/// A member removing connection `id` by hand at `at`.
fn remove(doc: &mut MapDocument, id: ConnectionId, at: Timestamp) {
    let state = doc.state().unwrap();
    let removal = connection_removal(&state, id).unwrap();
    doc.remove(&removal, at).unwrap();
}

/// B, who hasn't seen the new import, retiring the old ones late, as earlier
/// versions did: with the system beyond the last of them, whose signatures
/// stayed in it.
fn retire_late(b: &mut MapDocument) {
    let retired = plan_retirement(&b.state().unwrap(), &Holes, NOW, None);
    for r in &retired {
        b.mark_connection_removed(r.connection, r.at).unwrap();
    }
    take_beyond(b, retired.last().unwrap().at);
}

/// Marks the system beyond the old import removed, as earlier versions did.
fn take_beyond(b: &mut MapDocument, at: Timestamp) {
    let state = b.state().unwrap();
    let is_reached = |system: &SystemId| {
        let way_in = ConnectionId::new(HOME, *system).unwrap();
        state.connections.contains_key(&way_in)
    };
    let reached = [THERA, X].into_iter().find(is_reached).unwrap();
    b.mark_system_removed(beyond(reached), at).unwrap();
}

/// B, who hasn't seen the new import, removing the old one by hand, with an app
/// that still takes the system beyond it.
fn remove_by_hand(b: &mut MapDocument) {
    remove(b, old().connection_id(), NOW);
    take_beyond(b, NOW);
}

/// A retires the old import and imports the new hole, while B takes the old
/// one with `b_removes`. After the sync, the new import has no mark of its
/// own, but B's on its end beyond `reached` takes it off the map.
fn taken_off_by(
    ids: [u8; 2],
    reached: SystemId,
    b_removes: impl FnOnce(&mut MapDocument),
) -> (MapDocument, MapDocument) {
    let (mut a, mut b) = two_members(ids, reached);
    a.retire_eve_scout(&Holes, t(EXPIRES.0 + HOUR), None)
        .unwrap();
    a.import_eve_scout(&[new()], &NOBODY, t(EXPIRES.0 + HOUR))
        .unwrap();
    assert!(on_map(&a), "A has the new hole");
    b_removes(&mut b);
    sync(&mut a, &mut b);
    for doc in [&a, &b] {
        assert_eq!(connection(doc).removed_at, None);
        assert!(removed(doc, beyond(reached)));
    }
    (a, b)
}

/// The new import on `doc`.
fn connection(doc: &MapDocument) -> Connection {
    doc.state().unwrap().connections[&new().connection_id()].clone()
}

/// Whether `doc`'s map has the new import.
fn on_map(doc: &MapDocument) -> bool {
    is_on_map(&doc.state().unwrap(), &connection(doc))
}

fn removed(doc: &MapDocument, system: SystemId) -> bool {
    doc.state().unwrap().systems[&system].removed_at.is_some()
}

#[test]
fn an_import_a_late_removal_takes_off_the_map_is_back_after_the_next_import() {
    let removals: [fn(&mut MapDocument); 2] = [retire_late, remove_by_hand];
    for ids in [[1, 2], [2, 1]] {
        for reached in [THERA, X] {
            for removal in removals {
                let (mut a, mut b) = taken_off_by(ids, reached, removal);

                a.import_eve_scout(&[new()], &NOBODY, NOW).unwrap();
                sync(&mut a, &mut b);

                for doc in [&a, &b] {
                    assert!(on_map(doc), "actors {ids:?}, {reached} reached");
                    let state = doc.state().unwrap();
                    for key in [new().hub_key(), new().far_key()] {
                        assert!(state.signatures.contains_key(&key));
                        assert_eq!(claimed_by(&state, &key), Some(new().connection_id()));
                    }
                }
            }
        }
    }
}

/// Imports `entries` into `doc`, and checks that importing the same copy
/// again writes nothing.
fn import_once(doc: &mut MapDocument, entries: &[Entry]) -> Vec<EntryAction> {
    let plan = doc.import_eve_scout(entries, &NOBODY, NOW).unwrap();
    let before = doc.heads();
    doc.import_eve_scout(entries, &NOBODY, NOW).unwrap();
    assert_eq!(doc.heads(), before, "imported once");
    plan.actions
}

/// Imports `entries` into `doc` and checks that this writes nothing.
fn import_writes_nothing(doc: &mut MapDocument, entries: &[Entry]) -> Vec<EntryAction> {
    let before = doc.heads();
    let plan = doc.import_eve_scout(entries, &NOBODY, NOW).unwrap();
    assert_eq!(doc.heads(), before, "nothing is written");
    plan.actions
}

#[test]
fn with_neither_end_in_an_anchored_chain_a_removed_import_stays_removed() {
    let (mut a, _) = taken_off_by([1, 2], THERA, retire_late);
    let way_in = ConnectionId::new(HOME, THERA).unwrap();
    a.mark_connection_removed(way_in, NOW).unwrap();

    let actions = import_writes_nothing(&mut a, &[new()]);

    assert_eq!(
        actions,
        [EntryAction::Skip(new().id, Skip::NotTouching)],
        "a removed end joins no chain"
    );
}

#[test]
fn what_members_wrote_on_an_import_with_a_removed_end_is_still_there_once_it_is_back() {
    let (mut a, _) = taken_off_by([1, 2], THERA, retire_late);
    let id = new().connection_id();
    a.set_first_seen(id, t(14 * HOUR)).unwrap();
    a.report_eol(id, EolStage::Eol1h, t(NOW.0 - 1_000)).unwrap();
    a.report_mass(id, MassState::Critical, t(NOW.0 - 1_000))
        .unwrap();
    let hole = HoleType::parse("B274").unwrap();
    a.set_hole_type(id, THERA, Some(&hole)).unwrap();
    let before = connection(&a);

    let actions = import_once(&mut a, &[new()]);

    assert_eq!(actions, [EntryAction::ShowAgain(new(), None)]);
    assert!(on_map(&a));
    assert_eq!(connection(&a), before);
    assert_eq!(before.first_seen, t(14 * HOUR));
    assert_eq!(before.wormhole_in(THERA).unwrap().hole_type, Some(hole));
    assert!(before.eol.is_some() && before.mass.is_some());
}

#[test]
fn a_scouts_changes_are_applied_in_the_import_that_shows_it_again() {
    // A scout corrected the far signature and the hole type, reported EOL,
    // or re-listed the hole under a greater `id`; or all of these.
    let edited = Entry {
        far_sig: sig("XXX-022"),
        wh_type: HoleType::parse("B274").unwrap(),
        exits_outward: false,
        updated_at: t(17 * HOUR),
        ..new()
    };
    let eol = Entry {
        expires_at: t(21 * HOUR),
        ..new()
    };
    let relisted = Entry {
        id: EntryId(7),
        ..new()
    };
    let all = Entry {
        id: EntryId(7),
        expires_at: eol.expires_at,
        ..edited.clone()
    };
    for e in [edited, eol, relisted, all] {
        let (mut a, _) = taken_off_by([1, 2], THERA, retire_late);
        a.report_mass(new().connection_id(), MassState::Reduced, NOW)
            .unwrap();

        import_once(&mut a, std::slice::from_ref(&e));

        assert!(on_map(&a), "{e:?}");
        let c = connection(&a);
        assert_eq!(c.source, Some(format!("eve-scout/{}", e.id)));
        assert_eq!(c.markers.updated_at, Some(e.updated_at));
        assert_eq!(c.wormhole_in(X), Some(&e.wormhole_in(X)));
        assert_eq!(c.wormhole_in(THERA), Some(&e.wormhole_in(THERA)));
        assert!(a.state().unwrap().signatures.contains_key(&e.far_key()));
        let reported = (e.expires_at == t(21 * HOUR)).then_some((t(17 * HOUR), eve_scout_actor()));
        assert_eq!(c.eol.map(|r| (r.at, r.by)), reported);
        assert_eq!(c.first_seen, new().created_at, "not a new hole");
        assert!(c.mass.is_some(), "not a new hole");
    }
}

#[test]
fn a_system_back_with_an_import_loses_its_stale_signatures() {
    let (mut a, _) = taken_off_by([1, 2], THERA, |b| {
        // Two more old imports only B has: a member pastes over the X side
        // of the second, and pastes a signature nothing claims.
        let third = entry(3, "THE-003", "XXX-003", t(2_000));
        let fourth = entry(4, "THE-004", "XXX-004", t(1_000));
        b.import_eve_scout(
            &[old(), third.clone(), fourth.clone()],
            &NOBODY,
            t(2 * HOUR),
        )
        .unwrap();
        let written = b.state().unwrap().signatures[&third.far_key()].clone();
        for id in ["XXX-004", "XXX-777"] {
            b.upsert_signature(&Signature {
                sig_id: sig(id),
                name: Some("Unstable Wormhole".into()),
                ..written.clone()
            })
            .unwrap();
        }
        retire_late(b);
    });
    let in_x = |doc: &MapDocument| -> Vec<String> {
        let state = doc.state().unwrap();
        let keys = state.signatures.keys().filter(|k| k.system_id == X);
        keys.map(|k| k.sig_id.to_string()).collect()
    };
    assert_eq!(in_x(&a), ["XXX-002", "XXX-003", "XXX-004", "XXX-777"]);

    import_once(&mut a, &[new()]);

    assert_eq!(in_x(&a), ["XXX-002", "XXX-004", "XXX-777"]);
}

#[test]
fn an_import_that_is_back_claims_the_hub_signature_it_gave_up() {
    // While the import is off the map, a member says THE-002 leads to Y, then
    // that they don't know where it leads.
    let (mut a, _) = taken_off_by([1, 2], THERA, retire_late);
    a.name_unknown_system(&new().hub_key(), Y, NOW).unwrap();
    a.repoint_founding(&new().hub_key(), Repoint::Unknown, NOW, &NoData)
        .unwrap()
        .unwrap();
    assert_eq!(connection(&a).wormhole_in(THERA).unwrap().sig_id, None);

    import_once(&mut a, &[new()]);

    assert_eq!(
        claimed_by(&a.state().unwrap(), &new().hub_key()),
        Some(new().connection_id())
    );
}

#[test]
fn an_import_that_is_back_carries_reach_to_other_entries() {
    let (mut a, _) = taken_off_by([1, 2], X, retire_late);
    let into_y = Entry {
        far: Y,
        ..entry(5, "THE-005", "YYY-005", t(15 * HOUR))
    };

    let actions = import_once(&mut a, &[into_y.clone(), new()]);

    assert_eq!(
        actions,
        [
            EntryAction::Create(into_y),
            EntryAction::ShowAgain(new(), None)
        ]
    );
}

#[test]
fn a_collapsed_import_with_a_removed_end_stays_off_the_map() {
    let (mut a, _) = taken_off_by([1, 2], THERA, retire_late);
    a.mark_collapsed(new().connection_id(), NOW).unwrap();
    let relisted = Entry {
        id: EntryId(7),
        updated_at: t(17 * HOUR),
        ..new()
    };

    for e in [new(), relisted] {
        let actions = import_writes_nothing(&mut a, std::slice::from_ref(&e));
        assert_eq!(actions, [EntryAction::Skip(e.id, Skip::Collapsed)]);
    }
    assert!(removed(&a, X));
}

#[test]
fn an_entry_under_a_smaller_id_or_claimed_elsewhere_or_expired_shows_nothing_again() {
    let (mut a, _) = taken_off_by([1, 2], THERA, retire_late);
    let smaller = Entry {
        id: EntryId(1),
        ..new()
    };
    let actions = import_writes_nothing(&mut a, &[smaller]);
    assert_eq!(actions, [EntryAction::Skip(EntryId(1), Skip::Relisted)]);
    let expired = Entry {
        expires_at: NOW,
        ..new()
    };
    let actions = import_writes_nothing(&mut a, &[expired]);
    assert_eq!(actions, [EntryAction::Skip(new().id, Skip::Expired)]);

    // A member says THE-002 leads to Y.
    let into_y = a.name_unknown_system(&new().hub_key(), Y, NOW).unwrap();
    let actions = import_writes_nothing(&mut a, &[new()]);
    assert_eq!(
        actions,
        [EntryAction::Skip(new().id, Skip::ClaimedElsewhere(into_y))]
    );
    assert!(removed(&a, X));
}

#[test]
fn members_showing_an_import_again_concurrently_converge() {
    for ids in [[1, 2], [2, 1]] {
        let (mut a, mut b) = taken_off_by(ids, THERA, retire_late);

        a.import_eve_scout(&[new()], &NOBODY, NOW).unwrap();
        b.import_eve_scout(&[new()], &NOBODY, NOW).unwrap();
        sync(&mut a, &mut b);

        let state = a.state().unwrap();
        assert_eq!(state, b.state().unwrap());
        let into_x = state.connections.values().filter(|c| is_on_map(&state, c));
        let into_x = into_x.filter(|c| c.other_end(X).is_some());
        assert_eq!(
            into_x.map(|c| c.id).collect::<Vec<_>>(),
            [new().connection_id()]
        );
        for doc in [&mut a, &mut b] {
            import_writes_nothing(doc, &[new()]);
        }
    }
}

#[test]
fn a_hub_back_with_an_import_loses_its_stale_signatures() {
    let (mut a, _) = taken_off_by([1, 2], X, |b| {
        // Another old import, which only B has.
        let third = entry(3, "THE-003", "XXX-003", t(2_000));
        b.import_eve_scout(&[old(), third], &NOBODY, t(2 * HOUR))
            .unwrap();
        retire_late(b);
    });
    let in_thera = |doc: &MapDocument, e: &Entry| {
        let state = doc.state().unwrap();
        state.signatures.contains_key(&e.hub_key())
    };
    let third = entry(3, "THE-003", "XXX-003", t(2_000));
    assert!(in_thera(&a, &third));

    import_once(&mut a, &[new()]);

    assert!(!in_thera(&a, &third));
    assert!(in_thera(&a, &new()));
}

#[test]
fn an_import_that_is_back_adds_a_signature_deleted_meanwhile() {
    // The end still on the map is the one a member can delete it from.
    for reached in [THERA, X] {
        let (mut a, _) = taken_off_by([1, 2], reached, retire_late);
        let key = if reached == THERA {
            new().hub_key()
        } else {
            new().far_key()
        };
        a.remove_signature(&key).unwrap();

        import_once(&mut a, &[new()]);

        let state = a.state().unwrap();
        assert!(state.signatures.contains_key(&key), "{reached} reached");
        assert_eq!(claimed_by(&state, &key), Some(new().connection_id()));
    }
}
