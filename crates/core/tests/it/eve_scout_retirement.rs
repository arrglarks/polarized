//! Retiring imported connections whose entry has left EVE-Scout's feed
//! (spec #131 §7, #236): by the map's own clock, or by absence from a
//! newer-generated copy, with ADR 0011's boundary, and converging between
//! members.

use std::collections::BTreeSet;
use std::time::Duration;

use polarized_core::{
    ActorId, ConnectionId, Entry, EntryId, HoleType, HoleTypeInfo, HoleTypes, Homes, Listed,
    Listings, MapDocument, MapId, MapName, PeerSyncState, Retire, ScanGroup, SigId, Signature,
    SignatureGroup, SignatureKey, System, SystemId, Timestamp, Wormhole, claimed_by, is_claimed,
};

const MAP: MapId = MapId([9; 16]);
/// The systems with an online character in them, while there are none.
static NOBODY: BTreeSet<SystemId> = BTreeSet::new();
const HOME: SystemId = SystemId(31000123);
const J1: SystemId = SystemId(31000200);
const J2: SystemId = SystemId(31000300);
const J3: SystemId = SystemId(31000400);
const THERA: SystemId = SystemId(31000005);

const HOUR: i64 = 3_600_000;

/// When the entries are imported: every one is live, and none expired by
/// the clock.
const IMPORTED: Timestamp = Timestamp(2 * HOUR);

/// Created at 1 000 with a 16 h Q063: the map's clock expires it here.
const EXPIRES: Timestamp = Timestamp(1_000 + 16 * HOUR);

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

fn dismissed_at(doc: &MapDocument, id: ConnectionId) -> Option<Timestamp> {
    doc.state().unwrap().connections[&id].source_dismissed_at
}

fn system_removed_at(doc: &MapDocument, id: SystemId) -> Option<Timestamp> {
    doc.state().unwrap().systems[&id].removed_at
}

/// What this installation has seen: one copy listing `entries`, generated
/// at `at`.
fn seen(at: Timestamp, entries: &[Entry]) -> Listings {
    let mut listings = Listings::default();
    listings.record(at, entries);
    listings
}

#[test]
fn an_import_expired_by_the_clock_is_retired_at_its_expiry_instant_with_no_copy() {
    let (mut a, _, e) = two_members();

    // The map loads long after the hole expired, before any fetch.
    let retired = a
        .retire_eve_scout(&Holes, t(EXPIRES.0 + 30 * HOUR), None)
        .unwrap();

    let id = e.connection_id();
    assert_eq!(retired.len(), 1);
    assert_eq!(retired[0].connection, id);
    assert_eq!(retired[0].at, EXPIRES);
    assert_eq!(retired[0].why, Retire::Expired);
    assert_eq!(removed_at(&a, id), Some(EXPIRES));
    assert_eq!(dismissed_at(&a, id), Some(EXPIRES));
    assert_eq!(
        system_removed_at(&a, THERA),
        Some(EXPIRES),
        "Thera only the import reached goes with it"
    );
    assert_eq!(system_removed_at(&a, J1), None, "the home reaches J1");
}

#[test]
fn a_live_import_with_no_copy_is_left_alone() {
    let (mut a, _, _) = two_members();
    let before = a.heads();

    let retired = a.retire_eve_scout(&Holes, t(EXPIRES.0 - 1), None).unwrap();

    assert!(retired.is_empty());
    assert_eq!(a.heads(), before, "nothing is written");
}

#[test]
fn an_import_missing_from_a_newer_copy_is_retired_at_its_generation_time() {
    let (mut a, _, e) = two_members();
    let mut listings = seen(t(3 * HOUR), std::slice::from_ref(&e));
    let other = entry(2, "THE-002", J2, "JJJ-002");
    listings.record(t(4 * HOUR), std::slice::from_ref(&other));

    let retired = a
        .retire_eve_scout(&Holes, t(4 * HOUR + 60_000), Some((t(4 * HOUR), &listings)))
        .unwrap();

    let id = e.connection_id();
    assert_eq!(retired.len(), 1);
    assert_eq!(retired[0].why, Retire::Absent);
    assert_eq!(removed_at(&a, id), Some(t(4 * HOUR)));
    assert_eq!(dismissed_at(&a, id), Some(t(4 * HOUR)));
}

#[test]
fn an_import_whose_entry_a_newer_copy_lists_but_skips_is_not_retired_by_absence() {
    let (mut a, _, e) = two_members();
    let mut listings = seen(t(3 * HOUR), std::slice::from_ref(&e));
    // A newer copy lists the entry under its id, but with a far system
    // the static data doesn't know: it names no connection of the map.
    let skipped = Listed {
        id: Some(e.id),
        connection: None,
    };
    listings.record(t(4 * HOUR), [skipped]);
    let before = a.heads();

    let retired = a
        .retire_eve_scout(&Holes, t(4 * HOUR + 60_000), Some((t(4 * HOUR), &listings)))
        .unwrap();

    assert!(retired.is_empty());
    assert_eq!(a.heads(), before);
}

#[test]
fn an_older_copy_missing_an_import_retires_nothing() {
    let (mut a, _, e) = two_members();
    let mut listings = seen(t(4 * HOUR), std::slice::from_ref(&e));
    // A stale CDN copy, generated before the one that listed it.
    let other = entry(2, "THE-002", J2, "JJJ-002");
    listings.record(t(3 * HOUR), std::slice::from_ref(&other));
    let before = a.heads();

    let retired = a
        .retire_eve_scout(&Holes, t(5 * HOUR), Some((t(3 * HOUR), &listings)))
        .unwrap();

    assert!(retired.is_empty());
    assert_eq!(a.heads(), before);
}

#[test]
fn absence_unseen_by_this_installation_counts_only_an_hour_after_first_seen() {
    let (mut a, _, e) = two_members();
    let other = entry(2, "THE-002", J2, "JJJ-002");
    // First seen at 1 000: a copy generated before 1 h after it retires
    // nothing, as the entry may not have been published yet.
    let early = seen(t(HOUR), std::slice::from_ref(&other));
    let retired = a
        .retire_eve_scout(&Holes, t(2 * HOUR), Some((t(HOUR), &early)))
        .unwrap();
    assert!(retired.is_empty());

    let late = seen(t(HOUR + 1_000), std::slice::from_ref(&other));
    a.retire_eve_scout(&Holes, t(2 * HOUR), Some((t(HOUR + 1_000), &late)))
        .unwrap();
    assert_eq!(removed_at(&a, e.connection_id()), Some(t(HOUR + 1_000)));
}

#[test]
fn a_stale_copy_still_listing_a_retired_import_does_not_bring_it_back() {
    let (mut a, _, e) = two_members();
    a.retire_eve_scout(&Holes, t(EXPIRES.0 + HOUR), None)
        .unwrap();
    let before = a.heads();

    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, t(EXPIRES.0 - HOUR))
        .unwrap();

    assert_eq!(a.heads(), before);
    assert_eq!(removed_at(&a, e.connection_id()), Some(EXPIRES));
}

#[test]
fn what_members_mapped_beyond_an_import_goes_with_it_unless_a_home_reaches_it() {
    let (mut a, _, e) = two_members();
    // Another import from Thera into J2, and a member's hole J2–J3.
    let into_j2 = Entry {
        expires_at: t(100 * HOUR),
        created_at: t(10 * HOUR),
        ..entry(2, "THE-002", J2, "JJJ-002")
    };
    a.import_eve_scout(std::slice::from_ref(&into_j2), &NOBODY, t(11 * HOUR))
        .unwrap();
    a.put_system(&System::new(J3, t(10))).unwrap();
    a.add_connection(J2, J3, t(10)).unwrap();

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    // Thera–J1 went: Thera, the Thera–J2 import, J2 and J3 no longer reach a
    // home.
    let state = a.state().unwrap();
    for system in [THERA, J2, J3] {
        assert_eq!(state.systems[&system].removed_at, Some(EXPIRES), "{system}");
    }
    let collateral = &state.connections[&into_j2.connection_id()];
    assert_eq!(collateral.removed_at, Some(EXPIRES));
    assert_eq!(
        collateral.source_dismissed_at, None,
        "a collateral import isn't dismissed"
    );
    assert_eq!(dismissed_at(&a, e.connection_id()), Some(EXPIRES));
    assert_eq!(state.systems[&J1].removed_at, None);
}

#[test]
fn with_no_home_reached_only_the_import_and_ends_left_bare_go() {
    let mut a = MapDocument::create(MAP, MapName::new("Chain".into()).unwrap(), actor(1));
    a.put_system(&System::new(HOME, t(10))).unwrap();
    a.set_homes(&Homes::new(HOME)).unwrap();
    // An island J1–J2 that the import into J1 touches no home through; it
    // got there while J1 was reached.
    a.put_system(&System::new(J1, t(10))).unwrap();
    let way_in = a.add_connection(HOME, J1, t(10)).unwrap();
    a.put_system(&System::new(J2, t(10))).unwrap();
    a.add_connection(J1, J2, t(10)).unwrap();
    let e = entry(1, "THE-001", J1, "JJJ-001");
    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, IMPORTED)
        .unwrap();
    a.mark_collapsed(way_in, t(3 * HOUR)).unwrap();

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    assert_eq!(removed_at(&a, e.connection_id()), Some(EXPIRES));
    assert_eq!(dismissed_at(&a, e.connection_id()), Some(EXPIRES));
    assert_eq!(
        system_removed_at(&a, THERA),
        Some(EXPIRES),
        "Thera is left with nothing shown"
    );
    assert_eq!(system_removed_at(&a, J1), None, "J1 still has its holes");
    assert_eq!(system_removed_at(&a, J2), None);
}

#[test]
fn a_collapsed_import_is_still_retired_by_absence() {
    let (mut a, _, e) = two_members();
    a.mark_collapsed(e.connection_id(), t(3 * HOUR)).unwrap();
    let other = entry(2, "THE-002", J2, "JJJ-002");
    let listings = seen(t(4 * HOUR), std::slice::from_ref(&other));

    a.retire_eve_scout(&Holes, t(4 * HOUR), Some((t(4 * HOUR), &listings)))
        .unwrap();

    assert_eq!(removed_at(&a, e.connection_id()), Some(t(4 * HOUR)));
}

#[test]
fn a_member_connection_is_never_retired() {
    let (mut a, _, _) = two_members();
    let other = entry(2, "THE-002", J2, "JJJ-002");
    let listings = seen(t(100 * HOUR), std::slice::from_ref(&other));
    let member_hole = ConnectionId::new(HOME, J1).unwrap();

    a.retire_eve_scout(&Holes, t(100 * HOUR), Some((t(100 * HOUR), &listings)))
        .unwrap();

    assert_eq!(removed_at(&a, member_hole), None);
}

#[test]
fn two_members_retiring_the_same_import_converge() {
    let (mut a, mut b, e) = two_members();
    let other = entry(2, "THE-002", J2, "JJJ-002");

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();
    b.retire_eve_scout(
        &Holes,
        t(5 * HOUR),
        Some((
            t(5 * HOUR),
            &seen(t(5 * HOUR), std::slice::from_ref(&other)),
        )),
    )
    .unwrap();
    sync(&mut a, &mut b);

    let merged = a.state().unwrap();
    assert_eq!(merged, b.state().unwrap());
    let c = &merged.connections[&e.connection_id()];
    assert!(c.removed_at.is_some());
    assert_eq!(c.source_dismissed_at, c.removed_at);
    // Neither brings it back, and nothing is left to retire.
    let before = a.heads();
    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();
    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, t(6 * HOUR))
        .unwrap();
    assert_eq!(a.heads(), before);
}

#[test]
fn a_member_removing_an_import_dismisses_it() {
    let (mut a, _, e) = two_members();
    let id = e.connection_id();

    let state = a.state().unwrap();
    let cascade = polarized_core::cascade::cascade_removal(&state, id, None).unwrap();
    a.remove_dismissing(
        &cascade.starts,
        &cascade.removing_connection(&state),
        t(7_000),
    )
    .unwrap();

    assert_eq!(removed_at(&a, id), Some(t(7_000)));
    assert_eq!(dismissed_at(&a, id), Some(t(7_000)));
}

#[test]
fn a_member_re_pointing_an_import_dismisses_it() {
    let (mut a, _, e) = two_members();
    let id = e.connection_id();

    a.repoint_founding(
        &SignatureKey {
            system_id: THERA,
            sig_id: sig("THE-001"),
        },
        polarized_core::Repoint::Unknown,
        t(7_000),
    )
    .unwrap()
    .unwrap();

    assert_eq!(removed_at(&a, id), Some(t(7_000)));
    assert_eq!(dismissed_at(&a, id), Some(t(7_000)));
}

/// The key of signature `id` in Thera.
fn in_thera(id: &str) -> SignatureKey {
    SignatureKey {
        system_id: THERA,
        sig_id: sig(id),
    }
}

/// [`two_members`]' A, with a member's own hole HOME–Thera, so a home
/// still reaches Thera once the import into J1 retires.
fn thera_kept() -> (MapDocument, Entry) {
    let (mut a, _, e) = two_members();
    a.add_connection(HOME, THERA, t(10)).unwrap();
    (a, e)
}

#[test]
fn an_import_retired_by_the_clock_takes_its_hub_signature_from_a_thera_still_shown() {
    let (mut a, e) = thera_kept();
    assert!(
        a.state()
            .unwrap()
            .signatures
            .contains_key(&in_thera("THE-001"))
    );

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    let state = a.state().unwrap();
    assert_eq!(
        state.connections[&e.connection_id()].removed_at,
        Some(EXPIRES)
    );
    assert_eq!(
        state.systems[&THERA].removed_at, None,
        "the home reaches Thera"
    );
    assert!(!state.signatures.contains_key(&in_thera("THE-001")));
}

/// Retires `e` by absence: a copy generated at 4 h lists only another
/// entry.
fn retire_by_absence(a: &mut MapDocument, e: &Entry) {
    let mut listings = seen(t(3 * HOUR), std::slice::from_ref(e));
    let other = entry(2, "THE-002", J2, "JJJ-002");
    listings.record(t(4 * HOUR), std::slice::from_ref(&other));
    a.retire_eve_scout(&Holes, t(4 * HOUR + 60_000), Some((t(4 * HOUR), &listings)))
        .unwrap();
}

#[test]
fn an_import_retired_by_absence_takes_its_hub_signature_from_a_thera_still_shown() {
    let (mut a, e) = thera_kept();

    retire_by_absence(&mut a, &e);

    let state = a.state().unwrap();
    assert_eq!(
        state.connections[&e.connection_id()].removed_at,
        Some(t(4 * HOUR))
    );
    assert_eq!(state.systems[&THERA].removed_at, None);
    assert!(!state.signatures.contains_key(&in_thera("THE-001")));
}

#[test]
fn a_hub_signature_a_member_edited_stays_when_its_import_retires() {
    let (mut a, _) = thera_kept();
    let mut edited = a.state().unwrap().signatures[&in_thera("THE-001")].clone();
    edited.name = Some("Unstable Wormhole".into());
    a.upsert_signature(&edited).unwrap();

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    assert!(
        a.state()
            .unwrap()
            .signatures
            .contains_key(&in_thera("THE-001"))
    );
}

#[test]
fn a_hub_signature_another_shown_connection_claims_stays_when_its_import_retires() {
    let (mut a, _) = thera_kept();
    let mine = ConnectionId::new(HOME, THERA).unwrap();
    a.force_wormhole(
        mine,
        THERA,
        &Wormhole {
            sig_id: Some(sig("THE-001")),
            hole_type: None,
        },
    )
    .unwrap();

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    let state = a.state().unwrap();
    assert!(state.signatures.contains_key(&in_thera("THE-001")));
    assert_eq!(claimed_by(&state, &in_thera("THE-001")), Some(mine));
}

#[test]
fn a_hub_signature_in_a_thera_the_retirement_removes_goes_with_its_system() {
    let (mut a, _, _) = two_members();

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    let state = a.state().unwrap();
    assert_eq!(state.systems[&THERA].removed_at, Some(EXPIRES));
    assert!(
        state.signatures.contains_key(&in_thera("THE-001")),
        "kept with its removed system, as before"
    );
}

#[test]
fn a_relisting_after_retirement_brings_back_the_import_with_its_hub_signature_claimed() {
    let (mut a, e) = thera_kept();
    retire_by_absence(&mut a, &e);

    let relisted = Entry {
        id: EntryId(7),
        created_at: t(5 * HOUR),
        updated_at: t(5 * HOUR),
        expires_at: t(20 * HOUR),
        ..e.clone()
    };
    a.import_eve_scout(std::slice::from_ref(&relisted), &NOBODY, t(5 * HOUR + 1))
        .unwrap();

    let state = a.state().unwrap();
    assert_eq!(state.connections[&e.connection_id()].removed_at, None);
    assert!(state.signatures.contains_key(&in_thera("THE-001")));
    assert_eq!(
        claimed_by(&state, &in_thera("THE-001")),
        Some(e.connection_id())
    );
}

#[test]
fn members_retiring_from_the_same_state_delete_the_same_signatures() {
    let (mut a, e) = thera_kept();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();
    b.retire_eve_scout(&Holes, t(EXPIRES.0 + 5), None).unwrap();

    let (sa, sb) = (a.state().unwrap(), b.state().unwrap());
    assert_eq!(sa.signatures, sb.signatures);
    assert!(!sa.signatures.contains_key(&in_thera("THE-001")));
    sync(&mut a, &mut b);
    assert_eq!(a.state().unwrap(), b.state().unwrap());
    assert_eq!(removed_at(&a, e.connection_id()), Some(EXPIRES));
}

#[test]
fn a_collateral_import_leaves_no_signature_in_a_system_still_shown() {
    const TURNUR: SystemId = SystemId(30002086);
    let mut a = MapDocument::create(MAP, MapName::new("Chain".into()).unwrap(), actor(1));
    a.put_system(&System::new(HOME, t(10))).unwrap();
    a.set_homes(&Homes::new(HOME)).unwrap();
    // The home reaches Thera and J2 through members' holes.
    a.put_system(&System::new(THERA, t(10))).unwrap();
    a.add_connection(HOME, THERA, t(10)).unwrap();
    a.put_system(&System::new(J2, t(10))).unwrap();
    a.add_connection(HOME, J2, t(10)).unwrap();
    // An import from Thera into J1, beyond which a member mapped a hole
    // J1–Turnur.
    let e = entry(1, "THE-001", J1, "JJJ-001");
    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, IMPORTED)
        .unwrap();
    a.put_system(&System::new(TURNUR, t(10))).unwrap();
    a.add_connection(J1, TURNUR, t(10)).unwrap();
    // An import from Turnur into J2, collapsed: J1 and Turnur hang only
    // off the import into J1.
    let from_turnur = Entry {
        hub: TURNUR,
        created_at: t(10 * HOUR),
        expires_at: t(100 * HOUR),
        ..entry(2, "TUR-002", J2, "JJJ-002")
    };
    a.import_eve_scout(std::slice::from_ref(&from_turnur), &NOBODY, t(11 * HOUR))
        .unwrap();
    let collateral = from_turnur.connection_id();
    a.mark_collapsed(collateral, t(12 * HOUR)).unwrap();
    let in_j2 = SignatureKey {
        system_id: J2,
        sig_id: sig("JJJ-002"),
    };
    assert!(a.state().unwrap().signatures.contains_key(&in_j2));

    let retired = a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    assert_eq!(retired.len(), 1, "only the import into J1 expired");
    let state = a.state().unwrap();
    assert_eq!(state.connections[&collateral].removed_at, Some(EXPIRES));
    assert_eq!(state.systems[&TURNUR].removed_at, Some(EXPIRES));
    assert_eq!(state.systems[&J2].removed_at, None, "the home reaches J2");
    assert!(!state.signatures.contains_key(&in_j2));
    assert!(!state.signatures.contains_key(&in_thera("THE-001")));
}

#[test]
fn a_hub_signature_pasted_after_the_retirement_mark_stays_as_an_unknown_system() {
    let (mut a, e) = thera_kept();
    // A member pastes THE-001 again after the copy that left the import out
    // was generated, but before this member writes the retirement.
    let mut pasted = a.state().unwrap().signatures[&in_thera("THE-001")].clone();
    a.remove_signature(&in_thera("THE-001")).unwrap();
    pasted.created_at = t(4 * HOUR + 30_000);
    pasted.updated_at = t(4 * HOUR + 30_000);
    a.upsert_signature(&pasted).unwrap();

    retire_by_absence(&mut a, &e);

    let state = a.state().unwrap();
    assert_eq!(
        state.connections[&e.connection_id()].removed_at,
        Some(t(4 * HOUR))
    );
    assert!(state.signatures.contains_key(&in_thera("THE-001")));
    assert!(
        !is_claimed(&state, &in_thera("THE-001")),
        "the removed import's claim lapsed: it leads to an unknown system"
    );
}

#[test]
fn a_new_hole_to_a_system_an_expired_import_took_is_imported() {
    // The new hole is scouted before or after the old one expires.
    for scouted in [EXPIRES.0 - HOUR, EXPIRES.0 + HOUR] {
        let (mut a, _, _) = two_members();
        let old = entry(2, "THE-002", J2, "JJJ-002");
        a.import_eve_scout(&[old], &NOBODY, IMPORTED).unwrap();
        // A later hole from Thera into the chain keeps Thera reached.
        let into_j1 = Entry {
            created_at: t(10 * HOUR),
            updated_at: t(10 * HOUR),
            expires_at: t(27 * HOUR),
            ..entry(3, "THE-003", J1, "JJJ-003")
        };
        a.import_eve_scout(std::slice::from_ref(&into_j1), &NOBODY, t(11 * HOUR))
            .unwrap();
        a.retire_eve_scout(&Holes, t(EXPIRES.0 + 2 * HOUR), None)
            .unwrap();
        assert_eq!(system_removed_at(&a, J2), Some(EXPIRES));
        assert_eq!(system_removed_at(&a, THERA), None);
        // A member pastes the new hole's signature before scanning it down.
        a.upsert_signature(&Signature {
            system_id: THERA,
            sig_id: sig("THE-004"),
            scan_group: ScanGroup::CosmicSignature,
            group: SignatureGroup::Unknown,
            name: None,
            signal_strength: 0.0,
            created_at: t(EXPIRES.0 + 2 * HOUR),
            updated_at: t(EXPIRES.0 + 2 * HOUR),
            hole_type: None,
            class: None,
            size: None,
            eol: None,
            mass: None,
        })
        .unwrap();

        let new = Entry {
            created_at: t(scouted),
            updated_at: t(scouted),
            expires_at: t(scouted + 17 * HOUR),
            ..entry(4, "THE-004", J2, "JJJ-004")
        };
        let feed = [into_j1, new.clone()];
        a.import_eve_scout(&feed, &NOBODY, t(EXPIRES.0 + 2 * HOUR))
            .unwrap();

        assert_eq!(system_removed_at(&a, J2), None, "scouted at {scouted}");
        assert_eq!(removed_at(&a, new.connection_id()), None);
        let state = a.state().unwrap();
        for key in [new.hub_key(), new.far_key()] {
            assert_eq!(state.signatures[&key].group, SignatureGroup::Wormhole);
            assert_eq!(claimed_by(&state, &key), Some(new.connection_id()));
        }
        let before = a.heads();
        a.import_eve_scout(&feed, &NOBODY, t(EXPIRES.0 + 2 * HOUR))
            .unwrap();
        assert_eq!(a.heads(), before, "imported once");
    }
}
