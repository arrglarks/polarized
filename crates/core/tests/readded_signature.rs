//! A signature added again after a cascade removal deleted it: the removed
//! connection that claimed it gives it up, so it stands for an unknown
//! system again and "Leads to" can name where it goes.

use polarized_core::{
    ActorId, ConnectionChoice, ConnectionId, Homes, LedTo, MapDocument, MapId, MapName, Removal,
    ScanGroup, SigId, Signature, SignatureGroup, SignatureKey, SystemId, Timestamp, is_claimed,
    signature_cascade, unknown_systems,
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
