//! Correcting a founding signature (spec #100 §8): re-pointing it to
//! another system, or back to "Unknown", is a cascade removal from the
//! connection founded on it that keeps the signature.

use polarized_core::{
    ActorId, CascadeError, ConnectionId, EditError, Homes, MapDocument, MapId, MapName, Repoint,
    ScanGroup, SigId, Signature, SignatureGroup, SignatureKey, SystemId, Timestamp, founded_on,
    is_claimed, repoint_cascade, unknown_systems,
};

const H: SystemId = SystemId(31000001);
const S: SystemId = SystemId(31000002);
const T: SystemId = SystemId(31000003);
const U: SystemId = SystemId(31000004);
const X: SystemId = SystemId(31000005);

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

/// Home H – S, S's wormhole signature ABC-123 named as leading to T (the
/// connection founded on it), and T – U beyond.
struct Chain {
    doc: MapDocument,
    abc: SignatureKey,
    founded: ConnectionId,
}

fn chain() -> Chain {
    let mut doc = MapDocument::create(
        MapId([3; 16]),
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
    Chain { doc, abc, founded }
}

fn id(a: SystemId, b: SystemId) -> ConnectionId {
    ConnectionId::new(a, b).unwrap()
}

#[test]
fn re_pointing_takes_what_lay_beyond_the_old_system() {
    let c = chain();

    let cascade = repoint_cascade(&c.doc.state().unwrap(), &c.abc, Some(X)).unwrap();

    assert_eq!(cascade.starts, [c.founded].into());
    assert_eq!(cascade.systems, [T, U].into());
    assert_eq!(cascade.connections, [c.founded, id(T, U)].into());
}

#[test]
fn what_the_new_system_reaches_survives_as_if_it_were_already_connected() {
    // Re-pointing ABC-123 from T to U: U is reached over the new hole, and
    // T over U, so only the old connection goes.
    let c = chain();

    let cascade = repoint_cascade(&c.doc.state().unwrap(), &c.abc, Some(U)).unwrap();

    assert!(cascade.systems.is_empty());
    assert_eq!(cascade.connections, [c.founded].into());
}

fn to(target: SystemId) -> Repoint {
    Repoint::To { target, onto: None }
}

#[test]
fn re_pointing_removes_the_old_hole_keeps_the_signature_and_names_the_new_system() {
    let mut c = chain();

    let removed = c
        .doc
        .repoint_founding(&c.abc, to(X), t(9_000))
        .unwrap()
        .unwrap();

    let state = c.doc.state().unwrap();
    assert!(state.signatures.contains_key(&c.abc), "the sig is kept");
    for s in [T, U] {
        assert_eq!(state.systems[&s].removed_at, Some(t(9_000)), "{s}");
    }
    for old in [c.founded, id(T, U)] {
        assert_eq!(state.connections[&old].removed_at, Some(t(9_000)), "{old}");
    }
    let new = ConnectionId::founded(S, X, c.abc).unwrap();
    let to_x = &state.connections[&new];
    assert_eq!(to_x.removed_at, None);
    assert_eq!(to_x.wormhole_in(S).unwrap().sig_id, Some(c.abc.sig_id));
    assert_eq!(to_x.first_seen, t(2_000), "the signature's first seen");
    assert_eq!(state.systems[&X].removed_at, None);
    assert_eq!(founded_on(&state, &c.abc), Some(new));
    assert!(removed.signatures.is_empty(), "nothing deleted");
}

#[test]
fn choosing_unknown_removes_the_old_hole_and_brings_the_unknown_system_back() {
    let mut c = chain();

    c.doc
        .repoint_founding(&c.abc, Repoint::Unknown, t(9_000))
        .unwrap()
        .unwrap();

    let state = c.doc.state().unwrap();
    assert!(state.signatures.contains_key(&c.abc));
    let old = &state.connections[&c.founded];
    assert_eq!(old.removed_at, Some(t(9_000)));
    assert_eq!(old.wormhole_in(S).unwrap().sig_id, None, "claim cleared");
    assert!(!is_claimed(&state, &c.abc));
    assert!(unknown_systems(&state).any(|sig| sig.key() == c.abc));
}

#[test]
fn undoing_a_re_point_brings_the_old_hole_back_and_removes_the_new_one() {
    let mut c = chain();
    let removed = c
        .doc
        .repoint_founding(&c.abc, to(X), t(9_000))
        .unwrap()
        .unwrap();
    let before = c.doc.heads();

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    for s in [T, U] {
        assert_eq!(state.systems[&s].removed_at, None, "{s}");
    }
    for old in [c.founded, id(T, U)] {
        assert_eq!(state.connections[&old].removed_at, None, "{old}");
    }
    let new = ConnectionId::founded(S, X, c.abc).unwrap();
    assert!(state.connections[&new].removed_at.is_some());
    assert_eq!(founded_on(&state, &c.abc), Some(c.founded));
    let after = c.doc.heads();
    assert_eq!(after.0.len(), 1);
    assert_ne!(after, before, "one commit");
}

#[test]
fn after_undoing_a_re_point_unknown_still_brings_the_unknown_system_back() {
    // The new hole undo removes gives up the signature: left claiming it,
    // removed, it would keep the signature claimed once the old hole's
    // claim is cleared, and the unknown system could never come back.
    let mut c = chain();
    let removed = c
        .doc
        .repoint_founding(&c.abc, to(X), t(9_000))
        .unwrap()
        .unwrap();
    c.doc.undo_removal(&removed).unwrap();
    let new = ConnectionId::founded(S, X, c.abc).unwrap();
    assert_eq!(
        c.doc.state().unwrap().connections[&new]
            .wormhole_in(S)
            .unwrap()
            .sig_id,
        None
    );

    c.doc
        .repoint_founding(&c.abc, Repoint::Unknown, t(10_000))
        .unwrap()
        .unwrap();

    let state = c.doc.state().unwrap();
    assert!(!is_claimed(&state, &c.abc));
    assert!(unknown_systems(&state).any(|sig| sig.key() == c.abc));
}

#[test]
fn undoing_unknown_restores_the_cleared_claim() {
    let mut c = chain();
    let removed = c
        .doc
        .repoint_founding(&c.abc, Repoint::Unknown, t(9_000))
        .unwrap()
        .unwrap();

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    let old = &state.connections[&c.founded];
    assert_eq!(old.removed_at, None);
    assert_eq!(old.wormhole_in(S).unwrap().sig_id, Some(c.abc.sig_id));
    assert!(is_claimed(&state, &c.abc));
}

#[test]
fn re_pointing_onto_an_open_hole_claims_it_and_undo_gives_it_up() {
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let open = c.doc.add_connection(S, X, t(4_000)).unwrap();
    let onto = Repoint::To {
        target: X,
        onto: Some(open),
    };

    let removed = c
        .doc
        .repoint_founding(&c.abc, onto, t(9_000))
        .unwrap()
        .unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(state.connections[&c.founded].removed_at, Some(t(9_000)));
    let claimed = &state.connections[&open];
    assert_eq!(claimed.wormhole_in(S).unwrap().sig_id, Some(c.abc.sig_id));
    let new = ConnectionId::founded(S, X, c.abc).unwrap();
    assert!(!state.connections.contains_key(&new), "no new hole");

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    let given_up = &state.connections[&open];
    assert_eq!(given_up.removed_at, None, "it was on the map before");
    assert_eq!(given_up.wormhole_in(S).unwrap().sig_id, None);
    assert_eq!(founded_on(&state, &c.abc), Some(c.founded));
}

#[test]
fn re_pointing_onto_a_hole_that_is_not_open_writes_nothing() {
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let elsewhere = c.doc.add_connection(T, X, t(4_000)).unwrap();
    let before = c.doc.heads();
    let onto = Repoint::To {
        target: X,
        onto: Some(elsewhere),
    };

    assert_eq!(
        c.doc.repoint_founding(&c.abc, onto, t(9_000)),
        Err(EditError::NotOpen {
            connection: elsewhere,
            system: S,
        })
    );
    assert_eq!(c.doc.heads(), before);
}

#[test]
fn re_pointing_to_the_system_it_already_leads_to_writes_nothing() {
    let mut c = chain();
    let before = c.doc.heads();

    let removed = c
        .doc
        .repoint_founding(&c.abc, to(T), t(9_000))
        .unwrap()
        .unwrap();

    assert!(removed.marks.is_empty());
    assert_eq!(c.doc.heads(), before);
}

#[test]
fn a_signature_no_shown_connection_was_founded_on_is_not_re_pointed() {
    let mut c = chain();
    let def = key(S, "DEF-456");
    c.doc.upsert_signature(&wormhole_sig(def, 2_000)).unwrap();

    assert_eq!(
        c.doc.repoint_founding(&def, Repoint::Unknown, t(9_000)),
        Ok(Err(CascadeError::NotClaimed { system: S }))
    );
}
