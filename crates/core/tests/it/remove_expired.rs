//! The option to remove expired connections automatically (#720): the shared
//! switch, which connections are due, what goes with them, and that members
//! who each do it by themselves end up with the same map.

use std::collections::BTreeSet;
use std::time::Duration;

use polarized_core::{
    ActorId, ConnectionId, Entry, EntryId, EolStage, HoleSpawns, HoleType, HoleTypeInfo, HoleTypes,
    Homes, Listings, MapDocument, MapId, MapName, PeerSyncState, RemoveExpiredSwitch, ScanGroup,
    SigId, Signature, SignatureGroup, SignatureKey, SpawnClass, SystemClasses, SystemId,
    TargetClass, Timestamp, Wormhole, chains, connections_on_map, plan_expired_removal,
    unknown_systems,
};

use crate::no_data::NoData;

const HOME: SystemId = SystemId(31000001);
const J1: SystemId = SystemId(31000002);
const J2: SystemId = SystemId(31000003);
const J3: SystemId = SystemId(31000004);
const THERA: SystemId = SystemId(31000005);

const HOUR: i64 = 3_600_000;
/// When a test's members switch the option on.
const ON: Timestamp = Timestamp(1);

/// Fixture static data: a Q063 lives 16 h, and the longest-lived hole 48 h.
struct Holes;

impl HoleTypes for Holes {
    fn lookup(&self, hole_type: &HoleType) -> Option<HoleTypeInfo> {
        (hole_type.as_str() == "Q063").then_some(HoleTypeInfo {
            lifetime: Duration::from_secs(16 * 3600),
            max_mass_kg: 500_000_000,
            max_jump_mass_kg: 62_000_000,
            target: None,
        })
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

impl HoleSpawns for Holes {
    fn hole_type_codes(&self) -> Vec<HoleType> {
        NoData.hole_type_codes()
    }

    fn spawn_classes(&self, hole_type: &HoleType) -> Option<Vec<SpawnClass>> {
        NoData.spawn_classes(hole_type)
    }

    fn statics_of(&self, system: SystemId) -> Vec<HoleType> {
        NoData.statics_of(system)
    }
}

impl SystemClasses for Holes {
    fn class_of(&self, system: SystemId) -> Option<TargetClass> {
        NoData.class_of(system)
    }
}

fn t(millis: i64) -> Timestamp {
    Timestamp(millis)
}

fn hours(hours: i64) -> Timestamp {
    Timestamp(hours * HOUR)
}

fn new_map() -> MapDocument {
    let name = MapName::new("Chain".into()).unwrap();
    let mut doc = MapDocument::create(MapId([7; 16]), name, ActorId(vec![1; 16]));
    for system in [HOME, J1, J2, J3] {
        doc.add_system(system, t(0)).unwrap();
    }
    doc.set_homes(&Homes::new(HOME)).unwrap();
    doc
}

/// A map with the option on, whose home HOME has a connection to J1, first
/// seen at 0.
fn with_option_on() -> (MapDocument, ConnectionId) {
    let mut doc = new_map();
    let id = doc.add_connection(HOME, J1, t(0)).unwrap();
    doc.set_remove_expired(true, ON).unwrap();
    (doc, id)
}

/// Makes `id` a Q063, which lives 16 h.
fn is_q063(doc: &mut MapDocument, id: ConnectionId) {
    let q063 = HoleType::parse("Q063").unwrap();
    doc.set_hole_type(id, id.low(), Some(&q063)).unwrap();
}

fn key(system: SystemId, sig_id: &str) -> SignatureKey {
    SignatureKey {
        system_id: system,
        sig_id: SigId::parse(sig_id).unwrap(),
    }
}

/// Adds wormhole signature `sig_id` in `system`, first seen at `at`.
fn scan(doc: &mut MapDocument, system: SystemId, sig_id: &str, at: Timestamp) -> SignatureKey {
    let signature = Signature {
        system_id: system,
        sig_id: SigId::parse(sig_id).unwrap(),
        scan_group: ScanGroup::CosmicSignature,
        group: SignatureGroup::Wormhole,
        name: None,
        signal_strength: 100.0,
        created_at: at,
        updated_at: at,
        hole_type: None,
        class: None,
        size: None,
        eol: None,
        mass: None,
    };
    doc.upsert_signature(&signature).unwrap();
    signature.key()
}

fn on_map(doc: &MapDocument) -> Vec<ConnectionId> {
    let state = doc.state().unwrap();
    connections_on_map(&state).map(|c| c.id).collect()
}

fn signatures(doc: &MapDocument) -> Vec<SignatureKey> {
    doc.state().unwrap().signatures.into_keys().collect()
}

fn removed_at(doc: &MapDocument, id: ConnectionId) -> Option<Timestamp> {
    doc.state().unwrap().connections[&id].removed_at
}

/// Another member with a copy of `doc`'s map.
fn joined(doc: &mut MapDocument) -> MapDocument {
    let mut other = MapDocument::empty(doc.id(), ActorId(vec![2; 16]));
    sync(doc, &mut other);
    other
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

// ----- The switch -----

#[test]
fn the_option_is_off_until_a_member_switches_it_on_for_everyone() {
    let mut a = new_map();
    let mut b = joined(&mut a);
    let off = RemoveExpiredSwitch {
        on: false,
        changed_at: None,
    };
    assert_eq!(a.state().unwrap().remove_expired, off);

    a.set_remove_expired(true, t(5)).unwrap();
    sync(&mut a, &mut b);

    let on = RemoveExpiredSwitch {
        on: true,
        changed_at: Some(t(5)),
    };
    assert_eq!(b.state().unwrap().remove_expired, on);
}

#[test]
fn switching_it_to_what_it_is_writes_nothing() {
    let mut doc = new_map();
    let before = doc.heads();
    doc.set_remove_expired(false, t(5)).unwrap();
    assert_eq!(doc.heads(), before);
}

#[test]
fn while_it_is_off_an_expired_connection_stays() {
    let (mut doc, id) = with_option_on();
    doc.set_remove_expired(false, t(2)).unwrap();

    assert_eq!(doc.remove_expired(&Holes, hours(1_000)).unwrap(), []);

    assert_eq!(on_map(&doc), [id]);
}

#[test]
fn switching_it_off_brings_nothing_back() {
    let (mut doc, _) = with_option_on();
    doc.remove_expired(&Holes, hours(48)).unwrap();
    doc.set_remove_expired(false, hours(49)).unwrap();
    assert_eq!(on_map(&doc), []);
}

// ----- What is due -----

#[test]
fn a_connection_goes_at_the_time_it_expires() {
    let (mut doc, id) = with_option_on();
    is_q063(&mut doc, id);

    doc.remove_expired(&Holes, t(16 * HOUR - 1)).unwrap();
    assert_eq!(on_map(&doc), [id]);

    doc.remove_expired(&Holes, hours(30)).unwrap();
    assert_eq!(on_map(&doc), []);
    assert_eq!(removed_at(&doc, id), Some(hours(16)), "when it was due");
    let systems = doc.state().unwrap().systems;
    assert!(systems.values().all(|s| s.removed_at.is_none()));
}

#[test]
fn one_of_unknown_hole_type_goes_when_it_has_outlived_every_type() {
    let (mut doc, id) = with_option_on();

    doc.remove_expired(&Holes, t(48 * HOUR - 1)).unwrap();
    assert_eq!(on_map(&doc), [id]);

    doc.remove_expired(&Holes, hours(48)).unwrap();
    assert_eq!(removed_at(&doc, id), Some(hours(48)));
}

#[test]
fn a_collapsed_one_goes_when_it_would_have_uncollapsed() {
    let (mut doc, id) = with_option_on();
    is_q063(&mut doc, id);
    doc.mark_collapsed(id, hours(2)).unwrap();

    doc.remove_expired(&Holes, t(16 * HOUR - 1)).unwrap();
    assert_eq!(on_map(&doc), [id]);

    doc.remove_expired(&Holes, hours(16)).unwrap();
    assert_eq!(removed_at(&doc, id), Some(hours(16)));
}

#[test]
fn an_eol_report_that_gives_it_more_time_keeps_it_until_that_has_passed() {
    let (mut doc, id) = with_option_on();
    is_q063(&mut doc, id);
    doc.report_eol(id, EolStage::Eol4h, hours(15)).unwrap();

    doc.remove_expired(&Holes, t(19 * HOUR - 1)).unwrap();
    assert_eq!(on_map(&doc), [id]);

    doc.remove_expired(&Holes, hours(19)).unwrap();
    assert_eq!(removed_at(&doc, id), Some(hours(19)));
}

#[test]
fn one_in_a_hidden_chain_goes_too() {
    let (mut doc, near) = with_option_on();
    doc.set_first_seen(near, hours(40)).unwrap();
    doc.add_connection(J2, J3, t(0)).unwrap();
    let state = doc.state().unwrap();
    assert!(!chains(&state, &BTreeSet::new()).is_showing(J2));

    doc.remove_expired(&Holes, hours(48)).unwrap();

    assert_eq!(on_map(&doc), [near]);
}

#[test]
fn a_hole_recorded_as_two_entries_is_judged_and_goes_as_one() {
    let (mut doc, bare) = with_option_on();
    let abc = scan(&mut doc, HOME, "ABC-123", hours(3));
    doc.name_unknown_system(&abc, J1, hours(3)).unwrap();
    let keyed = on_map(&doc)[0];
    assert_ne!(keyed, bare);
    assert_eq!(on_map(&doc).len(), 1, "shown as one");
    is_q063(&mut doc, keyed);

    // First seen at 0 by one entry, and a Q063 by the other.
    let removals = doc.remove_expired(&Holes, hours(20)).unwrap();

    assert_eq!(removals.len(), 1, "it counts once");
    assert_eq!(removals[0].connection, keyed);
    assert_eq!(removed_at(&doc, bare), Some(hours(16)));
    assert_eq!(removed_at(&doc, keyed), Some(hours(16)));
}

// ----- What goes -----

#[test]
fn its_signatures_go_at_both_ends_edited_ones_too() {
    let (mut doc, id) = with_option_on();
    let abc = scan(&mut doc, HOME, "ABC-123", t(0));
    let def = scan(&mut doc, J1, "DEF-456", t(0));
    let other = scan(&mut doc, J1, "GHI-789", t(0));
    doc.claim_signature(id, &abc).unwrap();
    doc.claim_signature(id, &def).unwrap();
    doc.set_signature_name(&def, Some("back home")).unwrap();

    doc.remove_expired(&Holes, hours(48)).unwrap();

    assert_eq!(signatures(&doc), [other]);
    let state = doc.state().unwrap();
    let unknown: Vec<_> = unknown_systems(&state).map(|s| s.key()).collect();
    assert_eq!(unknown, [other], "none for what it claimed");
}

#[test]
fn a_signature_that_another_connection_on_the_map_claims_stays() {
    let (mut doc, id) = with_option_on();
    let young = doc.add_connection(HOME, J2, hours(40)).unwrap();
    let abc = scan(&mut doc, HOME, "ABC-123", t(0));
    let claims_abc = Wormhole {
        sig_id: Some(abc.sig_id),
        hole_type: None,
    };
    for id in [id, young] {
        doc.force_wormhole(id, HOME, &claims_abc).unwrap();
    }

    doc.remove_expired(&Holes, hours(48)).unwrap();
    assert_eq!(on_map(&doc), [young]);
    assert_eq!(signatures(&doc), [abc]);

    doc.remove_expired(&Holes, hours(88)).unwrap();
    assert_eq!(signatures(&doc), [], "it goes with the last one");
}

#[test]
fn a_jump_through_its_hole_maps_it_as_a_new_one() {
    let (mut doc, id) = with_option_on();
    doc.mark_collapsed(id, hours(2)).unwrap();
    doc.remove_expired(&Holes, hours(48)).unwrap();

    doc.map_jump(HOME, J1, hours(50), &Holes).unwrap();

    assert_eq!(on_map(&doc), [id]);
    let c = doc.state().unwrap().connections[&id].clone();
    assert_eq!((c.first_seen, c.collapsed), (hours(50), None));
    doc.remove_expired(&Holes, hours(51)).unwrap();
    assert_eq!(on_map(&doc), [id], "it isn't due");
}

// ----- Members -----

#[test]
fn members_who_clean_at_different_times_end_up_with_the_same_map() {
    let (mut a, bare) = with_option_on();
    // Three entries of one pair. Once ABC-123's goes, at 48 h, the two others
    // are one hole, first seen at 1 h.
    a.set_first_seen(bare, hours(20)).unwrap();
    for (sig_id, first_seen) in [("ABC-123", 0), ("DEF-456", 1)] {
        let sig = scan(&mut a, HOME, sig_id, hours(first_seen));
        a.name_unknown_system(&sig, J1, hours(first_seen)).unwrap();
    }
    let onward = a.add_connection(J1, J2, hours(3)).unwrap();
    let ghi = scan(&mut a, J1, "GHI-789", t(0));
    a.claim_signature(onward, &ghi).unwrap();
    assert_eq!(on_map(&a).len(), 4, "{bare} and two more, and {onward}");
    let mut b = joined(&mut a);

    for at in 47..=100 {
        a.remove_expired(&Holes, hours(at)).unwrap();
    }
    b.remove_expired(&Holes, hours(100)).unwrap();

    let alone = (a.state().unwrap(), b.state().unwrap());
    assert_eq!(alone.0.connections, alone.1.connections);
    assert_eq!(alone.0.signatures, alone.1.signatures);
    assert_eq!(alone.0.connections[&bare].removed_at, Some(hours(49)));
    sync(&mut a, &mut b);
    assert_eq!(a.state().unwrap(), b.state().unwrap());
    assert_eq!(on_map(&a), []);
}

// ----- Imports -----

/// A map with the option on and an import from Thera into HOME, a Q063 seen
/// at 0, whose signature in HOME a member has edited.
fn imported() -> (MapDocument, ConnectionId) {
    let mut doc = new_map();
    let entry = Entry {
        id: EntryId(1),
        hub: THERA,
        hub_sig: SigId::parse("THE-001").unwrap(),
        far: HOME,
        far_sig: SigId::parse("HOM-001").unwrap(),
        wh_type: HoleType::parse("Q063").unwrap(),
        exits_outward: true,
        created_at: t(0),
        updated_at: t(0),
        expires_at: hours(17),
        lifetime: Duration::from_secs(16 * 3600),
    };
    doc.import_eve_scout(std::slice::from_ref(&entry), &BTreeSet::new(), hours(1))
        .unwrap();
    let edited = key(HOME, "HOM-001");
    doc.set_signature_name(&edited, Some("Thera")).unwrap();
    doc.set_remove_expired(true, ON).unwrap();
    (doc, entry.connection_id())
}

#[test]
fn an_import_is_left_to_its_own_retirement() {
    let (mut doc, id) = imported();

    assert_eq!(doc.remove_expired(&Holes, hours(20)).unwrap(), []);
    assert_eq!(on_map(&doc), [id]);

    doc.retire_eve_scout(&Holes, hours(20), None::<(Timestamp, &Listings)>)
        .unwrap();
    assert_eq!(on_map(&doc), []);
    assert_eq!(signatures(&doc), [key(HOME, "HOM-001")], "edited, so kept");
}

#[test]
fn a_collapsed_import_goes_with_all_its_signatures() {
    let (mut doc, id) = imported();
    doc.mark_collapsed(id, hours(3)).unwrap();

    doc.remove_expired(&Holes, hours(20)).unwrap();

    assert_eq!(removed_at(&doc, id), Some(hours(16)));
    assert_eq!(signatures(&doc), []);
}

#[test]
fn an_import_whose_hole_type_a_member_cleared_goes_when_it_has_outlived_every_type() {
    let (mut doc, id) = imported();
    doc.set_hole_type(id, THERA, None).unwrap();
    doc.set_hole_type(id, HOME, None).unwrap();

    // Its own retirement has nothing to go by.
    doc.retire_eve_scout(&Holes, hours(48), None::<(Timestamp, &Listings)>)
        .unwrap();
    doc.remove_expired(&Holes, t(48 * HOUR - 1)).unwrap();
    assert_eq!(on_map(&doc), [id]);

    doc.remove_expired(&Holes, hours(48)).unwrap();
    assert_eq!(removed_at(&doc, id), Some(hours(48)));
}

// ----- The plan, before it is switched on -----

#[test]
fn the_plan_says_what_would_go_while_the_option_is_off() {
    let (mut doc, id) = with_option_on();
    doc.set_remove_expired(false, t(2)).unwrap();
    let state = doc.state().unwrap();

    let plan = plan_expired_removal(&state, &Holes, hours(48));

    let going: Vec<_> = plan.removals.iter().map(|c| c.connection).collect();
    assert_eq!(going, [id]);
    assert_eq!(connections_on_map(&plan.after).count(), 0);
}
