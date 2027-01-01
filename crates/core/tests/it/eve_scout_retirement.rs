//! Retiring imported connections whose entry has left EVE-Scout's feed
//! (spec #131 §7, #236): by the map's own clock, or by absence from a
//! newer-generated copy. Only the connection goes (D37 of #745), with the
//! signatures it claims that are still as the import wrote them, and members
//! converge.

use std::collections::BTreeSet;
use std::time::Duration;

use polarized_core::{
    ActorId, ConnectionId, Entry, EntryId, HoleType, HoleTypeInfo, HoleTypes, Homes, Listed,
    Listings, MapDocument, MapId, MapName, PeerSyncState, Retire, ScanGroup, SigId, Signature,
    SignatureGroup, SignatureKey, System, SystemId, Timestamp, Wormhole, claimed_by, is_claimed,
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

/// Every system `doc` has marked removed.
fn removed_systems(doc: &MapDocument) -> Vec<SystemId> {
    let state = doc.state().unwrap();
    let removed = state.systems.values().filter(|s| s.removed_at.is_some());
    removed.map(|s| s.id).collect()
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
    assert_eq!(removed_systems(&a), [], "not even Thera, left alone");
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
fn what_lies_beyond_a_retired_import_stays_on_the_map() {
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
    let mapped = a.add_connection(J2, J3, t(10)).unwrap();

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    assert_eq!(removed_at(&a, e.connection_id()), Some(EXPIRES));
    assert_eq!(removed_at(&a, into_j2.connection_id()), None);
    assert_eq!(removed_at(&a, mapped), None);
    assert_eq!(removed_systems(&a), []);
}

#[test]
fn an_import_in_a_hidden_chain_is_followed_and_retired_like_any_other() {
    let (mut a, _, e) = two_members();
    let way_in = ConnectionId::new(HOME, J1).unwrap();
    a.mark_connection_removed(way_in, t(3 * HOUR)).unwrap();
    let hidden = |doc: &MapDocument| {
        let anchored = polarized_core::chains::anchored(&doc.state().unwrap(), &NOBODY);
        !anchored.contains(&THERA) && !anchored.contains(&J1)
    };
    assert!(hidden(&a));

    let edited = Entry {
        far_sig: sig("JJJ-099"),
        updated_at: t(4 * HOUR),
        ..e.clone()
    };
    a.import_eve_scout(&[edited], &NOBODY, t(4 * HOUR)).unwrap();
    let import = &a.state().unwrap().connections[&e.connection_id()];
    assert_eq!(import.wormhole_in(J1).unwrap().sig_id, Some(sig("JJJ-099")));

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();
    assert_eq!(removed_at(&a, e.connection_id()), Some(EXPIRES));
    assert!(a.state().unwrap().signatures.is_empty());
    assert!(hidden(&a), "nothing it wrote shows the chain");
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
    assert!(removed_at(&a, e.connection_id()).is_some());
    // Neither brings it back, and nothing is left to retire.
    let before = a.heads();
    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();
    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, t(6 * HOUR))
        .unwrap();
    assert_eq!(a.heads(), before);
}

#[test]
fn an_import_a_member_set_to_unknown_stays_away() {
    let (mut a, _, e) = two_members();
    a.repoint_founding(
        &e.hub_key(),
        polarized_core::Repoint::Unknown,
        t(7_000),
        &NoData,
    )
    .unwrap()
    .unwrap();
    let before = a.heads();

    a.import_eve_scout(std::slice::from_ref(&e), &NOBODY, IMPORTED)
        .unwrap();

    assert_eq!(a.heads(), before);
    assert_eq!(removed_at(&a, e.connection_id()), Some(t(7_000)));
}

/// The key of signature `id` in Thera.
fn in_thera(id: &str) -> SignatureKey {
    SignatureKey {
        system_id: THERA,
        sig_id: sig(id),
    }
}

/// The signatures on `doc`'s map.
fn signatures(doc: &MapDocument) -> Vec<SignatureKey> {
    doc.state().unwrap().signatures.keys().copied().collect()
}

#[test]
fn an_import_retired_by_the_clock_takes_its_signatures_at_both_ends() {
    let (mut a, _, e) = two_members();
    assert_eq!(signatures(&a), [e.hub_key(), e.far_key()]);

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    assert_eq!(signatures(&a), []);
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
fn an_import_retired_by_absence_takes_its_signatures_at_both_ends() {
    let (mut a, _, e) = two_members();

    retire_by_absence(&mut a, &e);

    assert_eq!(removed_at(&a, e.connection_id()), Some(t(4 * HOUR)));
    assert_eq!(signatures(&a), []);
    assert_eq!(removed_systems(&a), []);
}

#[test]
fn a_signature_a_member_edited_stays_when_its_import_retires() {
    let (_, _, e) = two_members();
    for key in [e.hub_key(), e.far_key()] {
        let (mut a, _, _) = two_members();
        let mut edited = a.state().unwrap().signatures[&key].clone();
        edited.name = Some("Unstable Wormhole".into());
        a.upsert_signature(&edited).unwrap();

        a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

        assert_eq!(signatures(&a), [key], "the other end's still goes");
    }
}

#[test]
fn a_signature_another_connection_on_the_map_claims_stays_when_its_import_retires() {
    for on_map in [true, false] {
        let (mut a, _, e) = two_members();
        let mine = a.add_connection(HOME, THERA, t(10)).unwrap();
        let claim = Wormhole {
            sig_id: Some(e.hub_sig),
            hole_type: None,
        };
        a.force_wormhole(mine, THERA, &claim).unwrap();
        if !on_map {
            a.mark_connection_removed(mine, t(3 * HOUR)).unwrap();
        }

        a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

        if on_map {
            assert_eq!(signatures(&a), [e.hub_key()]);
            assert_eq!(claimed_by(&a.state().unwrap(), &e.hub_key()), Some(mine));
        } else {
            assert_eq!(signatures(&a), [], "a removed connection claims nothing");
        }
    }
}

#[test]
fn the_twin_a_member_jumped_through_goes_with_the_import() {
    let (mut a, _, e) = two_members();
    let twin = a.add_connection(THERA, J1, t(2_000)).unwrap();

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();

    for id in [twin, e.connection_id()] {
        assert_eq!(removed_at(&a, id), Some(EXPIRES), "{id}");
    }
}

#[test]
fn a_relisting_after_retirement_brings_back_the_import_with_its_hub_signature_claimed() {
    let (mut a, _, e) = two_members();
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
fn members_who_know_of_different_characters_retire_the_same() {
    const TURNUR: SystemId = SystemId(30002086);
    let mut a = MapDocument::create(MAP, MapName::new("Chain".into()).unwrap(), actor(1));
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    // Each knows of a character the other doesn't, so each adds another import.
    let from_thera = entry(1, "THE-001", J1, "JJJ-001");
    let from_turnur = Entry {
        hub: TURNUR,
        ..entry(2, "TUR-002", J2, "JJJ-002")
    };
    let feed = [from_thera, from_turnur];
    for (doc, online) in [(&mut a, J1), (&mut b, J2)] {
        doc.import_eve_scout(&feed, &BTreeSet::from([online]), IMPORTED)
            .unwrap();
        assert_eq!(doc.state().unwrap().connections.len(), 1);
    }
    sync(&mut a, &mut b);

    a.retire_eve_scout(&Holes, t(EXPIRES.0 + 1), None).unwrap();
    b.retire_eve_scout(&Holes, t(EXPIRES.0 + 5), None).unwrap();

    let retired = a.state().unwrap();
    assert_eq!(retired.connections, b.state().unwrap().connections);
    assert_eq!(retired.signatures, b.state().unwrap().signatures);
    for e in &feed {
        assert_eq!(removed_at(&a, e.connection_id()), Some(EXPIRES));
    }
    sync(&mut a, &mut b);
    assert_eq!(a.state().unwrap(), b.state().unwrap());
    assert_eq!(removed_systems(&a), []);
}

#[test]
fn a_hub_signature_pasted_after_the_retirement_mark_stays_as_an_unknown_system() {
    let (mut a, _, e) = two_members();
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
        // An earlier version took J2 with the old import.
        a.mark_system_removed(J2, EXPIRES).unwrap();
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

        assert_eq!(removed_systems(&a), [], "scouted at {scouted}");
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
