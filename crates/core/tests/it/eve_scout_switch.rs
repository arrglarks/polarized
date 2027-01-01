//! Turning the EVE-Scout import off and on again for everyone on a map
//! (spec #131 §9, #240): a shared, last-write-wins switch in the map
//! document. Off retires every live import with `/source_off_at`; on again
//! restores the ones the switch retired that the feed still lists.

use std::collections::BTreeSet;
use std::time::Duration;

use polarized_core::removal::is_on_map;
use polarized_core::{
    ActorId, ConnectionId, Entry, EntryAction, EntryId, HoleType, HoleTypeInfo, HoleTypes, Homes,
    ImportSwitch, MapDocument, MapId, MapName, PeerSyncState, Repoint, Retire, SigId, Signature,
    SignatureKey, Size, Skip, System, SystemId, Timestamp, anchored, claimants, import_on,
    is_claimed, unknown_systems,
};

use crate::no_data::NoData;

const MAP: MapId = MapId([9; 16]);
/// The systems with an online character in them, while there are none.
static NOBODY: BTreeSet<SystemId> = BTreeSet::new();
const HOME: SystemId = SystemId(31000123);
const J1: SystemId = SystemId(31000200);
const J2: SystemId = SystemId(31000300);
const THERA: SystemId = SystemId(31000005);

const HOUR: i64 = 3_600_000;

/// When the entries are imported: every one is live, and none expired by
/// the clock.
const IMPORTED: Timestamp = Timestamp(2 * HOUR);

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

/// Entry `id` from Thera's `hub_sig` to `far`'s `far_sig`: a Q063 on
/// Thera's side, created at 1 000, that the feed lists for 17 h.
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
        expires_at: t(1_000 + 17 * HOUR),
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

/// Two members of a map whose home HOME has an open hole into J1, and an
/// import from Thera into J1 (entry 1), synced.
fn two_members() -> (MapDocument, MapDocument, Entry) {
    let mut a = MapDocument::create(MAP, MapName::new("Chain".into()).unwrap(), actor(1));
    a.put_system(&System::new(HOME, t(10))).unwrap();
    a.set_homes(&Homes::new(HOME)).unwrap();
    a.put_system(&System::new(J1, t(10))).unwrap();
    a.add_connection(HOME, J1, t(10)).unwrap();
    let e = entry(1, "THE-001", J1, "JJJ-001");
    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, IMPORTED)
        .unwrap();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    (a, b, e)
}

fn removed_at(doc: &MapDocument, id: ConnectionId) -> Option<Timestamp> {
    doc.state().unwrap().connections[&id].removed_at
}

fn system_removed_at(doc: &MapDocument, id: SystemId) -> Option<Timestamp> {
    doc.state().unwrap().systems[&id].removed_at
}

fn off_at(doc: &MapDocument, id: ConnectionId) -> Option<Timestamp> {
    doc.state().unwrap().connections[&id].source_off_at
}

/// When a member turns the import off in these tests.
const OFF: Timestamp = Timestamp(3 * HOUR);

/// [`two_members`], plus a second import from Thera into J2 (entry 2),
/// reached only through Thera, on both members.
fn two_members_two_imports() -> (MapDocument, MapDocument, Entry, Entry) {
    let (mut a, mut b, e1) = two_members();
    let e2 = entry(2, "THE-002", J2, "JJJ-002");
    a.import_eve_scout(&[e1.clone(), e2.clone()], &NOBODY, IMPORTED)
        .unwrap();
    sync(&mut a, &mut b);
    (a, b, e1, e2)
}

#[test]
fn a_map_with_no_switch_value_imports() {
    let (a, _, e) = two_members();
    let state = a.state().unwrap();
    assert!(import_on(&state));
    assert_eq!(state.eve_scout_import, ImportSwitch::default());
    assert_eq!(removed_at(&a, e.connection_id()), None);
}

#[test]
fn turning_off_retires_every_live_import_with_the_switch_change_time() {
    let (mut a, mut b, e1, e2) = two_members_two_imports();

    let retired = a.set_eve_scout_import(false, OFF).unwrap();

    let state = a.state().unwrap();
    assert!(!import_on(&state));
    assert_eq!(
        state.eve_scout_import,
        ImportSwitch {
            on: false,
            changed_at: Some(OFF)
        }
    );
    assert_eq!(retired.len(), 2);
    assert!(retired.iter().all(|r| r.why == Retire::Off && r.at == OFF));
    for e in [&e1, &e2] {
        let id = e.connection_id();
        assert_eq!(removed_at(&a, id), Some(OFF));
        assert_eq!(off_at(&a, id), Some(OFF));
    }
    assert!(state.systems.values().all(|s| s.removed_at.is_none()));
    for e in [&e1, &e2] {
        for key in [e.hub_key(), e.far_key()] {
            assert!(state.signatures.contains_key(&key), "{key:?} stays");
        }
    }

    sync(&mut a, &mut b);
    assert!(!import_on(&b.state().unwrap()));
    assert_eq!(removed_at(&b, e2.connection_id()), Some(OFF));
}

/// D41 of #745: it reaches hidden chains, and takes nothing members mapped.
#[test]
fn turning_off_and_on_again_reaches_a_hidden_chain() {
    let (mut a, _, e1, e2) = two_members_two_imports();
    let way_in = ConnectionId::new(HOME, J1).unwrap();
    a.mark_connection_removed(way_in, t(OFF.0 - 1)).unwrap();
    let hidden = |doc: &MapDocument| !anchored(&doc.state().unwrap(), &NOBODY).contains(&THERA);
    assert!(hidden(&a));
    const BEYOND: SystemId = SystemId(31000400);
    a.put_system(&System::new(BEYOND, t(10))).unwrap();
    let mapped = a.add_connection(J2, BEYOND, t(10)).unwrap();

    a.set_eve_scout_import(false, OFF).unwrap();

    for e in [&e1, &e2] {
        assert_eq!(removed_at(&a, e.connection_id()), Some(OFF));
    }
    assert_eq!(removed_at(&a, mapped), None);

    a.set_eve_scout_import(true, t(OFF.0 + HOUR)).unwrap();
    a.import_eve_scout(&[e1.clone(), e2.clone()], &NOBODY, t(OFF.0 + HOUR))
        .unwrap();

    for e in [&e1, &e2] {
        assert_eq!(removed_at(&a, e.connection_id()), None);
    }
    assert!(hidden(&a));
}

#[test]
fn a_member_seeing_the_switch_off_retires_a_lagging_members_late_adds() {
    let (mut a, mut b, e1) = two_members();
    a.set_eve_scout_import(false, OFF).unwrap();
    // B hasn't seen the switch yet and imports entry 2 after it went off.
    let e2 = entry(2, "THE-002", J2, "JJJ-002");
    b.import_eve_scout(&[e1.clone(), e2.clone()], &NOBODY, t(OFF.0 + 1_000))
        .unwrap();
    sync(&mut a, &mut b);
    assert_eq!(removed_at(&a, e2.connection_id()), None, "live until seen");

    let retired = b.retire_eve_scout(&Holes, t(OFF.0 + 2_000), None).unwrap();
    a.retire_eve_scout(&Holes, t(OFF.0 + 3_000), None).unwrap();
    sync(&mut a, &mut b);

    assert_eq!(retired.len(), 1);
    assert_eq!(retired[0].why, Retire::Off);
    for doc in [&a, &b] {
        assert_eq!(removed_at(doc, e2.connection_id()), Some(OFF));
        assert_eq!(off_at(doc, e2.connection_id()), Some(OFF));
    }
    assert_eq!(a.state().unwrap(), b.state().unwrap(), "the writes merge");
}

#[test]
fn while_off_nothing_is_added_or_updated() {
    let (mut a, _, e1) = two_members();
    a.set_eve_scout_import(false, OFF).unwrap();
    let before = a.heads();

    let mut moved = e1.clone();
    moved.updated_at = t(OFF.0 + 500);
    moved.far_sig = sig("JJJ-999");
    let e2 = entry(2, "THE-002", J2, "JJJ-002");
    let plan = a
        .import_eve_scout(&[moved, e2], &NOBODY, t(OFF.0 + 1_000))
        .unwrap();

    assert!(
        plan.actions
            .iter()
            .all(|action| matches!(action, EntryAction::Skip(_, Skip::Off))),
        "{plan:?}"
    );
    assert_eq!(a.heads(), before, "nothing is written");
}

#[test]
fn on_again_restores_switch_retired_imports_still_listed() {
    let (mut a, mut b, e1, e2) = two_members_two_imports();
    a.set_eve_scout_import(false, OFF).unwrap();
    sync(&mut a, &mut b);

    b.set_eve_scout_import(true, t(OFF.0 + HOUR)).unwrap();
    // Entry 2 has left the feed meanwhile.
    let plan = b
        .import_eve_scout(std::slice::from_ref(&e1), &NOBODY, t(OFF.0 + HOUR + 1_000))
        .unwrap();

    assert_eq!(plan.actions, vec![EntryAction::Restore(e1.clone())]);
    let id = e1.connection_id();
    assert_eq!(removed_at(&b, id), None);
    assert_eq!(off_at(&b, id), None);
    for key in [e1.hub_key(), e1.far_key()] {
        assert_eq!(claimants(&b.state().unwrap(), &key), [id]);
    }
    assert_eq!(removed_at(&b, e2.connection_id()), Some(OFF), "not listed");
    assert!(import_on(&b.state().unwrap()));
}

#[test]
fn a_restored_import_brings_back_an_end_an_earlier_version_switched_off_with_it() {
    let (mut a, _, e1) = two_members();
    a.set_eve_scout_import(false, OFF).unwrap();
    a.mark_system_removed(THERA, OFF).unwrap();
    a.set_eve_scout_import(true, t(OFF.0 + HOUR)).unwrap();

    a.import_eve_scout(std::slice::from_ref(&e1), &NOBODY, t(OFF.0 + HOUR))
        .unwrap();

    let state = a.state().unwrap();
    assert!(is_on_map(&state, &state.connections[&e1.connection_id()]));
}

#[test]
fn a_restored_import_joins_no_chain_through_an_end_that_stays_removed() {
    let (mut a, _, e1) = two_members();
    a.set_eve_scout_import(false, OFF).unwrap();
    // Thera's mark is no longer the switch's: restoring entry 1 leaves it
    // removed, so it can't bring in Thera's other entries.
    a.mark_system_removed(THERA, t(OFF.0 + 1_000)).unwrap();
    a.set_eve_scout_import(true, t(OFF.0 + HOUR)).unwrap();

    let e2 = entry(2, "THE-002", J2, "JJJ-002");
    let plan = a
        .import_eve_scout(&[e1.clone(), e2.clone()], &NOBODY, t(OFF.0 + HOUR + 1_000))
        .unwrap();

    assert_eq!(
        plan.actions,
        vec![
            EntryAction::Restore(e1.clone()),
            EntryAction::Skip(e2.id, Skip::NotTouching)
        ]
    );
    assert_eq!(system_removed_at(&a, THERA), Some(t(OFF.0 + 1_000)));
    assert!(!a.state().unwrap().systems.contains_key(&J2));

    // Restored, entry 1's import has no mark of its own: as J1 is reached,
    // the next import adds Thera again for it, and then entry 2 touches.
    a.import_eve_scout(&[e1.clone(), e2.clone()], &NOBODY, t(OFF.0 + HOUR + 2_000))
        .unwrap();

    let state = a.state().unwrap();
    for e in [&e1, &e2] {
        assert!(is_on_map(&state, &state.connections[&e.connection_id()]));
    }
}

#[test]
fn on_again_leaves_out_imports_removed_before_the_switch_went_off() {
    let (mut a, _, e1) = two_members();
    let id = e1.connection_id();
    let state = a.state().unwrap();
    let removal = polarized_core::connection_removal(&state, id).unwrap();
    a.remove(&removal, t(OFF.0 - 1_000)).unwrap();
    a.set_eve_scout_import(false, OFF).unwrap();
    a.set_eve_scout_import(true, t(OFF.0 + HOUR)).unwrap();

    let plan = a
        .import_eve_scout(std::slice::from_ref(&e1), &NOBODY, t(OFF.0 + HOUR + 1_000))
        .unwrap();

    assert_eq!(plan.actions, vec![EntryAction::Skip(e1.id, Skip::Removed)]);
    assert_eq!(removed_at(&a, id), Some(t(OFF.0 - 1_000)));
    assert_eq!(off_at(&a, id), None);
}

#[test]
fn setting_the_switch_to_its_current_value_writes_nothing() {
    let (mut a, _, _) = two_members();
    let before = a.heads();

    a.set_eve_scout_import(true, OFF).unwrap();

    assert_eq!(a.heads(), before);
    assert_eq!(a.state().unwrap().eve_scout_import.changed_at, None);
}

#[test]
fn concurrent_flips_are_last_write_wins_and_converge() {
    let (mut a, mut b, _) = two_members();
    a.set_eve_scout_import(false, OFF).unwrap();
    b.set_eve_scout_import(false, t(OFF.0 + 1)).unwrap();
    b.set_eve_scout_import(true, t(OFF.0 + 2)).unwrap();

    sync(&mut a, &mut b);
    a.retire_eve_scout(&Holes, t(OFF.0 + 3), None).unwrap();
    b.retire_eve_scout(&Holes, t(OFF.0 + 3), None).unwrap();
    sync(&mut a, &mut b);

    let (sa, sb) = (a.state().unwrap(), b.state().unwrap());
    assert_eq!(sa.eve_scout_import, sb.eve_scout_import);
    assert_eq!(sa, sb);
}

#[test]
fn an_import_with_its_fetch_noted_syncs_the_fetch_time_to_every_member() {
    let (mut a, mut b, _) = two_members();
    assert_eq!(a.state().unwrap().eve_scout_fetched_at, None);

    assert!(a.note_eve_scout_fetch(IMPORTED).unwrap());
    sync(&mut a, &mut b);

    assert_eq!(b.state().unwrap().eve_scout_fetched_at, Some(IMPORTED));
}

#[test]
fn an_older_fetch_than_the_noted_one_writes_nothing() {
    let (mut a, _, _) = two_members();
    a.note_eve_scout_fetch(IMPORTED).unwrap();
    let before = a.heads();

    assert!(!a.note_eve_scout_fetch(IMPORTED).unwrap());
    assert!(!a.note_eve_scout_fetch(t(IMPORTED.0 - 1)).unwrap());

    assert_eq!(a.heads(), before);
    assert_eq!(a.state().unwrap().eve_scout_fetched_at, Some(IMPORTED));
}

#[test]
fn no_fetch_is_noted_while_the_import_is_off() {
    let (mut a, _, _) = two_members();
    a.set_eve_scout_import(false, OFF).unwrap();

    assert!(!a.note_eve_scout_fetch(t(OFF.0 + 1)).unwrap());

    assert_eq!(a.state().unwrap().eve_scout_fetched_at, None);
}

#[test]
fn concurrent_fetches_converge_on_one_time() {
    let (mut a, mut b, _) = two_members();
    a.note_eve_scout_fetch(t(IMPORTED.0 + 1)).unwrap();
    b.note_eve_scout_fetch(t(IMPORTED.0 + 2)).unwrap();

    sync(&mut a, &mut b);

    let noted = a.state().unwrap().eve_scout_fetched_at;
    assert!(noted.is_some());
    assert_eq!(noted, b.state().unwrap().eve_scout_fetched_at);
}

#[test]
fn a_restored_import_claims_its_hub_signature_even_if_that_was_set_to_unknown_since() {
    // Thera is on the map without the import, so a member can correct
    // THE-001 while the import is off. "Unknown" makes the removed import
    // give it up; restored without it, the hole would show beside its own
    // unknown system.
    let (mut a, _, e) = two_members();
    a.add_connection(HOME, THERA, t(10)).unwrap();
    a.set_eve_scout_import(false, OFF).unwrap();
    a.name_unknown_system(&e.hub_key(), J2, OFF).unwrap();
    a.repoint_founding(&e.hub_key(), Repoint::Unknown, OFF, &NoData)
        .unwrap()
        .unwrap();
    assert!(!is_claimed(&a.state().unwrap(), &e.hub_key()));

    a.set_eve_scout_import(true, t(4 * HOUR)).unwrap();
    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, t(4 * HOUR))
        .unwrap();

    assert_eq!(removed_at(&a, e.connection_id()), None);
    assert_eq!(
        claimants(&a.state().unwrap(), &e.hub_key()),
        [e.connection_id()]
    );
}

#[test]
fn a_hub_signature_the_switch_leaves_is_an_unknown_system_only_once_a_member_edited_it() {
    // A home in Thera keeps it on the map with the import off.
    let (mut a, _, e1, e2) = two_members_two_imports();
    a.set_homes(&Homes::try_from(vec![HOME, THERA]).unwrap())
        .unwrap();
    a.set_eve_scout_import(false, OFF).unwrap();

    let unknown = |doc: &MapDocument| -> Vec<SignatureKey> {
        unknown_systems(&doc.state().unwrap())
            .map(Signature::key)
            .filter(|key| key.system_id == THERA)
            .collect()
    };
    assert!(a.state().unwrap().signatures.contains_key(&e1.hub_key()));
    assert!(unknown(&a).is_empty(), "as the import wrote them");

    let edited = a.state().unwrap().signatures[&e2.hub_key()].clone();
    a.upsert_signature(&Signature {
        name: Some("Unstable Wormhole".into()),
        ..edited
    })
    .unwrap();
    assert_eq!(unknown(&a), [e2.hub_key()]);

    a.set_signature_size(&e1.hub_key(), Some(Size::M)).unwrap();
    assert_eq!(unknown(&a), [e1.hub_key(), e2.hub_key()]);
}
