//! A mapped jump S→T resolving the unknown system it most likely went
//! through (spec #100 §4): its candidates, and the edit the jump makes.

use std::collections::BTreeSet;
use std::time::Duration;

use polarized_core::{
    ActorId, Connection, ConnectionId, Entry, EntryId, EolStage, HoleSpawns, HoleType,
    HoleTypeInfo, HoleTypes, MapDocument, MapId, MapName, MassState, PeerSyncState, ScanGroup,
    SigId, Signature, SignatureGroup, SignatureKey, SpawnClass, System, SystemClasses, SystemId,
    TargetClass, Timestamp, Wormhole, claim_suggestions, claimants, connections_on_map, dies_at,
    hole_of, jump_candidates,
};

const MAP: MapId = MapId([7; 16]);
/// The system jumped from, a C1.
const S: SystemId = SystemId(31000001);
/// The system jumped to, a C5.
const T: SystemId = SystemId(31000002);
/// A third system, high-sec.
const HS: SystemId = SystemId(30000142);

const HOUR: i64 = 3_600_000;

/// Fixture static data: three systems' classes and a few hole types.
struct Data;

impl SystemClasses for Data {
    fn class_of(&self, system: SystemId) -> Option<TargetClass> {
        match system {
            S => Some(TargetClass::Wormhole(1)),
            T => Some(TargetClass::Wormhole(5)),
            HS => Some(TargetClass::HighSec),
            _ => None,
        }
    }
}

impl HoleTypes for Data {
    fn lookup(&self, hole_type: &HoleType) -> Option<HoleTypeInfo> {
        let (hours, target) = match hole_type.as_str() {
            "H296" => (24, Some(TargetClass::Wormhole(5))),
            "B274" => (24, Some(TargetClass::HighSec)),
            "K162" => (24, None),
            // A known type whose far class the static data doesn't record.
            "Q003" => (16, None),
            _ => return None,
        };
        Some(HoleTypeInfo {
            lifetime: Duration::from_secs(hours * 3600),
            max_mass_kg: 3_000_000_000,
            max_jump_mass_kg: 1_350_000_000,
            target,
        })
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

/// It says of no type where it spawns, so no hole type is ever inferred.
impl HoleSpawns for Data {
    fn hole_type_codes(&self) -> Vec<HoleType> {
        ["H296", "B274", "K162", "Q003"].map(hole).to_vec()
    }

    fn spawn_classes(&self, _: &HoleType) -> Option<Vec<SpawnClass>> {
        None
    }

    fn statics_of(&self, _: SystemId) -> Vec<HoleType> {
        Vec::new()
    }
}

fn t(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis)
}

fn actor(byte: u8) -> ActorId {
    ActorId(vec![byte; 16])
}

fn key(system: SystemId, sig_id: &str) -> SignatureKey {
    SignatureKey {
        system_id: system,
        sig_id: SigId::parse(sig_id).unwrap(),
    }
}

fn hole(code: &str) -> HoleType {
    HoleType::parse(code).unwrap()
}

/// A map with S on it.
fn map() -> MapDocument {
    let mut doc = MapDocument::create(MAP, MapName::new("Home".into()).unwrap(), actor(1));
    doc.put_system(&System::new(S, t(0))).unwrap();
    doc
}

/// Adds signature `id` in `system` to `doc`, first seen at `at`, in `group`,
/// with `hole_type` if given. Returns its key.
fn add_sig(
    doc: &mut MapDocument,
    system: SystemId,
    id: &str,
    group: SignatureGroup,
    hole_type: Option<&str>,
    at: Timestamp,
) -> SignatureKey {
    doc.upsert_signature(&Signature {
        system_id: system,
        sig_id: SigId::parse(id).unwrap(),
        scan_group: ScanGroup::CosmicSignature,
        group,
        name: None,
        signal_strength: 100.0,
        created_at: at,
        updated_at: at,
        hole_type: None,
        class: None,
        size: None,
        eol: None,
        mass: None,
    })
    .unwrap();
    let key = key(system, id);
    if let Some(code) = hole_type {
        doc.set_signature_hole(&key, Some(&hole(code))).unwrap();
    }
    key
}

fn wormhole_sig(doc: &mut MapDocument, id: &str, hole_type: Option<&str>) -> SignatureKey {
    add_sig(doc, S, id, SignatureGroup::Wormhole, hole_type, t(0))
}

fn candidates(doc: &MapDocument, from: SystemId, to: SystemId, at: Timestamp) -> Vec<SignatureKey> {
    jump_candidates(&doc.state().unwrap(), from, to, at, &Data)
}

/// Exchanges sync messages in both directions until neither side has anything
/// left to send.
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

// ----- Candidates (§4.1) -----

#[test]
fn candidates_are_the_unknown_systems_in_s_that_may_lead_to_ts_class() {
    let mut doc = map();
    let untyped = wormhole_sig(&mut doc, "AAA-001", None);
    let k162 = wormhole_sig(&mut doc, "AAA-002", Some("K162"));
    let to_c5 = wormhole_sig(&mut doc, "AAA-003", Some("H296"));
    wormhole_sig(&mut doc, "AAA-004", Some("B274"));
    add_sig(&mut doc, S, "AAA-005", SignatureGroup::Data, None, t(0));
    add_sig(&mut doc, S, "AAA-006", SignatureGroup::Unknown, None, t(0));
    doc.put_system(&System::new(HS, t(0))).unwrap();
    add_sig(
        &mut doc,
        HS,
        "AAA-007",
        SignatureGroup::Wormhole,
        None,
        t(0),
    );

    assert_eq!(
        candidates(&doc, S, T, t(HOUR)),
        vec![untyped, k162, to_c5],
        "not the one leading to high-sec, nor other groups or systems"
    );
}

#[test]
fn a_claimed_signature_is_no_candidate() {
    let mut doc = map();
    let abc = wormhole_sig(&mut doc, "ABC-123", None);
    let def = wormhole_sig(&mut doc, "DEF-456", None);
    doc.name_unknown_system(&abc, HS, t(0)).unwrap();

    assert_eq!(candidates(&doc, S, T, t(HOUR)), vec![def]);
}

#[test]
fn an_expired_signature_is_no_candidate() {
    let mut doc = map();
    let typed = wormhole_sig(&mut doc, "ABC-123", Some("H296"));
    let untyped = wormhole_sig(&mut doc, "DEF-456", None);

    assert_eq!(
        candidates(&doc, S, T, t(24 * HOUR - 1)),
        vec![typed, untyped]
    );
    assert_eq!(
        candidates(&doc, S, T, t(24 * HOUR)),
        vec![untyped],
        "the H296 lives 24 h exactly"
    );
    doc.report_signature_eol(&untyped, EolStage::Eol4h, t(HOUR))
        .unwrap();
    assert_eq!(
        candidates(&doc, S, T, t(5 * HOUR)),
        vec![typed],
        "4 h after an EOL 4h report"
    );
}

#[test]
fn a_typed_signature_is_no_candidate_when_ts_class_is_unknown() {
    let mut doc = map();
    let untyped = wormhole_sig(&mut doc, "ABC-123", None);
    wormhole_sig(&mut doc, "DEF-456", Some("H296"));
    let unclassed = SystemId(31999999);

    assert_eq!(candidates(&doc, S, unclassed, t(HOUR)), vec![untyped]);
}

#[test]
fn a_type_the_static_data_does_not_know_counts_as_no_type() {
    let mut doc = map();
    let unknown_type = wormhole_sig(&mut doc, "ABC-123", Some("ZZ999"));

    assert_eq!(candidates(&doc, S, T, t(HOUR)), vec![unknown_type]);
}

#[test]
fn a_known_type_whose_far_class_is_unknown_is_no_candidate() {
    let mut doc = map();
    let untyped = wormhole_sig(&mut doc, "ABC-123", None);
    wormhole_sig(&mut doc, "DEF-456", Some("Q003"));

    assert_eq!(
        candidates(&doc, S, T, t(HOUR)),
        vec![untyped],
        "only no type, a K162, or a type leading to T's class"
    );
}

// ----- A hand-set class (#171) -----

fn set_class(doc: &mut MapDocument, key: &SignatureKey, class: TargetClass) {
    doc.set_signature_class(key, Some(class)).unwrap();
}

#[test]
fn an_untyped_signature_with_a_hand_set_class_is_a_candidate_only_into_that_class() {
    let mut doc = map();
    let to_c5 = wormhole_sig(&mut doc, "ABC-123", None);
    set_class(&mut doc, &to_c5, TargetClass::Wormhole(5));

    assert_eq!(candidates(&doc, S, T, t(HOUR)), vec![to_c5]);
    assert_eq!(candidates(&doc, S, HS, t(HOUR)), vec![]);
}

#[test]
fn a_k162_with_a_hand_set_class_is_a_candidate_only_into_that_class() {
    let mut doc = map();
    let k162 = wormhole_sig(&mut doc, "ABC-123", Some("K162"));
    set_class(&mut doc, &k162, TargetClass::HighSec);

    assert_eq!(candidates(&doc, S, HS, t(HOUR)), vec![k162]);
    assert_eq!(candidates(&doc, S, T, t(HOUR)), vec![]);
}

#[test]
fn a_hole_types_class_wins_over_a_hand_set_one_until_the_type_is_cleared() {
    let mut doc = map();
    let abc = wormhole_sig(&mut doc, "ABC-123", Some("H296"));
    set_class(&mut doc, &abc, TargetClass::HighSec);

    assert_eq!(
        candidates(&doc, S, T, t(HOUR)),
        vec![abc],
        "H296 leads to C5"
    );
    assert_eq!(candidates(&doc, S, HS, t(HOUR)), vec![]);

    doc.set_signature_hole(&abc, None).unwrap();
    assert_eq!(candidates(&doc, S, HS, t(HOUR)), vec![abc]);
    assert_eq!(candidates(&doc, S, T, t(HOUR)), vec![]);
}

#[test]
fn a_hand_set_class_does_not_change_when_a_signature_expires() {
    let mut doc = map();
    let abc = wormhole_sig(&mut doc, "ABC-123", None);
    set_class(&mut doc, &abc, TargetClass::Wormhole(5));

    assert_eq!(
        candidates(&doc, S, T, t(48 * HOUR - 1)),
        vec![abc],
        "still the longest lifetime of any type"
    );
    assert_eq!(candidates(&doc, S, T, t(48 * HOUR)), vec![]);
}

// ----- The jump's edit (§4.2, 4.4, 4.5) -----

#[test]
fn a_jump_with_exactly_one_candidate_names_it_the_system_jumped_to() {
    let setup = || {
        let mut doc = map();
        let abc = wormhole_sig(&mut doc, "ABC-123", Some("H296"));
        doc.report_signature_mass(&abc, MassState::Reduced, t(10))
            .unwrap();
        wormhole_sig(&mut doc, "DEF-456", Some("B274"));
        (doc, abc)
    };
    let (mut named, abc) = setup();
    named.name_unknown_system(&abc, T, t(HOUR)).unwrap();
    let (mut doc, _) = setup();

    let id = doc.map_jump(S, T, t(HOUR), &Data).unwrap().connection;

    assert_eq!(id, ConnectionId::founded(S, T, abc).unwrap());
    assert_eq!(
        doc.state().unwrap(),
        named.state().unwrap(),
        "the same edit as naming it T"
    );
    assert!(
        !doc.state()
            .unwrap()
            .connections
            .contains_key(&ConnectionId::new(S, T).unwrap()),
        "no bare connection"
    );
}

#[test]
fn a_jump_with_no_candidate_maps_a_plain_connection() {
    let mut doc = map();
    let def = wormhole_sig(&mut doc, "DEF-456", Some("B274"));

    let id = doc.map_jump(S, T, t(HOUR), &Data).unwrap().connection;

    assert_eq!(id, ConnectionId::new(S, T).unwrap());
    let state = doc.state().unwrap();
    assert_eq!(state.connections.len(), 1);
    assert_eq!(state.connections[&id].first_seen, t(HOUR));
    assert!(state.systems.contains_key(&T));
    assert_eq!(
        candidates(&doc, S, HS, t(HOUR)),
        vec![def],
        "claims nothing"
    );
}

#[test]
fn a_jump_with_several_candidates_maps_a_plain_connection_and_claims_nothing() {
    let mut doc = map();
    let abc = wormhole_sig(&mut doc, "ABC-123", None);
    let def = wormhole_sig(&mut doc, "DEF-456", Some("K162"));

    let mapped = doc.map_jump(S, T, t(HOUR), &Data).unwrap();

    assert_eq!(mapped.connection, ConnectionId::new(S, T).unwrap());
    assert!(!mapped.was_connected);
    assert_eq!(doc.state().unwrap().connections.len(), 1);
    assert_eq!(candidates(&doc, S, T, t(HOUR)), vec![abc, def]);
}

#[test]
fn a_jump_between_connected_systems_resolves_nothing() {
    let mut doc = map();
    doc.put_system(&System::new(T, t(0))).unwrap();
    let bare = doc.add_connection(S, T, t(5)).unwrap();
    let abc = wormhole_sig(&mut doc, "ABC-123", None);

    let mapped = doc.map_jump(S, T, t(HOUR), &Data).unwrap();

    assert_eq!(mapped.connection, bare);
    assert!(mapped.was_connected);
    let state = doc.state().unwrap();
    assert_eq!(state.connections.len(), 1);
    assert_eq!(state.connections[&bare].first_seen, t(5));
    assert_eq!(candidates(&doc, S, T, t(HOUR)), vec![abc]);
}

#[test]
fn jumping_back_through_a_resolved_hole_writes_nothing() {
    let mut doc = map();
    let abc = wormhole_sig(&mut doc, "ABC-123", None);
    let keyed = doc.map_jump(S, T, t(HOUR), &Data).unwrap().connection;
    let far = add_sig(&mut doc, T, "XYZ-999", SignatureGroup::Wormhole, None, t(0));

    let before = doc.state().unwrap();

    let id = doc.map_jump(T, S, t(2 * HOUR), &Data).unwrap().connection;

    assert_eq!(id, keyed);
    assert_eq!(keyed.founding_signature(), Some(&abc));
    assert_eq!(doc.state().unwrap(), before, "nothing written");
    assert_eq!(
        candidates(&doc, T, S, t(2 * HOUR)),
        vec![far],
        "still unclaimed"
    );
}

#[test]
fn two_members_in_the_same_state_make_identical_edits_for_the_same_jump() {
    let mut a = map();
    wormhole_sig(&mut a, "ABC-123", Some("H296"));
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);

    let from_a = a.map_jump(S, T, t(HOUR), &Data).unwrap().connection;
    let from_b = b.map_jump(S, T, t(HOUR), &Data).unwrap().connection;

    assert_eq!(from_a, from_b);
    assert_eq!(a.state().unwrap(), b.state().unwrap());
    sync(&mut a, &mut b);
    let state = a.state().unwrap();
    assert_eq!(state, b.state().unwrap());
    assert_eq!(state.connections.len(), 1, "one hole after they sync");
}

// ----- When a connection is dead (D26 of #745) -----

/// A map with the bare connection S–T, first seen at 0, on it.
fn joined() -> (MapDocument, ConnectionId) {
    let mut doc = map();
    doc.put_system(&System::new(T, t(0))).unwrap();
    let bare = doc.add_connection(S, T, t(0)).unwrap();
    (doc, bare)
}

fn connection(doc: &MapDocument, id: ConnectionId) -> Connection {
    doc.state().unwrap().connections[&id].clone()
}

#[test]
fn a_connection_dies_when_its_estimate_or_its_eol_report_says() {
    let (mut doc, bare) = joined();
    doc.set_hole_type(bare, S, Some(&hole("H296"))).unwrap();
    assert_eq!(dies_at(&connection(&doc, bare), &Data), t(24 * HOUR));

    // The report wins over the type, whether that is earlier or later.
    doc.report_eol(bare, EolStage::Eol4h, t(HOUR)).unwrap();
    assert_eq!(dies_at(&connection(&doc, bare), &Data), t(5 * HOUR));
    doc.report_eol(bare, EolStage::Eol1h, t(30 * HOUR)).unwrap();
    assert_eq!(dies_at(&connection(&doc, bare), &Data), t(31 * HOUR));
}

#[test]
fn a_connection_of_unknown_type_dies_once_it_has_outlived_every_type() {
    let (mut doc, bare) = joined();
    assert_eq!(dies_at(&connection(&doc, bare), &Data), t(48 * HOUR));

    doc.report_eol(bare, EolStage::Eol4h, t(HOUR)).unwrap();
    assert_eq!(dies_at(&connection(&doc, bare), &Data), t(5 * HOUR));
}

#[test]
fn a_collapsed_connection_dies_when_it_would_have_without_that_report() {
    let (mut untyped, bare) = joined();
    untyped.mark_collapsed(bare, t(HOUR)).unwrap();
    assert_eq!(dies_at(&connection(&untyped, bare), &Data), t(48 * HOUR));

    let (mut typed, bare) = joined();
    typed.set_hole_type(bare, S, Some(&hole("H296"))).unwrap();
    typed.mark_collapsed(bare, t(HOUR)).unwrap();
    assert_eq!(dies_at(&connection(&typed, bare), &Data), t(24 * HOUR));

    let (mut reported, bare) = joined();
    reported.report_eol(bare, EolStage::Eol4h, t(HOUR)).unwrap();
    reported.mark_collapsed(bare, t(2 * HOUR)).unwrap();
    assert_eq!(dies_at(&connection(&reported, bare), &Data), t(5 * HOUR));
}

#[test]
fn a_merged_hole_dies_as_the_one_hole_it_is_shown_as() {
    let (mut doc, bare) = joined();
    let abc = add_sig(
        &mut doc,
        S,
        "ABC-123",
        SignatureGroup::Wormhole,
        Some("H296"),
        t(10 * HOUR),
    );
    let keyed = doc.name_unknown_system(&abc, T, t(10 * HOUR)).unwrap();
    let dies = |doc: &MapDocument, id| {
        let state = doc.state().unwrap();
        dies_at(&hole_of(&state, &state.connections[&id]), &Data)
    };

    // The type of the one entry, from when the other was first seen.
    assert_eq!([bare, keyed].map(|id| dies(&doc, id)), [t(24 * HOUR); 2]);

    // Reported on either entry, though merging edits leave it on one.
    doc.report_eol(bare, EolStage::Eol4h, t(23 * HOUR)).unwrap();
    assert_eq!([bare, keyed].map(|id| dies(&doc, id)), [t(27 * HOUR); 2]);
}

// ----- A jump over a dead connection (D27 and D28 of #745) -----

/// A signature in `system`, claimed for `connection`.
fn claimed_sig(
    doc: &mut MapDocument,
    connection: ConnectionId,
    system: SystemId,
    id: &str,
) -> SignatureKey {
    let key = add_sig(doc, system, id, SignatureGroup::Wormhole, None, t(0));
    doc.claim_signature(connection, &key).unwrap();
    key
}

fn on_map(doc: &MapDocument) -> Vec<ConnectionId> {
    let state = doc.state().unwrap();
    connections_on_map(&state).map(|c| c.id).collect()
}

#[test]
fn a_jump_over_a_dead_bare_connection_starts_it_afresh_without_its_signatures() {
    let (mut doc, bare) = joined();
    claimed_sig(&mut doc, bare, S, "ABC-123");
    claimed_sig(&mut doc, bare, T, "XYZ-999");
    doc.set_hole_type(bare, S, Some(&hole("H296"))).unwrap();
    doc.set_hole_type(bare, T, Some(&hole("K162"))).unwrap();
    doc.report_eol(bare, EolStage::Eol4h, t(20 * HOUR)).unwrap();
    doc.report_mass(bare, MassState::Critical, t(HOUR)).unwrap();
    doc.mark_collapsed(bare, t(21 * HOUR)).unwrap();

    let mapped = doc.map_jump(S, T, t(24 * HOUR), &Data).unwrap();

    assert_eq!(mapped.connection, bare, "the pair's bare ID");
    assert!(!mapped.was_connected);
    let state = doc.state().unwrap();
    assert!(state.signatures.is_empty(), "gone at both ends");
    let (mut fresh, _) = joined();
    fresh.set_first_seen(bare, t(24 * HOUR)).unwrap();
    assert_eq!(state.connections, fresh.state().unwrap().connections);
}

#[test]
fn a_jump_over_only_dead_connections_leaves_one_new_hole() {
    // A bare entry and two signature-keyed ones, which the view doesn't merge.
    let (mut doc, bare) = joined();
    for id in ["ABC-123", "DEF-456"] {
        let key = wormhole_sig(&mut doc, id, None);
        let keyed = doc.name_unknown_system(&key, T, t(0)).unwrap();
        claimed_sig(&mut doc, keyed, T, id);
    }
    assert_eq!(on_map(&doc).len(), 3);

    let mapped = doc.map_jump(T, S, t(48 * HOUR), &Data).unwrap();

    assert!(!mapped.was_connected);
    assert_eq!(on_map(&doc), [bare]);
    assert_eq!(connection(&doc, bare).first_seen, t(48 * HOUR));
    assert!(doc.state().unwrap().signatures.is_empty());
}

#[test]
fn a_dead_merged_hole_is_replaced_whole() {
    // The bare entry has yet to die by itself, but the hole is as old as the
    // other one.
    let (mut doc, bare) = joined();
    let abc = wormhole_sig(&mut doc, "ABC-123", Some("H296"));
    let keyed = doc.name_unknown_system(&abc, T, t(0)).unwrap();
    doc.set_first_seen(bare, t(20 * HOUR)).unwrap();

    let before = doc.state().unwrap();
    assert!(
        doc.map_jump(S, T, t(24 * HOUR - 1), &Data)
            .unwrap()
            .was_connected
    );
    assert_eq!(doc.state().unwrap(), before);

    let mapped = doc.map_jump(S, T, t(24 * HOUR), &Data).unwrap();
    assert_eq!((mapped.connection, mapped.was_connected), (bare, false));
    assert_eq!(on_map(&doc), [bare]);
    assert_eq!(
        connection(&doc, keyed).removed_at,
        Some(t(24 * HOUR)),
        "removed at the jump"
    );
}

#[test]
fn the_jump_resolves_an_unknown_system_but_never_a_dead_connections_signature() {
    let dead = |doc: &mut MapDocument| {
        let abc = wormhole_sig(doc, "ABC-123", None);
        doc.name_unknown_system(&abc, T, t(0)).unwrap()
    };
    // The dead one's signature is the only one: a plain connection.
    let mut doc = map();
    dead(&mut doc);
    let mapped = doc.map_jump(S, T, t(48 * HOUR), &Data).unwrap();
    assert_eq!(mapped.connection, ConnectionId::new(S, T).unwrap());
    assert!(doc.state().unwrap().signatures.is_empty());

    // Beside another one, that is the only candidate.
    let mut doc = map();
    dead(&mut doc);
    let new = add_sig(
        &mut doc,
        S,
        "NEW-001",
        SignatureGroup::Wormhole,
        None,
        t(47 * HOUR),
    );
    let mapped = doc.map_jump(S, T, t(48 * HOUR), &Data).unwrap();
    assert_eq!(mapped.connection, ConnectionId::founded(S, T, new).unwrap());
    assert_eq!(on_map(&doc), [mapped.connection]);
    assert_eq!(
        doc.state().unwrap().signatures.keys().collect::<Vec<_>>(),
        [&new]
    );
}

#[test]
fn a_signature_that_another_connection_claims_too_outlives_the_dead_one() {
    let (mut doc, bare) = joined();
    doc.put_system(&System::new(HS, t(0))).unwrap();
    let abc = claimed_sig(&mut doc, bare, S, "ABC-123");
    let to_hs = doc.add_connection(S, HS, t(0)).unwrap();
    let claim = Wormhole {
        sig_id: Some(abc.sig_id),
        hole_type: None,
    };
    doc.force_wormhole(to_hs, S, &claim).unwrap();

    doc.map_jump(S, T, t(48 * HOUR), &Data).unwrap();

    let state = doc.state().unwrap();
    assert!(state.signatures.contains_key(&abc));
    assert_eq!(claimants(&state, &abc), [to_hs]);
}

/// EVE-Scout lists a hole for an hour after its natural end (D40 of #745).
#[test]
fn a_dead_import_that_a_jump_replaces_stays_away_while_its_entry_is_the_same() {
    let entry = Entry {
        id: EntryId(1),
        hub: S,
        hub_sig: SigId::parse("ABC-123").unwrap(),
        far: T,
        far_sig: SigId::parse("XYZ-999").unwrap(),
        wh_type: hole("H296"),
        exits_outward: true,
        created_at: t(0),
        updated_at: t(0),
        expires_at: t(25 * HOUR),
        lifetime: Duration::from_secs(24 * 3600),
    };
    let import = entry.connection_id();
    let mut doc = map();
    let online = BTreeSet::from([S]);
    doc.import_eve_scout(std::slice::from_ref(&entry), &online, t(HOUR))
        .unwrap();
    assert_eq!(on_map(&doc), [import]);

    let mapped = doc.map_jump(S, T, t(24 * HOUR), &Data).unwrap();

    assert!(!mapped.was_connected);
    assert_eq!(on_map(&doc), [ConnectionId::new(S, T).unwrap()]);
    assert_eq!(connection(&doc, import).removed_at, Some(t(24 * HOUR)));
    assert!(doc.state().unwrap().signatures.is_empty());

    let before = doc.heads();
    doc.import_eve_scout(std::slice::from_ref(&entry), &online, t(24 * HOUR))
        .unwrap();
    doc.retire_eve_scout(&Data, t(24 * HOUR), None).unwrap();
    assert_eq!(doc.heads(), before);
}

#[test]
fn a_jump_through_a_connection_that_is_not_dead_writes_nothing() {
    // H296 beside others that are dead by then, collapsed or not. The jump
    // could resolve NEW-001 if it were a new hole.
    let at = t(48 * HOUR);
    for is_collapsed in [false, true] {
        let (mut doc, _) = joined();
        let old = wormhole_sig(&mut doc, "OLD-001", None);
        doc.name_unknown_system(&old, T, t(0)).unwrap();
        let abc = add_sig(
            &mut doc,
            S,
            "ABC-123",
            SignatureGroup::Wormhole,
            Some("H296"),
            t(25 * HOUR),
        );
        let alive = doc.name_unknown_system(&abc, T, t(25 * HOUR)).unwrap();
        if is_collapsed {
            doc.mark_collapsed(alive, t(26 * HOUR)).unwrap();
        }
        add_sig(&mut doc, S, "NEW-001", SignatureGroup::Wormhole, None, at);
        let (before, heads) = (doc.state().unwrap(), doc.heads());

        for (from, to) in [(S, T), (T, S)] {
            let mapped = doc.map_jump(from, to, at, &Data).unwrap();
            assert_eq!((mapped.connection, mapped.was_connected), (alive, true));
        }

        assert_eq!(doc.state().unwrap(), before);
        assert_eq!(doc.heads(), heads, "no history either");
    }
}

/// Whether a connection is dead goes by when the jump was, not by what was
/// reported or happened until it is written.
#[test]
fn a_jump_written_late_goes_by_when_it_was() {
    let (mut doc, bare) = joined();
    doc.set_hole_type(bare, S, Some(&hole("H296"))).unwrap();
    // A later jump is written first.
    doc.map_jump(S, HS, t(30 * HOUR), &Data).unwrap();

    let mapped = doc.map_jump(S, T, t(24 * HOUR - 1), &Data).unwrap();

    assert_eq!((mapped.connection, mapped.was_connected), (bare, true));
    assert_eq!(connection(&doc, bare).first_seen, t(0));
}

/// An end that an earlier version marked removed keeps its connections off the
/// map until the jump brings it back.
#[test]
fn a_dead_connection_that_the_jump_brings_back_is_replaced_too() {
    let (mut doc, bare) = joined();
    let abc = claimed_sig(&mut doc, bare, S, "ABC-123");
    doc.mark_system_removed(T, t(HOUR)).unwrap();

    let mapped = doc.map_jump(S, T, t(48 * HOUR), &Data).unwrap();

    assert_eq!((mapped.connection, mapped.was_connected), (bare, false));
    let fresh = connection(&doc, bare);
    assert_eq!(fresh.first_seen, t(48 * HOUR));
    assert_eq!(fresh.wormhole_in(S).unwrap().sig_id, None);
    assert!(!doc.state().unwrap().signatures.contains_key(&abc));
}

#[test]
fn two_members_replace_a_dead_connection_alike() {
    let (mut a, bare) = joined();
    let abc = wormhole_sig(&mut a, "ABC-123", None);
    a.name_unknown_system(&abc, T, t(0)).unwrap();
    claimed_sig(&mut a, bare, T, "XYZ-999");
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);

    let from_a = a.map_jump(S, T, t(48 * HOUR), &Data).unwrap();
    let from_b = b.map_jump(S, T, t(48 * HOUR), &Data).unwrap();

    assert_eq!(from_a, from_b);
    let written = a.state().unwrap();
    assert_eq!(written, b.state().unwrap());
    sync(&mut a, &mut b);
    assert_eq!(a.state().unwrap(), written, "one hole after they sync");
    assert_eq!(b.state().unwrap(), written);
    assert_eq!(on_map(&a), [bare]);
}

// ----- Claim suggestions (§6.5) -----

fn suggestions(
    doc: &MapDocument,
    system: SystemId,
    at: Timestamp,
) -> Vec<(ConnectionId, Vec<SignatureKey>)> {
    claim_suggestions(&doc.state().unwrap(), system, at, &Data)
}

#[test]
fn an_unclaimed_end_is_suggested_the_candidates_leading_to_the_far_class() {
    let mut doc = map();
    doc.put_system(&System::new(T, t(0))).unwrap();
    let bare = doc.add_connection(S, T, t(5)).unwrap();
    let untyped = wormhole_sig(&mut doc, "AAA-001", None);
    let k162 = wormhole_sig(&mut doc, "AAA-002", Some("K162"));
    let to_c5 = wormhole_sig(&mut doc, "AAA-003", Some("H296"));
    wormhole_sig(&mut doc, "AAA-004", Some("B274"));
    add_sig(&mut doc, S, "AAA-005", SignatureGroup::Data, None, t(0));

    assert_eq!(
        suggestions(&doc, S, t(HOUR)),
        vec![(bare, vec![untyped, k162, to_c5])]
    );
}

#[test]
fn a_hand_set_class_narrows_claim_suggestions() {
    let mut doc = map();
    doc.put_system(&System::new(T, t(0))).unwrap();
    let bare = doc.add_connection(S, T, t(5)).unwrap();
    let to_c5 = wormhole_sig(&mut doc, "AAA-001", None);
    let to_hs = wormhole_sig(&mut doc, "AAA-002", None);
    set_class(&mut doc, &to_c5, TargetClass::Wormhole(5));
    set_class(&mut doc, &to_hs, TargetClass::HighSec);

    assert_eq!(suggestions(&doc, S, t(HOUR)), vec![(bare, vec![to_c5])]);
}

#[test]
fn an_end_with_a_sig_claimed_or_founded_gets_no_suggestion() {
    let mut doc = map();
    doc.put_system(&System::new(T, t(0))).unwrap();
    doc.put_system(&System::new(HS, t(0))).unwrap();
    let bare = doc.add_connection(S, T, t(5)).unwrap();
    let abc = wormhole_sig(&mut doc, "ABC-123", None);
    let def = wormhole_sig(&mut doc, "DEF-456", None);
    doc.claim_signature(bare, &abc).unwrap();
    doc.name_unknown_system(&def, HS, t(5)).unwrap();
    let free = wormhole_sig(&mut doc, "GHI-789", None);

    assert_eq!(doc.state().unwrap().connections.len(), 2);
    assert_eq!(
        suggestions(&doc, S, t(HOUR)),
        vec![],
        "{free:?} is a candidate, but no end in S is unclaimed"
    );
}

#[test]
fn a_removed_connection_gets_no_suggestion() {
    let mut doc = map();
    doc.put_system(&System::new(T, t(0))).unwrap();
    let bare = doc.add_connection(S, T, t(5)).unwrap();
    wormhole_sig(&mut doc, "ABC-123", None);
    doc.mark_connection_removed(bare, t(10)).unwrap();

    assert_eq!(suggestions(&doc, S, t(HOUR)), vec![]);
}

#[test]
fn a_hole_the_view_merges_is_suggested_once_under_its_signature_keyed_id() {
    let mut doc = map();
    doc.put_system(&System::new(T, t(0))).unwrap();
    doc.add_connection(S, T, t(5)).unwrap();
    let far = add_sig(&mut doc, T, "XYZ-999", SignatureGroup::Wormhole, None, t(0));
    let keyed = doc.name_unknown_system(&far, S, t(5)).unwrap();
    let abc = wormhole_sig(&mut doc, "ABC-123", None);

    assert_eq!(suggestions(&doc, S, t(HOUR)), vec![(keyed, vec![abc])]);
    assert_eq!(
        suggestions(&doc, T, t(HOUR)),
        vec![],
        "T's end holds the founding signature"
    );
}

#[test]
fn a_conflicted_signature_is_never_suggested() {
    let mut a = map();
    a.put_system(&System::new(T, t(0))).unwrap();
    a.put_system(&System::new(HS, t(0))).unwrap();
    let to_t = a.add_connection(S, T, t(5)).unwrap();
    let to_hs = a.add_connection(S, HS, t(5)).unwrap();
    let abc = wormhole_sig(&mut a, "ABC-123", None);
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    a.claim_signature(to_t, &abc).unwrap();
    b.claim_signature(to_hs, &abc).unwrap();
    sync(&mut a, &mut b);
    let third = SystemId(31000003);
    a.put_system(&System::new(third, t(0))).unwrap();
    a.add_connection(S, third, t(5)).unwrap();

    assert_eq!(suggestions(&a, S, t(HOUR)), vec![]);
}
