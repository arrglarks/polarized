//! A signature added again after a cascade removal deleted it: the removed
//! connection that claimed it gives it up, so it stands for an unknown
//! system again and "Leads to" can name where it goes.

use polarized_core::{
    ActorId, ConnectionChoice, ConnectionId, EolStage, Homes, LedTo, MapDocument, MapId, MapName,
    MassState, PeerSyncState, Removal, ScanGroup, SigId, Signature, SignatureGroup, SignatureKey,
    SystemId, Timestamp, is_claimed, signature_cascade, unknown_systems,
};

const H: SystemId = SystemId(31000001);
const S: SystemId = SystemId(31000002);
const T: SystemId = SystemId(31000003);
const U: SystemId = SystemId(31000004);

fn t(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis)
}

fn key(system: SystemId, sig_id: &str) -> SignatureKey {
    SignatureKey {
        system_id: system,
        sig_id: SigId::parse(sig_id).unwrap(),
    }
}

fn wormhole_sig(key: SignatureKey, at: i64) -> Signature {
    Signature {
        system_id: key.system_id,
        sig_id: key.sig_id,
        scan_group: ScanGroup::CosmicSignature,
        group: SignatureGroup::Wormhole,
        name: None,
        signal_strength: 100.0,
        created_at: t(at),
        updated_at: t(at),
        hole_type: None,
        class: None,
        size: None,
        eol: None,
        mass: None,
    }
}

/// Home H – S, S's wormhole signature ABC-123 named as leading to T, and
/// T – U beyond; then ABC-123 removed with its ×, which takes T, U and both
/// connections.
struct Removed {
    doc: MapDocument,
    abc: SignatureKey,
    founded: ConnectionId,
    removed: polarized_core::Removed,
}

fn removed_chain() -> Removed {
    let mut doc = MapDocument::create(
        MapId([4; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(H, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(H)).unwrap();
    doc.add_system(S, t(1_000)).unwrap();
    doc.add_connection(H, S, t(1_000)).unwrap();
    let abc = key(S, "ABC-123");
    doc.upsert_signature(&wormhole_sig(abc, 2_000)).unwrap();
    let founded = doc.name_unknown_system(&abc, T, t(3_000)).unwrap();
    doc.add_system(U, t(3_000)).unwrap();
    doc.add_connection(T, U, t(3_000)).unwrap();

    let cascade = signature_cascade(&doc.state().unwrap(), &abc).unwrap();
    let removed = doc
        .remove(
            &Removal {
                systems: cascade.systems,
                connections: cascade.connections,
                signatures: [abc].into(),
            },
            t(4_000),
        )
        .unwrap();
    Removed {
        doc,
        abc,
        founded,
        removed,
    }
}

#[test]
fn a_removed_signature_added_again_stands_for_an_unknown_system() {
    let mut r = removed_chain();
    assert!(
        is_claimed(&r.doc.state().unwrap(), &r.abc),
        "the removed connection still claims it until it is added again"
    );

    r.doc.upsert_signature(&wormhole_sig(r.abc, 5_000)).unwrap();

    let state = r.doc.state().unwrap();
    assert!(!is_claimed(&state, &r.abc));
    assert!(unknown_systems(&state).any(|s| s.key() == r.abc));
    assert_eq!(
        state.connections[&r.founded].removed_at,
        Some(t(4_000)),
        "the old connection stays removed"
    );
}

#[test]
fn leads_to_on_the_signature_added_again_brings_the_connection_back() {
    let mut r = removed_chain();
    r.doc.upsert_signature(&wormhole_sig(r.abc, 5_000)).unwrap();

    let led = r
        .doc
        .lead_to(&r.abc, T, ConnectionChoice::Decide, t(6_000))
        .unwrap();

    assert_eq!(led, LedTo::Founded(r.founded));
    let state = r.doc.state().unwrap();
    let c = &state.connections[&r.founded];
    assert_eq!(c.removed_at, None);
    assert_eq!(c.wormhole_in(S).unwrap().sig_id, Some(r.abc.sig_id));
    assert_eq!(state.systems[&T].removed_at, None);
}

#[test]
fn updating_a_signature_that_was_never_deleted_keeps_a_removed_claim() {
    // T's signature DEF-456, claimed by T – U, is kept and hidden with T
    // when the removal takes T (#84 §3). A paste into T later only updates
    // it, so T – U keeps its claim.
    let mut doc = MapDocument::create(
        MapId([5; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(H, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(H)).unwrap();
    doc.add_system(T, t(1_000)).unwrap();
    doc.add_system(U, t(1_000)).unwrap();
    let ht = doc.add_connection(H, T, t(1_000)).unwrap();
    let tu = doc.add_connection(T, U, t(1_000)).unwrap();
    let def = key(T, "DEF-456");
    doc.upsert_signature(&wormhole_sig(def, 2_000)).unwrap();
    doc.claim_signature(tu, &def).unwrap();
    doc.remove(
        &Removal {
            systems: [T, U].into(),
            connections: [ht, tu].into(),
            signatures: Default::default(),
        },
        t(3_000),
    )
    .unwrap();

    doc.upsert_signature(&wormhole_sig(def, 7_000)).unwrap();

    let state = doc.state().unwrap();
    assert!(is_claimed(&state, &def));
    assert_eq!(
        state.connections[&tu].wormhole_in(T).unwrap().sig_id,
        Some(def.sig_id),
        "an update is not an addition, so the removed claim stays"
    );
}

#[test]
fn undo_after_the_signature_was_added_again_brings_the_connection_back() {
    let mut r = removed_chain();
    r.doc.upsert_signature(&wormhole_sig(r.abc, 5_000)).unwrap();

    r.doc.undo_removal(&r.removed).unwrap();

    let state = r.doc.state().unwrap();
    assert_eq!(state.connections[&r.founded].removed_at, None);
    assert_eq!(state.systems[&T].removed_at, None);
    assert_eq!(
        state.connections[&r.founded].wormhole_in(S).unwrap().sig_id,
        Some(r.abc.sig_id),
        "it founded the connection, so undo claims it again"
    );
    assert!(!unknown_systems(&state).any(|s| s.key() == r.abc));
}

fn is_unknown(doc: &MapDocument, key: SignatureKey) -> bool {
    unknown_systems(&doc.state().unwrap()).any(|s| s.key() == key)
}

fn sig_at(doc: &MapDocument, id: ConnectionId, system: SystemId) -> Option<SigId> {
    doc.state().unwrap().connections[&id]
        .wormhole_in(system)
        .unwrap()
        .sig_id
}

/// Home H – S, and S – T mapped from a jump, with S's ABC-123 claimed for
/// it by hand; then ABC-123 removed with its ×, which takes T and S – T.
fn later_claim_removed() -> (
    MapDocument,
    SignatureKey,
    ConnectionId,
    polarized_core::Removed,
) {
    let mut doc = MapDocument::create(
        MapId([6; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(H, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(H)).unwrap();
    doc.add_system(S, t(1_000)).unwrap();
    doc.add_system(T, t(1_000)).unwrap();
    doc.add_connection(H, S, t(1_000)).unwrap();
    let st = doc.add_connection(S, T, t(1_000)).unwrap();
    let abc = key(S, "ABC-123");
    doc.upsert_signature(&wormhole_sig(abc, 2_000)).unwrap();
    doc.claim_signature(st, &abc).unwrap();
    let cascade = signature_cascade(&doc.state().unwrap(), &abc).unwrap();
    let removed = doc
        .remove(
            &Removal {
                systems: cascade.systems,
                connections: cascade.connections,
                signatures: [abc].into(),
            },
            t(4_000),
        )
        .unwrap();
    (doc, abc, st, removed)
}

#[test]
fn undo_gives_a_later_claim_back_too() {
    let (mut doc, abc, st, removed) = later_claim_removed();
    doc.upsert_signature(&wormhole_sig(abc, 5_000)).unwrap();
    assert!(is_unknown(&doc, abc));

    doc.undo_removal(&removed).unwrap();

    assert_eq!(sig_at(&doc, st, S), Some(abc.sig_id));
    assert!(!is_unknown(&doc, abc));
}

#[test]
fn a_hole_unmarked_by_undo_but_still_hidden_comes_back_with_its_claim() {
    let mut r = removed_chain();
    r.doc.upsert_signature(&wormhole_sig(r.abc, 5_000)).unwrap();
    // T comes back and is removed again by another removal, whose mark
    // undoing the first one doesn't clear: the old hole stays hidden.
    r.doc.add_system(T, t(5_500)).unwrap();
    r.doc
        .remove(
            &Removal {
                systems: [T].into(),
                connections: Default::default(),
                signatures: Default::default(),
            },
            t(6_000),
        )
        .unwrap();

    r.doc.undo_removal(&r.removed).unwrap();
    r.doc.add_system(T, t(7_000)).unwrap();

    // The hole shows once: as S – T claiming ABC-123, not also as an
    // unknown system.
    assert_eq!(sig_at(&r.doc, r.founded, S), Some(r.abc.sig_id));
    assert!(!is_unknown(&r.doc, r.abc));
}

#[test]
fn undo_after_the_signature_was_added_again_and_deleted_claims_it_again() {
    let mut r = removed_chain();
    r.doc.upsert_signature(&wormhole_sig(r.abc, 5_000)).unwrap();
    r.doc.remove_signature(&r.abc).unwrap();

    r.doc.undo_removal(&r.removed).unwrap();

    assert_eq!(sig_at(&r.doc, r.founded, S), Some(r.abc.sig_id));
    assert!(!is_unknown(&r.doc, r.abc));
}

#[test]
fn a_connection_hidden_only_by_its_far_end_keeps_its_claim() {
    let mut doc = MapDocument::create(
        MapId([7; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(H, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(H)).unwrap();
    doc.add_system(S, t(1_000)).unwrap();
    doc.add_system(T, t(1_000)).unwrap();
    doc.add_connection(H, S, t(1_000)).unwrap();
    let st = doc.add_connection(S, T, t(1_000)).unwrap();
    let xyz = key(S, "XYZ-987");
    doc.upsert_signature(&wormhole_sig(xyz, 2_000)).unwrap();
    doc.claim_signature(st, &xyz).unwrap();
    // Only T is marked, as a concurrent edit can leave it: S – T is hidden
    // but not removed itself.
    doc.remove(
        &Removal {
            systems: [T].into(),
            connections: Default::default(),
            signatures: Default::default(),
        },
        t(3_000),
    )
    .unwrap();
    doc.remove_signature(&xyz).unwrap();

    doc.upsert_signature(&wormhole_sig(xyz, 4_000)).unwrap();
    doc.add_system(T, t(5_000)).unwrap();

    assert_eq!(sig_at(&doc, st, S), Some(xyz.sig_id));
    assert!(!is_unknown(&doc, xyz));
}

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

#[test]
fn a_removed_claim_lapses_even_after_a_shown_claimant_gives_the_signature_up() {
    // Member A names ABC-123 as leading to T and removes it with its ×,
    // while member B, not seeing that, claims it for S – Y.
    let mut a = MapDocument::create(
        MapId([8; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    a.add_system(H, t(1_000)).unwrap();
    a.set_homes(&Homes::new(H)).unwrap();
    a.add_system(S, t(1_000)).unwrap();
    a.add_system(U, t(1_000)).unwrap();
    a.add_connection(H, S, t(1_000)).unwrap();
    let sy = a.add_connection(S, U, t(1_000)).unwrap();
    let abc = key(S, "ABC-123");
    a.upsert_signature(&wormhole_sig(abc, 2_000)).unwrap();
    let mut b = MapDocument::empty(a.id(), ActorId(vec![2; 16]));
    sync(&mut a, &mut b);
    a.name_unknown_system(&abc, T, t(3_000)).unwrap();
    let cascade = signature_cascade(&a.state().unwrap(), &abc).unwrap();
    a.remove(
        &Removal {
            systems: cascade.systems,
            connections: cascade.connections,
            signatures: [abc].into(),
        },
        t(4_000),
    )
    .unwrap();
    b.claim_signature(sy, &abc).unwrap();
    sync(&mut a, &mut b);

    a.upsert_signature(&wormhole_sig(abc, 5_000)).unwrap();
    a.unclaim_signature(sy, S).unwrap();

    assert!(is_unknown(&a, abc), "it can be led somewhere again");
}

#[test]
fn undo_and_a_paste_at_the_same_time_show_the_hole_once() {
    let mut r = removed_chain();
    let mut b = MapDocument::empty(r.doc.id(), ActorId(vec![2; 16]));
    sync(&mut r.doc, &mut b);

    r.doc.undo_removal(&r.removed).unwrap();
    b.upsert_signature(&wormhole_sig(r.abc, 5_000)).unwrap();
    sync(&mut r.doc, &mut b);

    for doc in [&r.doc, &b] {
        assert_eq!(sig_at(doc, r.founded, S), Some(r.abc.sig_id));
        assert!(!is_unknown(doc, r.abc));
    }
}

#[test]
fn clearing_the_removed_holes_eol_leaves_the_report_on_the_signature_pasted_again() {
    let Removed {
        mut doc,
        abc,
        founded,
        ..
    } = removed_chain();
    doc.upsert_signature(&wormhole_sig(abc, 5_000)).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(6_000))
        .unwrap();

    // The removed hole's claim on ABC-123 lapsed: the report there is the
    // new sighting's, not the hole's.
    doc.clear_eol(founded).unwrap();

    assert!(doc.state().unwrap().signatures[&abc].eol.is_some());
}

#[test]
fn undoing_a_removal_leaves_an_eol_report_cleared_meanwhile_cleared() {
    let mut doc = MapDocument::create(
        MapId([4; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(H, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(H)).unwrap();
    doc.add_system(S, t(1_000)).unwrap();
    doc.add_connection(H, S, t(1_000)).unwrap();
    let abc = key(S, "ABC-123");
    doc.upsert_signature(&wormhole_sig(abc, 2_000)).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(2_500))
        .unwrap();
    // The report goes onto the hole, and the signature keeps a copy.
    let founded = doc.name_unknown_system(&abc, T, t(3_000)).unwrap();
    let cascade = signature_cascade(&doc.state().unwrap(), &abc).unwrap();
    let removed = doc
        .remove(
            &Removal {
                systems: cascade.systems,
                connections: cascade.connections,
                signatures: [abc].into(),
            },
            t(4_000),
        )
        .unwrap();

    doc.clear_eol(founded).unwrap();
    doc.undo_removal(&removed).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.connections[&founded].eol, None);
    assert_eq!(
        state.signatures[&abc].eol, None,
        "un-claimed later, it would bring the cleared report back"
    );
}

#[test]
fn clearing_the_removed_holes_mass_leaves_the_report_on_the_signature_pasted_again() {
    let Removed {
        mut doc,
        abc,
        founded,
        ..
    } = removed_chain();
    doc.upsert_signature(&wormhole_sig(abc, 5_000)).unwrap();
    doc.report_signature_mass(&abc, MassState::Reduced, t(6_000))
        .unwrap();

    // The removed hole's claim on ABC-123 lapsed: the report there is the
    // new sighting's, not the hole's.
    doc.clear_mass(founded).unwrap();

    assert!(doc.state().unwrap().signatures[&abc].mass.is_some());
}

#[test]
fn undoing_a_removal_leaves_a_mass_report_cleared_meanwhile_cleared() {
    let mut doc = MapDocument::create(
        MapId([4; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(H, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(H)).unwrap();
    doc.add_system(S, t(1_000)).unwrap();
    doc.add_connection(H, S, t(1_000)).unwrap();
    let abc = key(S, "ABC-123");
    doc.upsert_signature(&wormhole_sig(abc, 2_000)).unwrap();
    doc.report_signature_mass(&abc, MassState::Reduced, t(2_500))
        .unwrap();
    // The report goes onto the hole, and the signature keeps a copy.
    let founded = doc.name_unknown_system(&abc, T, t(3_000)).unwrap();
    let cascade = signature_cascade(&doc.state().unwrap(), &abc).unwrap();
    let removed = doc
        .remove(
            &Removal {
                systems: cascade.systems,
                connections: cascade.connections,
                signatures: [abc].into(),
            },
            t(4_000),
        )
        .unwrap();

    doc.clear_mass(founded).unwrap();
    doc.undo_removal(&removed).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.connections[&founded].mass, None);
    assert_eq!(
        state.signatures[&abc].mass, None,
        "un-claimed later, it would bring the cleared report back"
    );
}
