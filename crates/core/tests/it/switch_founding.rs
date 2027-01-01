//! Switching a connection's founding signature (#397): another connection,
//! founded on the right signature or on none, takes its place between the
//! same two systems.

use polarized_core::{
    ActorId, ConnectionChoice, ConnectionId, EditError, EolStage, HoleType, Homes, MapDocument,
    MapId, MapName, MapState, MassState, PeerSyncState, Repoint, ScanGroup, SigId, Signature,
    SignatureGroup, SignatureKey, SystemId, Timestamp, Wormhole, claimants, founded_on, is_claimed,
    merged_twin, unknown_systems,
};

use crate::no_data::NoData;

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

fn add_sig(doc: &mut MapDocument, key: SignatureKey, at: i64) {
    doc.upsert_signature(&Signature {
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
    })
    .unwrap();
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

fn hole(code: &str) -> HoleType {
    HoleType::parse(code).unwrap()
}

/// Home S with the wrong signature ABC-123 and the right one XYZ-789; the
/// connection to T is founded on ABC-123, T's end claims FAR-111, and U
/// lies beyond T.
struct Chain {
    doc: MapDocument,
    wrong: SignatureKey,
    right: SignatureKey,
    far: SignatureKey,
    old: ConnectionId,
}

fn chain() -> Chain {
    let mut doc = MapDocument::create(
        MapId([3; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(S, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(S)).unwrap();
    let wrong = key(S, "ABC-123");
    let right = key(S, "XYZ-789");
    let far = key(T, "FAR-111");
    add_sig(&mut doc, wrong, 2_000);
    doc.set_signature_hole(&wrong, Some(&hole("H296"))).unwrap();
    doc.report_signature_eol(&wrong, EolStage::Eol4h, t(2_500))
        .unwrap();
    let old = doc.name_unknown_system(&wrong, T, t(3_000)).unwrap();
    add_sig(&mut doc, far, 3_500);
    doc.set_signature_hole(&far, Some(&hole("K162"))).unwrap();
    doc.claim_signature(old, &far).unwrap();
    doc.report_mass(old, MassState::Critical, t(3_600)).unwrap();
    doc.add_system(U, t(3_000)).unwrap();
    doc.add_connection(T, U, t(3_000)).unwrap();
    add_sig(&mut doc, right, 4_000);
    doc.set_signature_hole(&right, Some(&hole("B274"))).unwrap();
    Chain {
        doc,
        wrong,
        right,
        far,
        old,
    }
}

fn unknowns(state: &MapState) -> Vec<SignatureKey> {
    unknown_systems(state).map(|s| s.key()).collect()
}

fn bare() -> ConnectionId {
    ConnectionId::new(S, T).unwrap()
}

/// What a member sees of the map: undo may leave removed entries behind.
fn assert_same_view(now: &MapState, before: &MapState) {
    let shown = |s: &MapState| {
        s.connections
            .values()
            .filter(|c| c.removed_at.is_none())
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(now), shown(before));
    assert_eq!(now.systems, before.systems);
    assert_eq!(now.signatures, before.signatures);
    assert_eq!(unknowns(now), unknowns(before));
}

#[test]
fn switching_founds_the_connection_on_the_new_signature_with_only_its_details() {
    let mut c = chain();

    let (new, _) = c
        .doc
        .switch_founding(c.old, S, Some(c.right.sig_id), t(9_000))
        .unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(new, ConnectionId::founded(S, T, c.right).unwrap());
    assert_eq!(founded_on(&state, &c.right), Some(new));
    let line = &state.connections[&new];
    assert_eq!(line.first_seen, t(4_000));
    assert_eq!(line.wormhole_in(S).unwrap().hole_type, Some(hole("B274")));
    assert_eq!((&line.eol, &line.mass), (&None, &None));
    let end = line.wormhole_in(T).unwrap();
    assert_eq!(end.sig_id, Some(c.far.sig_id), "the far end's sig moves");
    assert_eq!(end.hole_type, Some(hole("K162")));
    assert_eq!(state.connections[&c.old].removed_at, Some(t(9_000)));
    assert_eq!(unknowns(&state), [c.wrong], "its unknown system is back");
}

#[test]
fn switching_takes_nothing_beyond_the_connection() {
    let mut c = chain();

    c.doc
        .switch_founding(c.old, S, Some(c.right.sig_id), t(9_000))
        .unwrap();

    let state = c.doc.state().unwrap();
    assert!(state.systems.values().all(|s| s.removed_at.is_none()));
    let beyond = ConnectionId::new(T, U).unwrap();
    assert_eq!(state.connections[&beyond].removed_at, None);
}

#[test]
fn switching_to_none_leaves_a_bare_connection_the_right_signature_can_claim() {
    let mut c = chain();

    let (new, _) = c.doc.switch_founding(c.old, S, None, t(9_000)).unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(new, bare());
    let line = &state.connections[&new];
    assert_eq!(line.first_seen, t(9_000));
    assert_eq!(line.wormhole_in(S).unwrap().sig_id, None);
    assert_eq!(line.wormhole_in(S).unwrap().hole_type, None);
    assert_eq!((&line.eol, &line.mass), (&None, &None));
    assert_eq!(line.wormhole_in(T).unwrap().sig_id, Some(c.far.sig_id));
    assert_eq!(unknowns(&state), [c.wrong, c.right]);

    c.doc.claim_signature(new, &c.right).unwrap();
    assert!(is_claimed(&c.doc.state().unwrap(), &c.right));
}

#[test]
fn undo_puts_the_old_connection_back_with_its_details() {
    for to in [Some("XYZ-789"), None] {
        let mut c = chain();
        let before = c.doc.state().unwrap();
        let to = to.map(|s| SigId::parse(s).unwrap());

        let (_, removed) = c.doc.switch_founding(c.old, S, to, t(9_000)).unwrap();
        c.doc.undo_removal(&removed.unwrap()).unwrap();

        assert_same_view(&c.doc.state().unwrap(), &before);
    }
}

#[test]
fn a_merged_bare_twin_goes_or_is_started_afresh_and_undo_restores_it() {
    for to in [Some("XYZ-789"), None] {
        let mut c = chain();
        c.doc.add_connection(S, T, t(1_500)).unwrap();
        assert_eq!(
            merged_twin(&c.doc.state().unwrap(), &c.old),
            Some(bare()),
            "shown as one"
        );
        c.doc.set_hole_type(c.old, S, Some(&hole("C140"))).unwrap();
        let before = c.doc.state().unwrap();
        let to = to.map(|s| SigId::parse(s).unwrap());

        let (new, removed) = c.doc.switch_founding(c.old, S, to, t(9_000)).unwrap();

        let state = c.doc.state().unwrap();
        let shown: Vec<_> = state
            .connections
            .values()
            .filter(|c| c.id.same_pair(&bare()) && c.removed_at.is_none())
            .collect();
        assert_eq!(shown.len(), 1, "one connection, not two");
        assert_eq!(shown[0].id, new);
        assert_ne!(shown[0].first_seen, t(1_500));
        assert_ne!(
            shown[0].wormhole_in(S).unwrap().hole_type,
            Some(hole("C140"))
        );

        c.doc.undo_removal(&removed.unwrap()).unwrap();
        assert_same_view(&c.doc.state().unwrap(), &before);
    }
}

#[test]
fn switching_to_none_leaves_another_bare_connection_of_the_pair_as_it_is() {
    let mut c = chain();
    c.doc.add_connection(S, T, t(5_000)).unwrap();
    // Two signature-keyed connections, so the bare one is shown apart.
    let other = key(S, "OTH-222");
    add_sig(&mut c.doc, other, 5_000);
    c.doc.name_unknown_system(&other, T, t(5_000)).unwrap();
    let before = c.doc.state().unwrap().connections[&bare()].clone();

    let (new, _) = c.doc.switch_founding(c.old, S, None, t(9_000)).unwrap();

    assert_eq!(new, bare());
    assert_eq!(c.doc.state().unwrap().connections[&bare()], before);
}

#[test]
fn switching_back_by_hand_gives_the_first_signature_its_connection_again() {
    let mut c = chain();
    let (new, _) = c
        .doc
        .switch_founding(c.old, S, Some(c.right.sig_id), t(9_000))
        .unwrap();

    let (back, _) = c
        .doc
        .switch_founding(new, S, Some(c.wrong.sig_id), t(9_500))
        .unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(back, c.old);
    assert_eq!(founded_on(&state, &c.wrong), Some(c.old));
    assert_eq!(unknowns(&state), [c.right]);
    assert_eq!(state.connections[&back].mass, None, "a new hole");
}

#[test]
fn an_edit_made_without_seeing_the_switch_doesnt_bring_the_old_connection_back() {
    let mut c = chain();
    let mut peer = MapDocument::load(c.doc.id(), ActorId(vec![2; 16]), &c.doc.save()).unwrap();
    peer.report_mass(c.old, MassState::Reduced, t(8_000))
        .unwrap();
    let (new, _) = c
        .doc
        .switch_founding(c.old, S, Some(c.right.sig_id), t(9_000))
        .unwrap();

    sync(&mut c.doc, &mut peer);

    let state = c.doc.state().unwrap();
    assert_eq!(state, peer.state().unwrap());
    assert!(state.connections[&c.old].removed_at.is_some());
    assert_eq!(state.connections[&new].mass, None);
}

#[test]
fn the_same_signature_writes_nothing() {
    let mut c = chain();
    let heads = c.doc.heads();

    let (same, removed) = c
        .doc
        .switch_founding(c.old, S, Some(c.wrong.sig_id), t(9_000))
        .unwrap();

    assert_eq!((same, removed), (c.old, None));
    assert_eq!(c.doc.heads(), heads);
}

#[test]
fn a_claimed_or_missing_signature_and_an_end_without_a_founding_one_are_refused() {
    let mut c = chain();
    let taken = key(S, "OTH-222");
    add_sig(&mut c.doc, taken, 5_000);
    let by = c.doc.name_unknown_system(&taken, U, t(5_000)).unwrap();
    let missing = key(S, "NOP-000");
    let heads = c.doc.heads();

    let mut switch = |end, to: SignatureKey| {
        c.doc
            .switch_founding(c.old, end, Some(to.sig_id), t(9_000))
            .unwrap_err()
    };
    assert_eq!(
        switch(S, taken),
        EditError::AlreadyClaimed {
            signature: taken,
            by
        }
    );
    assert_eq!(switch(S, missing), EditError::UnknownSignature(missing));
    assert_eq!(
        switch(T, c.far),
        EditError::NotFounding {
            connection: c.old,
            system: T
        }
    );
    assert_eq!(c.doc.heads(), heads, "nothing written");
}

#[test]
fn undoing_a_switch_leaves_a_later_re_point_of_the_new_signature() {
    let mut c = chain();
    let (new, removed) = c
        .doc
        .switch_founding(c.old, S, Some(c.right.sig_id), t(9_000))
        .unwrap();
    for (target, at) in [(X, 9_100), (T, 9_200)] {
        let repoint = Repoint::To { target, onto: None };
        c.doc
            .repoint_founding(&c.right, repoint, t(at), &NoData)
            .unwrap()
            .unwrap();
    }

    c.doc.undo_removal(&removed.unwrap()).unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(state.connections[&new].removed_at, None);
    assert_eq!(founded_on(&state, &c.right), Some(new));
    assert_eq!(state.connections[&c.old].removed_at, Some(t(9_000)));
    assert!(!is_claimed(&state, &c.wrong), "still unknown");
}

#[test]
fn undoing_a_switch_leaves_the_old_signature_where_it_was_named_since() {
    for to in [Some("XYZ-789"), None] {
        let mut c = chain();
        let to = to.map(|s| SigId::parse(s).unwrap());
        let (new, removed) = c.doc.switch_founding(c.old, S, to, t(9_000)).unwrap();
        let named = c.doc.name_unknown_system(&c.wrong, X, t(9_100)).unwrap();

        c.doc.undo_removal(&removed.unwrap()).unwrap();

        let state = c.doc.state().unwrap();
        assert_eq!(claimants(&state, &c.wrong), [named]);
        assert_eq!(claimants(&state, &c.far), [new], "the switch stands");
        assert_eq!(state.connections[&c.old].removed_at, Some(t(9_000)));
    }
}

#[test]
fn undoing_a_switch_leaves_the_far_signature_where_it_was_moved_since() {
    let mut c = chain();
    let (_, removed) = c
        .doc
        .switch_founding(c.old, S, Some(c.right.sig_id), t(9_000))
        .unwrap();
    c.doc
        .lead_to(&c.far, X, ConnectionChoice::Decide, t(9_100), &NoData)
        .unwrap();

    c.doc.undo_removal(&removed.unwrap()).unwrap();

    let state = c.doc.state().unwrap();
    assert_eq!(claimants(&state, &c.wrong), [c.old], "the switch is undone");
    let moved = ConnectionId::founded(T, X, c.far).unwrap();
    assert_eq!(claimants(&state, &c.far), [moved]);
}

#[test]
fn undoing_a_switch_works_when_another_connection_claimed_the_old_signature_before() {
    let mut c = chain();
    c.doc.add_system(X, t(4_000)).unwrap();
    let other = c.doc.add_connection(S, X, t(4_000)).unwrap();
    let claim = Wormhole {
        sig_id: Some(c.wrong.sig_id),
        hole_type: None,
    };
    c.doc.force_wormhole(other, S, &claim).unwrap();
    let before = c.doc.state().unwrap();

    let (_, removed) = c
        .doc
        .switch_founding(c.old, S, Some(c.right.sig_id), t(9_000))
        .unwrap();
    c.doc.undo_removal(&removed.unwrap()).unwrap();

    assert_same_view(&c.doc.state().unwrap(), &before);
}
