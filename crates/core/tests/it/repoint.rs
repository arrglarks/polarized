//! Correcting a founding signature (spec #100 §8): re-pointing it to
//! another system, or back to "Unknown", is a cascade removal from the
//! connection founded on it that keeps the signature.

use polarized_core::{
    ActorId, CascadeError, Connection, ConnectionChoice, ConnectionId, EditError, EolStage,
    HoleType, Homes, MapDocument, MapId, MapName, MassState, PeerSyncState, Removal, Removed,
    Repoint, ScanGroup, SigId, Signature, SignatureGroup, SignatureKey, System, SystemId,
    Timestamp, Wormhole, founded_on, is_claimed, repoint_cascade, unknown_systems,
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
        class: None,
        size: None,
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
fn re_pointing_a_signature_reached_only_through_its_old_hole_keeps_its_system() {
    // Home H – T, and S's signature XYZ-789 founds S – T: S is reached only
    // over the hole being re-pointed. Re-pointing it to X keeps S (it holds
    // the signature, and the new hole starts there) and takes only the old
    // hole.
    let mut doc = MapDocument::create(
        MapId([3; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(H, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(H)).unwrap();
    doc.add_system(T, t(1_000)).unwrap();
    doc.add_connection(H, T, t(1_000)).unwrap();
    doc.add_system(S, t(1_000)).unwrap();
    let xyz = key(S, "XYZ-789");
    doc.upsert_signature(&wormhole_sig(xyz, 2_000)).unwrap();
    let founded = doc.name_unknown_system(&xyz, T, t(3_000)).unwrap();

    let cascade = repoint_cascade(&doc.state().unwrap(), &xyz, Some(X)).unwrap();
    assert!(cascade.systems.is_empty(), "{:?}", cascade.systems);
    assert_eq!(cascade.connections, [founded].into());

    doc.repoint_founding(&xyz, to(X), t(9_000))
        .unwrap()
        .unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.connections[&founded].removed_at, Some(t(9_000)));
    for s in [H, T, S, X] {
        assert_eq!(state.systems[&s].removed_at, None, "{s}");
    }
    let new = ConnectionId::founded(S, X, xyz).unwrap();
    assert_eq!(state.connections[&new].removed_at, None);
    assert_eq!(founded_on(&state, &xyz), Some(new));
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
    // The new hole undo removes gives up the signature: shown again later,
    // it doesn't claim it.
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
fn undoing_a_re_point_onto_an_open_hole_puts_back_the_eol_report_its_claim_replaced() {
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let open = c.doc.add_connection(S, X, t(4_000)).unwrap();
    c.doc.report_eol(open, EolStage::Eol4h, t(5_000)).unwrap();
    c.doc
        .report_signature_eol(&c.abc, EolStage::Eol1h, t(6_000))
        .unwrap();
    let was = c.doc.state().unwrap().connections[&open].eol.clone();
    let onto = Repoint::To {
        target: X,
        onto: Some(open),
    };

    let removed = c
        .doc
        .repoint_founding(&c.abc, onto, t(9_000))
        .unwrap()
        .unwrap();
    let claimed = &c.doc.state().unwrap().connections[&open];
    assert_eq!(
        claimed.eol.as_ref().map(|r| (r.value, r.at)),
        Some((EolStage::Eol1h, t(6_000))),
        "the claim carries the signature's later report"
    );

    c.doc.undo_removal(&removed).unwrap();

    assert_eq!(c.doc.state().unwrap().connections[&open].eol, was);
}

#[test]
fn undoing_a_re_point_keeps_an_eol_report_made_on_the_hole_since() {
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let open = c.doc.add_connection(S, X, t(4_000)).unwrap();
    c.doc.report_eol(open, EolStage::Eol4h, t(5_000)).unwrap();
    c.doc
        .report_signature_eol(&c.abc, EolStage::Eol1h, t(6_000))
        .unwrap();
    let onto = Repoint::To {
        target: X,
        onto: Some(open),
    };
    let removed = c
        .doc
        .repoint_founding(&c.abc, onto, t(9_000))
        .unwrap()
        .unwrap();
    c.doc.report_eol(open, EolStage::Eol4h, t(9_500)).unwrap();
    let since = c.doc.state().unwrap().connections[&open].eol.clone();

    c.doc.undo_removal(&removed).unwrap();

    assert_eq!(c.doc.state().unwrap().connections[&open].eol, since);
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

/// Re-points ABC-123 from T to a new hole to `target`, at 9 000.
fn repoint_to(c: &mut Chain, target: SystemId) -> Removed {
    c.doc
        .repoint_founding(&c.abc, to(target), t(9_000))
        .unwrap()
        .unwrap()
}

fn on_map(doc: &MapDocument, system: SystemId) -> bool {
    doc.state()
        .unwrap()
        .systems
        .get(&system)
        .is_some_and(|s| s.removed_at.is_none())
}

#[test]
fn undoing_a_re_point_onto_a_system_not_on_the_map_takes_it_off_again() {
    let mut c = chain();
    let removed = repoint_to(&mut c, X);
    assert!(on_map(&c.doc, X));

    c.doc.undo_removal(&removed).unwrap();

    assert!(!on_map(&c.doc, X));
}

/// X on the map, labelled, noted, pinned and with a signature, then
/// removed at 5 000.
fn with_removed_x(c: &mut Chain) {
    removed_x_with_pin(c, true);
}

/// [`with_removed_x`], but never pinned.
fn with_removed_unpinned_x(c: &mut Chain) {
    removed_x_with_pin(c, false);
}

fn removed_x_with_pin(c: &mut Chain, pinned: bool) {
    c.doc
        .put_system(&System {
            label: Some("staging".into()),
            notes: Some("quiet".into()),
            pinned,
            ..System::new(X, t(4_000))
        })
        .unwrap();
    c.doc
        .upsert_signature(&wormhole_sig(key(X, "XYZ-789"), 4_000))
        .unwrap();
    c.doc
        .remove(
            &Removal {
                systems: [X].into(),
                ..Default::default()
            },
            t(5_000),
        )
        .unwrap();
}

#[test]
fn undoing_a_re_point_onto_a_removed_system_removes_it_again() {
    // What it had from before it was removed isn't a use since the re-point.
    let mut c = chain();
    with_removed_x(&mut c);
    let removed = repoint_to(&mut c, X);
    assert!(on_map(&c.doc, X));

    c.doc.undo_removal(&removed).unwrap();

    let x = &c.doc.state().unwrap().systems[&X];
    assert_eq!(
        x.removed_at,
        Some(t(5_000)),
        "removed when it was, not when it was undone"
    );
}

#[test]
fn undoing_a_re_point_onto_a_system_already_on_the_map_leaves_it() {
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let removed = repoint_to(&mut c, X);

    c.doc.undo_removal(&removed).unwrap();

    assert!(on_map(&c.doc, X));
}

/// Re-points onto `X`, which was removed or (with `removed_x` false) not on
/// the map, applies `use_x`, and undoes: whether X is still shown.
fn shown_after_undo_once(removed_x: bool, use_x: impl FnOnce(&mut MapDocument)) -> bool {
    let mut c = chain();
    if removed_x {
        with_removed_x(&mut c);
    }
    let removed = repoint_to(&mut c, X);
    use_x(&mut c.doc);
    c.doc.undo_removal(&removed).unwrap();
    on_map(&c.doc, X)
}

/// [`shown_after_undo_once`] with X both removed and not on the map before.
fn stays_after_undo(use_x: impl Fn(&mut MapDocument)) {
    for removed_x in [false, true] {
        assert!(
            shown_after_undo_once(removed_x, &use_x),
            "X removed before: {removed_x}"
        );
    }
}

#[test]
fn a_system_connected_to_since_the_re_point_stays_after_undo() {
    stays_after_undo(|doc| {
        doc.add_system(U, t(9_500)).unwrap();
        doc.add_connection(X, U, t(9_500)).unwrap();
    });
}

#[test]
fn a_system_with_a_connection_restored_since_the_re_point_stays_after_undo() {
    let mut c = chain();
    with_removed_x(&mut c);
    c.doc.add_connection(H, X, t(5_500)).unwrap();
    c.doc
        .remove(
            &Removal {
                connections: [id(H, X)].into(),
                ..Default::default()
            },
            t(6_000),
        )
        .unwrap();
    let removed = repoint_to(&mut c, X);
    c.doc.add_connection(H, X, t(9_500)).unwrap();

    c.doc.undo_removal(&removed).unwrap();

    assert!(on_map(&c.doc, X));
}

#[test]
fn a_system_with_a_signature_added_since_the_re_point_stays_after_undo() {
    stays_after_undo(|doc| {
        doc.upsert_signature(&wormhole_sig(key(X, "NEW-111"), 9_500))
            .unwrap();
    });
}

#[test]
fn a_system_with_a_signature_changed_since_the_re_point_stays_after_undo() {
    // Only the removed X had XYZ-789 to change.
    let changed = shown_after_undo_once(true, |doc| {
        doc.upsert_signature(&Signature {
            name: Some("Unstable Wormhole".into()),
            updated_at: t(9_500),
            ..wormhole_sig(key(X, "XYZ-789"), 4_000)
        })
        .unwrap();
    });
    assert!(changed);
}

/// Writes X's label, notes and pin over what it has now.
fn annotate_x(doc: &mut MapDocument, annotate: impl Fn(&mut System)) {
    let mut x = doc.state().unwrap().systems[&X].clone();
    annotate(&mut x);
    doc.put_system(&x).unwrap();
}

#[test]
fn a_system_relabelled_since_the_re_point_stays_after_undo() {
    stays_after_undo(|doc| annotate_x(doc, |x| x.label = Some("exit".into())));
}

#[test]
fn a_system_with_notes_changed_since_the_re_point_stays_after_undo() {
    stays_after_undo(|doc| annotate_x(doc, |x| x.notes = Some("busy".into())));
}

#[test]
fn a_system_pinned_or_unpinned_since_the_re_point_stays_after_undo() {
    stays_after_undo(|doc| {
        let pinned = doc.state().unwrap().systems[&X].pinned;
        doc.set_pinned(X, !pinned).unwrap();
    });
}

#[test]
fn a_system_whose_end_of_the_new_hole_was_claimed_since_the_re_point_stays_after_undo() {
    // X's XYZ-789 predates the re-point, so only the claim is new.
    let stays = shown_after_undo_once(true, |doc| {
        let new = ConnectionId::founded(S, X, key(S, "ABC-123")).unwrap();
        let led = doc
            .lead_to(
                &key(X, "XYZ-789"),
                S,
                polarized_core::ConnectionChoice::Existing(new),
                t(9_500),
            )
            .unwrap();
        assert_eq!(led, polarized_core::LedTo::Claimed(new));
    });
    assert!(stays);
}

#[test]
fn a_system_made_a_home_since_the_re_point_stays_after_undo() {
    // A home always shows (ADR 0011).
    stays_after_undo(|doc| {
        let mut homes = Homes::new(H);
        homes.add(X);
        doc.set_homes(&homes).unwrap();
    });
}

/// Exchanges sync messages both ways until neither member has anything new.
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

/// Re-points onto X, prepared by `before`, while a second member who hasn't
/// received the re-point adds X (as every action that adds a system does)
/// and applies `use_x`. The two sync, the first member undoes, and they
/// sync again: whether X is still shown, to both alike (#144).
fn shown_after_concurrent_use(
    before: impl FnOnce(&mut Chain),
    use_x: impl FnOnce(&mut MapDocument),
) -> bool {
    let mut c = chain();
    before(&mut c);
    let mut b = second_member(&mut c);

    let removed = repoint_to(&mut c, X);
    b.add_system(X, t(9_500)).unwrap();
    use_x(&mut b);
    sync(&mut c.doc, &mut b);
    c.doc.undo_removal(&removed).unwrap();
    sync(&mut c.doc, &mut b);

    assert_eq!(on_map(&c.doc, X), on_map(&b, X), "the members agree");
    on_map(&c.doc, X)
}

/// [`shown_after_concurrent_use`] with X not on the map before, and with X
/// removed before by `removed_x`.
fn stays_after_concurrent_use(removed_x: fn(&mut Chain), use_x: impl Fn(&mut MapDocument)) {
    assert!(
        shown_after_concurrent_use(|_| {}, &use_x),
        "X absent before"
    );
    assert!(
        shown_after_concurrent_use(removed_x, &use_x),
        "X removed before"
    );
}

fn pin_x(doc: &mut MapDocument) {
    doc.set_pinned(X, true).unwrap();
}

#[test]
fn a_system_another_member_pinned_concurrently_stays_after_undo() {
    stays_after_concurrent_use(with_removed_unpinned_x, pin_x);
}

#[test]
fn a_removed_pinned_system_another_member_pinned_concurrently_stays_after_undo() {
    assert!(shown_after_concurrent_use(with_removed_x, pin_x));
}

#[test]
fn a_removed_pinned_system_pinned_again_after_the_re_point_comes_off_after_undo() {
    // The re-point already put X back, pinned: adding and pinning it writes
    // nothing, so it isn't a use.
    let shown = shown_after_undo_once(true, |doc| {
        doc.add_system(X, t(9_500)).unwrap();
        pin_x(doc);
    });
    assert!(!shown);
}

#[test]
fn a_system_another_member_made_a_home_concurrently_stays_after_undo() {
    stays_after_concurrent_use(with_removed_x, |doc| {
        let mut homes = Homes::new(H);
        homes.add(X);
        doc.set_homes(&homes).unwrap();
    });
}

#[test]
fn a_system_another_member_connected_concurrently_stays_after_undo() {
    // To H: the re-point takes U, beyond T, off the map.
    stays_after_concurrent_use(with_removed_x, |doc| {
        doc.add_connection(H, X, t(9_500)).unwrap();
    });
}

#[test]
fn a_system_another_member_connected_concurrently_to_one_the_re_point_took_stays_after_undo() {
    // The re-point takes U off the map and undo brings it back, so X – U
    // is judged as shown once U is.
    stays_after_concurrent_use(with_removed_x, |doc| {
        doc.add_connection(X, U, t(9_500)).unwrap();
    });
}

#[test]
fn a_connection_from_before_x_was_removed_is_no_use_when_undo_brings_its_far_end_back() {
    // X – U hides with X, then is marked removed with U once the re-point
    // takes U: collapsed, it doesn't link U back to the home through X. Undo
    // clears that mark and brings U back, but X – U is what X had before,
    // unchanged since: X comes off again.
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let xu = c.doc.add_connection(X, U, t(4_000)).unwrap();
    c.doc.mark_collapsed(xu, t(4_500)).unwrap();
    c.doc
        .remove(
            &Removal {
                systems: [X].into(),
                ..Default::default()
            },
            t(5_000),
        )
        .unwrap();
    let removed = repoint_to(&mut c, X);
    assert!(!on_map(&c.doc, U), "the re-point takes U");

    c.doc.undo_removal(&removed).unwrap();

    assert!(on_map(&c.doc, U));
    assert!(!on_map(&c.doc, X));
}

/// A second member, synced with `c`.
fn second_member(c: &mut Chain) -> MapDocument {
    let mut b = MapDocument::empty(c.doc.id(), ActorId(vec![2; 16]));
    sync(&mut c.doc, &mut b);
    b
}

#[test]
fn undoing_a_re_point_another_member_made_too_onto_a_new_hole_leaves_the_new_hole() {
    // Both re-points mark the old hole, so undo can't bring it back: the
    // new hole and X stay, or ABC-123 would lead nowhere.
    let mut c = chain();
    let mut b = second_member(&mut c);
    let removed = repoint_to(&mut c, X);
    b.repoint_founding(&c.abc, to(X), t(9_100))
        .unwrap()
        .unwrap();
    sync(&mut c.doc, &mut b);

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    assert!(state.connections[&c.founded].removed_at.is_some());
    let new = ConnectionId::founded(S, X, c.abc).unwrap();
    let to_x = &state.connections[&new];
    assert_eq!(to_x.removed_at, None);
    assert_eq!(to_x.wormhole_in(S).unwrap().sig_id, Some(c.abc.sig_id));
    assert!(on_map(&c.doc, X));
}

#[test]
fn undoing_a_re_point_another_member_made_too_onto_an_open_hole_leaves_its_claim() {
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let open = c.doc.add_connection(S, X, t(4_000)).unwrap();
    let onto = Repoint::To {
        target: X,
        onto: Some(open),
    };
    let mut b = second_member(&mut c);
    let removed = c
        .doc
        .repoint_founding(&c.abc, onto, t(9_000))
        .unwrap()
        .unwrap();
    b.repoint_founding(&c.abc, onto, t(9_100)).unwrap().unwrap();
    sync(&mut c.doc, &mut b);

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    assert!(state.connections[&c.founded].removed_at.is_some());
    let claimed = &state.connections[&open];
    assert_eq!(claimed.wormhole_in(S).unwrap().sig_id, Some(c.abc.sig_id));
}

/// Claims `sig` in X onto the far end of the new hole S – X.
fn claim_far_end(doc: &mut MapDocument, sig: SignatureKey) {
    let new = ConnectionId::founded(S, X, key(S, "ABC-123")).unwrap();
    let led = doc
        .lead_to(
            &sig,
            S,
            polarized_core::ConnectionChoice::Existing(new),
            t(9_500),
        )
        .unwrap();
    assert_eq!(led, polarized_core::LedTo::Claimed(new));
}

#[test]
fn undoing_a_re_point_gives_up_a_claim_on_the_new_hole_s_far_end() {
    let mut c = chain();
    let removed = repoint_to(&mut c, X);
    // First seen before undo's mark, so it isn't a new sighting.
    let yyy = key(X, "YYY-111");
    c.doc.upsert_signature(&wormhole_sig(yyy, 8_000)).unwrap();
    claim_far_end(&mut c.doc, yyy);

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    assert!(unknown_systems(&state).any(|sig| sig.key() == yyy));
    let new = ConnectionId::founded(S, X, c.abc).unwrap();
    assert_eq!(
        state.connections[&new].wormhole_in(X).unwrap().sig_id,
        None,
        "given up, not only lapsed"
    );
    assert!(on_map(&c.doc, X), "the claim was a use");
}

#[test]
fn undoing_a_re_point_again_keeps_the_new_hole_s_first_mark() {
    let mut c = chain();
    let first = repoint_to(&mut c, X);
    c.doc.undo_removal(&first).unwrap();
    let again = c
        .doc
        .repoint_founding(&c.abc, to(X), t(10_000))
        .unwrap()
        .unwrap();

    c.doc.undo_removal(&again).unwrap();

    let new = ConnectionId::founded(S, X, c.abc).unwrap();
    let state = c.doc.state().unwrap();
    assert_eq!(state.connections[&new].removed_at, Some(t(9_000)));
    assert_eq!(
        state.connections[&new].wormhole_in(S).unwrap().sig_id,
        None,
        "the first undo gave it up, so it doesn't hold it beside the old hole"
    );
}

/// ABC-123's first hole S – T, removed with what was written on it, and
/// re-pointed back onto.
struct BroughtBack {
    c: Chain,
    /// The hole as it was while removed, before the re-point back.
    was: Connection,
    /// The signature in T claimed onto its far end.
    yyy: SignatureKey,
    /// What re-pointing ABC-123 back onto it wrote.
    removed: Removed,
}

/// S – T gets EOL 1h, mass and collapsed reports, a hole type in T, and
/// YYY-111 in T claimed onto its far end. Re-pointing ABC-123 to X at
/// 5 000 removes it, and re-pointing ABC-123 back to T at 9 000 brings it
/// back from removed.
fn brought_back() -> BroughtBack {
    let mut c = chain();
    let yyy = key(T, "YYY-111");
    c.doc.upsert_signature(&wormhole_sig(yyy, 2_500)).unwrap();
    let led = c
        .doc
        .lead_to(
            &yyy,
            S,
            polarized_core::ConnectionChoice::Existing(c.founded),
            t(3_500),
        )
        .unwrap();
    assert_eq!(led, polarized_core::LedTo::Claimed(c.founded));
    c.doc
        .set_hole_type(c.founded, T, Some(&HoleType::parse("K162").unwrap()))
        .unwrap();
    c.doc
        .report_eol(c.founded, EolStage::Eol1h, t(3_600))
        .unwrap();
    c.doc
        .report_mass(c.founded, MassState::Reduced, t(3_700))
        .unwrap();
    c.doc.mark_collapsed(c.founded, t(3_800)).unwrap();
    c.doc
        .repoint_founding(&c.abc, to(X), t(5_000))
        .unwrap()
        .unwrap();
    let was = c.doc.state().unwrap().connections[&c.founded].clone();
    assert_eq!(was.removed_at, Some(t(5_000)));
    let removed = repoint_to(&mut c, T);
    let back = &c.doc.state().unwrap().connections[&c.founded];
    assert_eq!(back.removed_at, None);
    assert_eq!(back.eol, None, "brought back as a new hole");
    BroughtBack {
        c,
        was,
        yyy,
        removed,
    }
}

#[test]
fn undoing_a_re_point_onto_a_removed_hole_puts_it_back_as_it_was() {
    let BroughtBack {
        mut c,
        was,
        yyy,
        removed,
    } = brought_back();

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(state.connections[&c.founded], was);
    assert_eq!(
        state.connections[&c.founded].eol.as_ref().map(|r| r.value),
        Some(EolStage::Eol1h),
        "the EOL report keeps its stage"
    );
    assert!(
        !is_claimed(&state, &yyy),
        "removed again, it claims nothing"
    );
}

#[test]
fn undoing_a_re_point_onto_a_removed_hole_keeps_a_report_made_on_it_since() {
    let BroughtBack {
        mut c,
        was,
        removed,
        ..
    } = brought_back();
    c.doc
        .report_mass(c.founded, MassState::Critical, t(9_500))
        .unwrap();
    let since = c.doc.state().unwrap().connections[&c.founded].mass.clone();

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    let hole = &state.connections[&c.founded];
    assert_eq!(hole.mass, since);
    assert_eq!(hole.eol, was.eol);
    assert_eq!(hole.collapsed, was.collapsed);
}

#[test]
fn undoing_a_re_point_onto_a_removed_hole_leaves_its_old_far_end_claim_to_another_since() {
    // YYY-111 is unknown once the hole is brought back, so another member
    // can name it: the old claim would make it a conflict.
    let BroughtBack {
        mut c,
        yyy,
        removed,
        ..
    } = brought_back();
    let other = c.doc.name_unknown_system(&yyy, U, t(9_500)).unwrap();

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(
        state.connections[&c.founded].wormhole_in(T).unwrap().sig_id,
        None
    );
    assert_eq!(founded_on(&state, &yyy), Some(other));
}

#[test]
fn undoing_a_re_point_onto_a_removed_hole_leaves_its_old_far_end_claim_to_a_removed_one() {
    // A removed connection's stored claim counts here (ADR 0011).
    let BroughtBack {
        mut c,
        yyy,
        removed,
        ..
    } = brought_back();
    let other = c.doc.name_unknown_system(&yyy, U, t(9_500)).unwrap();
    c.doc.mark_connection_removed(other, t(9_600)).unwrap();

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(
        state.connections[&c.founded].wormhole_in(T).unwrap().sig_id,
        None
    );
}

#[test]
fn undoing_a_re_point_onto_a_hole_hidden_only_by_its_removed_end_leaves_the_hole() {
    // S – X is on the map, unmarked, hidden because X is removed: like a
    // connection already on the map, it stays and gives up the claim.
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let hidden = ConnectionId::founded(S, X, c.abc).unwrap();
    c.doc.add_connection_by_id(hidden, t(4_000)).unwrap();
    c.doc.mark_system_removed(X, t(5_000)).unwrap();
    let removed = repoint_to(&mut c, X);

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    let hole = &state.connections[&hidden];
    assert_eq!(hole.removed_at, None);
    assert_eq!(hole.wormhole_in(S).unwrap().sig_id, None);
    assert_eq!(founded_on(&state, &c.abc), Some(c.founded));
}

#[test]
fn undoing_a_re_point_back_onto_a_hole_it_was_moved_off_leaves_that_hole_without_it() {
    // ABC-123's first hole gave it up when it was moved to the second, so
    // only the second claims it again.
    let mut c = chain();
    c.doc
        .repoint_founding(&c.abc, to(X), t(5_000))
        .unwrap()
        .unwrap();
    let removed = repoint_to(&mut c, T);

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    let first = &state.connections[&c.founded];
    assert_eq!(first.removed_at, Some(t(5_000)));
    assert_eq!(first.wormhole_in(S).unwrap().sig_id, None);
    let second = ConnectionId::founded(S, X, c.abc).unwrap();
    assert_eq!(state.connections[&second].removed_at, None);
    assert_eq!(founded_on(&state, &c.abc), Some(second));
}

const Z: SystemId = SystemId(31000006);

/// Asserts that ABC-123 leads only to `target`, over a shown hole founded on
/// it, and that its first hole, to T, is still removed.
fn assert_leads_only_to(c: &Chain, target: SystemId) {
    let state = c.doc.state().unwrap();
    let hole = ConnectionId::founded(S, target, c.abc).unwrap();
    let claiming: Vec<_> = state
        .connections
        .values()
        .filter(|h| h.removed_at.is_none())
        .filter(|h| h.wormhole_in(S).and_then(|w| w.sig_id) == Some(c.abc.sig_id))
        .map(|h| h.id)
        .collect();
    assert_eq!(claiming, [hole]);
    assert!(on_map(&c.doc, target));
    assert!(state.connections[&c.founded].removed_at.is_some());
}

fn repoint_at(c: &mut Chain, repoint: Repoint, at: i64) -> Removed {
    c.doc
        .repoint_founding(&c.abc, repoint, t(at))
        .unwrap()
        .unwrap()
}

#[test]
fn undoing_a_re_point_leaves_the_signature_where_it_was_re_pointed_since() {
    let mut c = chain();
    let removed = repoint_to(&mut c, X);
    repoint_at(&mut c, to(Z), 9_100);

    c.doc.undo_removal(&removed).unwrap();

    assert_leads_only_to(&c, Z);
    assert!(!on_map(&c.doc, X), "the later re-point took X");
    assert!(on_map(&c.doc, T) && on_map(&c.doc, U), "the rest is undone");
}

#[test]
fn undoing_a_re_point_leaves_a_later_re_point_back_to_the_same_system() {
    // Re-pointing away and back leaves the new hole just as the first
    // re-point did, its mark cleared, but it is another member's choice.
    for removed_before in [false, true] {
        let mut c = chain();
        if removed_before {
            repoint_at(&mut c, to(X), 4_000);
            repoint_at(&mut c, to(T), 5_000);
        }
        let mut b = second_member(&mut c);
        let removed = repoint_to(&mut c, X);
        sync(&mut c.doc, &mut b);
        for (target, at) in [(Z, 9_100), (X, 9_200)] {
            b.repoint_founding(&c.abc, to(target), t(at))
                .unwrap()
                .unwrap();
        }
        sync(&mut c.doc, &mut b);

        c.doc.undo_removal(&removed).unwrap();

        assert_leads_only_to(&c, X);
    }
}

#[test]
fn undoing_a_re_point_leaves_the_same_system_named_again_after_unknown() {
    let mut c = chain();
    let removed = repoint_to(&mut c, X);
    repoint_at(&mut c, Repoint::Unknown, 9_100);
    c.doc.name_unknown_system(&c.abc, X, t(9_200)).unwrap();

    c.doc.undo_removal(&removed).unwrap();

    assert_leads_only_to(&c, X);
}

#[test]
fn undoing_a_re_point_leaves_a_later_one_back_onto_a_hole_its_removed_end_hid() {
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let hidden = ConnectionId::founded(S, X, c.abc).unwrap();
    c.doc.add_connection_by_id(hidden, t(4_000)).unwrap();
    c.doc.mark_system_removed(X, t(5_000)).unwrap();
    let removed = repoint_to(&mut c, X);
    repoint_at(&mut c, to(Z), 9_100);
    repoint_at(&mut c, to(X), 9_200);

    c.doc.undo_removal(&removed).unwrap();

    assert_leads_only_to(&c, X);
}

#[test]
fn undoing_a_re_point_leaves_the_old_hole_removed_once_the_new_one_is() {
    let mut c = chain();
    let removed = repoint_to(&mut c, X);
    let new = ConnectionId::founded(S, X, c.abc).unwrap();
    c.doc.mark_connection_removed(new, t(9_100)).unwrap();

    c.doc.undo_removal(&removed).unwrap();

    let state = c.doc.state().unwrap();
    assert!(state.connections[&c.founded].removed_at.is_some());
    assert_eq!(state.connections[&new].removed_at, Some(t(9_100)));
}

#[test]
fn undoing_a_re_point_works_once_a_later_one_is_undone() {
    let mut c = chain();
    let first = repoint_to(&mut c, X);
    let later = repoint_at(&mut c, to(Z), 9_100);
    c.doc.undo_removal(&later).unwrap();
    assert_leads_only_to(&c, X);

    c.doc.undo_removal(&first).unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(founded_on(&state, &c.abc), Some(c.founded));
    assert_eq!(state.connections[&c.founded].removed_at, None);
    assert!(!on_map(&c.doc, X));
}

#[test]
fn undoing_unknown_leaves_the_signature_where_it_was_named_since() {
    let mut c = chain();
    let removed = repoint_at(&mut c, Repoint::Unknown, 9_000);
    c.doc.name_unknown_system(&c.abc, X, t(9_100)).unwrap();

    c.doc.undo_removal(&removed).unwrap();

    assert_leads_only_to(&c, X);
    assert!(on_map(&c.doc, T) && on_map(&c.doc, U), "the rest is undone");
}

/// Re-points ABC-123 onto the open end of S – X, already on the map.
fn repoint_onto_open(c: &mut Chain) -> (ConnectionId, Removed) {
    c.doc.add_system(X, t(4_000)).unwrap();
    let open = c.doc.add_connection(S, X, t(4_000)).unwrap();
    let onto = Repoint::To {
        target: X,
        onto: Some(open),
    };
    (open, repoint_at(c, onto, 9_000))
}

#[test]
fn undoing_a_re_point_onto_an_open_hole_leaves_the_signature_where_it_was_moved_since() {
    let mut c = chain();
    let (open, removed) = repoint_onto_open(&mut c);
    c.doc
        .lead_to(&c.abc, Z, ConnectionChoice::Decide, t(9_100))
        .unwrap();

    c.doc.undo_removal(&removed).unwrap();

    assert_leads_only_to(&c, Z);
    let state = c.doc.state().unwrap();
    assert_eq!(state.connections[&open].removed_at, None);
}

#[test]
fn undoing_a_re_point_onto_an_open_hole_works_once_that_hole_is_shown_with_a_twin() {
    // The view lists S – X under the twin's ID from then on, but it is the
    // same hole claiming ABC-123.
    let mut c = chain();
    let (open, removed) = repoint_onto_open(&mut c);
    let far = key(X, "YYY-111");
    c.doc.upsert_signature(&wormhole_sig(far, 9_050)).unwrap();
    let twin = c.doc.name_unknown_system(&far, S, t(9_100)).unwrap();
    assert_eq!(
        polarized_core::merged_twin(&c.doc.state().unwrap(), &open),
        Some(twin)
    );

    c.doc.undo_removal(&removed).unwrap();

    assert_leads_only_to_first(&c);
}

/// Asserts that ABC-123's first hole, to T, is back and alone claims it.
fn assert_leads_only_to_first(c: &Chain) {
    let state = c.doc.state().unwrap();
    assert_eq!(
        polarized_core::claimants(&state, &c.abc),
        [c.founded],
        "its first hole alone claims it"
    );
}

fn sig_in_s(doc: &MapDocument, hole: ConnectionId) -> Option<SigId> {
    doc.state().unwrap().connections[&hole]
        .wormhole_in(S)
        .unwrap()
        .sig_id
}

fn assert_unknown(doc: &MapDocument, key: &SignatureKey) {
    let state = doc.state().unwrap();
    assert!(!is_claimed(&state, key));
    assert!(unknown_systems(&state).any(|sig| sig.key() == *key));
}

#[test]
fn unknown_after_re_points_brings_the_unknown_system_back() {
    for targets in [&[X][..], &[X, Z], &[X, T, X]] {
        let mut c = chain();
        for (target, at) in targets.iter().zip(9_000..) {
            repoint_at(&mut c, to(*target), at);
        }

        repoint_at(&mut c, Repoint::Unknown, 9_100);

        assert_unknown(&c.doc, &c.abc);
        let named = c.doc.name_unknown_system(&c.abc, Z, t(9_200)).unwrap();
        assert_eq!(founded_on(&c.doc.state().unwrap(), &c.abc), Some(named));
    }
}

#[test]
fn undoing_unknown_and_then_the_re_point_before_it_brings_each_hole_back_claiming_it() {
    let mut c = chain();
    let re_point = repoint_to(&mut c, X);
    let unknown = repoint_at(&mut c, Repoint::Unknown, 9_100);
    let second = ConnectionId::founded(S, X, c.abc).unwrap();

    c.doc.undo_removal(&unknown).unwrap();

    assert_leads_only_to(&c, X);
    assert_eq!(sig_in_s(&c.doc, c.founded), None);

    c.doc.undo_removal(&re_point).unwrap();

    assert_leads_only_to_first(&c);
    let state = c.doc.state().unwrap();
    assert!(state.connections[&second].removed_at.is_some());
}

#[test]
fn undoing_a_re_point_leaves_the_signature_unknown_once_it_was_set_so() {
    let mut c = chain();
    let removed = repoint_to(&mut c, X);
    repoint_at(&mut c, Repoint::Unknown, 9_100);

    c.doc.undo_removal(&removed).unwrap();

    assert_unknown(&c.doc, &c.abc);
    let state = c.doc.state().unwrap();
    assert!(state.connections[&c.founded].removed_at.is_some());
}

#[test]
fn un_claiming_after_a_re_point_onto_an_open_hole_brings_the_unknown_system_back() {
    let mut c = chain();
    let (open, removed) = repoint_onto_open(&mut c);

    c.doc.unclaim_signature(open, S).unwrap();

    assert_unknown(&c.doc, &c.abc);

    c.doc.undo_removal(&removed).unwrap();

    assert_leads_only_to_first(&c);
}

#[test]
fn a_signature_re_pointed_onto_an_open_hole_can_be_led_to_another_open_hole() {
    let mut c = chain();
    repoint_onto_open(&mut c);
    c.doc.add_system(Z, t(4_000)).unwrap();
    let other = c.doc.add_connection(S, Z, t(4_000)).unwrap();

    let led = c
        .doc
        .lead_to(&c.abc, Z, ConnectionChoice::Decide, t(9_100))
        .unwrap();

    assert_eq!(led, polarized_core::LedTo::Claimed(other));
    assert_eq!(
        polarized_core::claimants(&c.doc.state().unwrap(), &c.abc),
        [other]
    );
}

#[test]
fn switching_a_re_pointed_hole_to_another_signature_leaves_the_first_unknown() {
    let mut c = chain();
    repoint_to(&mut c, X);
    let def = key(S, "DEF-456");
    c.doc.upsert_signature(&wormhole_sig(def, 2_000)).unwrap();
    let second = ConnectionId::founded(S, X, c.abc).unwrap();

    c.doc
        .switch_founding(second, S, Some(def.sig_id), t(9_100))
        .unwrap();

    assert_unknown(&c.doc, &c.abc);
}

#[test]
fn keeping_neither_of_two_members_re_points_brings_the_unknown_system_back() {
    let mut c = chain();
    let mut b = second_member(&mut c);
    repoint_to(&mut c, X);
    b.repoint_founding(&c.abc, to(Z), t(9_100))
        .unwrap()
        .unwrap();
    sync(&mut c.doc, &mut b);
    assert!(polarized_core::is_conflicting(
        &c.doc.state().unwrap(),
        &c.abc
    ));

    c.doc
        .resolve_conflict(&c.abc, None, t(9_200))
        .unwrap()
        .unwrap();

    assert_unknown(&c.doc, &c.abc);
}

/// Writes ABC-123 onto `hole`'s end in S, whatever else claims it.
fn force_claim(c: &mut Chain, hole: ConnectionId) {
    let claim = Wormhole {
        sig_id: Some(c.abc.sig_id),
        hole_type: None,
    };
    c.doc.force_wormhole(hole, S, &claim).unwrap();
}

#[test]
fn re_pointing_a_merged_hole_makes_both_entries_give_the_signature_up() {
    let mut c = chain();
    let bare = c.doc.add_connection(S, T, t(3_500)).unwrap();
    force_claim(&mut c, bare);

    let removed = repoint_to(&mut c, X);

    for entry in [c.founded, bare] {
        assert_eq!(sig_in_s(&c.doc, entry), None, "{entry}");
    }

    c.doc.undo_removal(&removed).unwrap();

    for entry in [c.founded, bare] {
        assert_eq!(sig_in_s(&c.doc, entry), Some(c.abc.sig_id), "{entry}");
    }
}

/// ABC-123 re-pointed from T to X by an earlier version, which left the
/// removed S – T claiming it.
fn re_pointed_by_an_earlier_version() -> Chain {
    let mut c = chain();
    repoint_to(&mut c, X);
    let first = c.founded;
    force_claim(&mut c, first);
    c
}

#[test]
fn unknown_makes_hidden_holes_give_the_signature_up_and_undo_gives_it_back_to_them() {
    let mut c = re_pointed_by_an_earlier_version();

    let removed = repoint_at(&mut c, Repoint::Unknown, 9_100);

    assert_unknown(&c.doc, &c.abc);

    c.doc.undo_removal(&removed).unwrap();

    assert_leads_only_to(&c, X);
    assert_eq!(sig_in_s(&c.doc, c.founded), Some(c.abc.sig_id));
}

#[test]
fn undoing_unknown_gives_nothing_back_to_a_hidden_hole_shown_again_since() {
    // Added again, S – T is a new hole: claiming ABC-123 beside S – X would
    // be a conflict nobody made.
    let mut c = re_pointed_by_an_earlier_version();
    let removed = repoint_at(&mut c, Repoint::Unknown, 9_100);
    c.doc.add_system(T, t(9_200)).unwrap();
    c.doc.add_connection_by_id(c.founded, t(9_200)).unwrap();

    c.doc.undo_removal(&removed).unwrap();

    let second = ConnectionId::founded(S, X, c.abc).unwrap();
    assert_eq!(
        polarized_core::claimants(&c.doc.state().unwrap(), &c.abc),
        [second]
    );
}
