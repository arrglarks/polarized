//! Conflicting claims (spec #100 §9): members' merged edits claim one
//! wormhole signature for more than one connection. Every claim stands; the
//! conflict exists only on read, until a member keeps one claim or none.

use polarized_core::{
    ActorId, CascadeError, ConnectionId, EditError, MapDocument, MapId, MapName, PeerSyncState,
    Removal, ScanGroup, SigId, Signature, SignatureGroup, SignatureKey, SystemId, Timestamp,
    claimants, conflict_cascade, is_claimed, is_conflicting, merged_twin, missing_cascade,
    signature_cascade, unknown_systems,
};

const H: SystemId = SystemId(31000001);
const S: SystemId = SystemId(31000002);
const T: SystemId = SystemId(31000003);
const Y: SystemId = SystemId(31000004);
const U: SystemId = SystemId(31000005);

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

fn id(a: SystemId, b: SystemId) -> ConnectionId {
    ConnectionId::new(a, b).unwrap()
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

/// Two members of a map with home H – S and S – Y, and S's wormhole
/// signature ABC-123, unclaimed.
fn two_members() -> (MapDocument, MapDocument, SignatureKey) {
    let mut a = MapDocument::create(
        MapId([4; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    a.add_system(H, t(1_000)).unwrap();
    a.set_homes(&polarized_core::Homes::new(H)).unwrap();
    a.add_system(S, t(1_000)).unwrap();
    a.add_connection(H, S, t(1_000)).unwrap();
    a.add_system(Y, t(1_000)).unwrap();
    a.add_connection(S, Y, t(1_000)).unwrap();
    let abc = key(S, "ABC-123");
    a.upsert_signature(&wormhole_sig(abc, 2_000)).unwrap();
    let mut b = MapDocument::empty(a.id(), ActorId(vec![2; 16]));
    sync(&mut a, &mut b);
    (a, b, abc)
}

/// Members' merged edits: A names T as where ABC-123 leads (founding
/// S:T@S/ABC-123, with T – U beyond) while B claims it for S – Y.
struct Conflict {
    a: MapDocument,
    b: MapDocument,
    abc: SignatureKey,
    founded: ConnectionId,
}

fn conflict() -> Conflict {
    let (mut a, mut b, abc) = two_members();
    let founded = a.name_unknown_system(&abc, T, t(3_000)).unwrap();
    a.add_system(U, t(3_000)).unwrap();
    a.add_connection(T, U, t(3_000)).unwrap();
    b.claim_signature(id(S, Y), &abc).unwrap();
    sync(&mut a, &mut b);
    Conflict { a, b, abc, founded }
}

#[test]
fn a_sig_claimed_for_two_connections_has_both_as_claimants() {
    let c = conflict();

    for doc in [&c.a, &c.b] {
        let state = doc.state().unwrap();
        assert_eq!(claimants(&state, &c.abc), [c.founded, id(S, Y)]);
        assert!(is_conflicting(&state, &c.abc));
    }
}

#[test]
fn only_visible_claimants_count_and_one_that_comes_back_brings_the_conflict_back() {
    let mut c = conflict();
    let removal = Removal {
        systems: Default::default(),
        connections: [id(S, Y)].into(),
        signatures: Default::default(),
    };
    let removed = c.a.remove(&removal, t(5_000)).unwrap();

    let state = c.a.state().unwrap();
    assert_eq!(claimants(&state, &c.abc), [c.founded], "its claim holds");
    assert!(!is_conflicting(&state, &c.abc));

    c.a.undo_removal(&removed).unwrap();

    assert!(is_conflicting(&c.a.state().unwrap(), &c.abc));
}

#[test]
fn a_sig_whose_claimants_are_all_removed_is_unknown_and_not_flagged() {
    let mut c = conflict();
    let removal = Removal {
        systems: [T, U, Y].into(),
        connections: [c.founded, id(S, Y), id(T, U)].into(),
        signatures: Default::default(),
    };
    c.a.remove(&removal, t(5_000)).unwrap();

    let state = c.a.state().unwrap();
    assert!(claimants(&state, &c.abc).is_empty());
    assert!(!is_conflicting(&state, &c.abc));
    assert!(!is_claimed(&state, &c.abc), "its unknown system comes back");
}

#[test]
fn a_collapsed_claimant_still_counts() {
    let mut c = conflict();
    c.a.mark_collapsed(id(S, Y), t(5_000)).unwrap();

    assert!(is_conflicting(&c.a.state().unwrap(), &c.abc));
}

#[test]
fn a_hole_the_view_shows_as_one_counts_as_one_claimant() {
    // A bare S – T and S:T@T/DEF-456, founded in T, show as one hole. ABC-123
    // claimed on it is written to both entries.
    let (mut a, _, abc) = two_members();
    a.add_system(T, t(3_000)).unwrap();
    let bare = a.add_connection(S, T, t(3_000)).unwrap();
    let def = key(T, "DEF-456");
    a.upsert_signature(&wormhole_sig(def, 3_000)).unwrap();
    let keyed = a.name_unknown_system(&def, S, t(3_000)).unwrap();
    a.claim_signature(bare, &abc).unwrap();

    let state = a.state().unwrap();
    assert_eq!(merged_twin(&state, &bare), Some(keyed));
    assert_eq!(claimants(&state, &abc), [keyed]);
    assert!(!is_conflicting(&state, &abc));
}

#[test]
fn removing_a_conflicted_sig_cascades_from_every_visible_claimant() {
    let c = conflict();

    let cascade = signature_cascade(&c.a.state().unwrap(), &c.abc).unwrap();

    assert_eq!(cascade.starts, [c.founded, id(S, Y)].into());
    assert_eq!(cascade.systems, [T, U, Y].into());
    assert_eq!(cascade.connections, [c.founded, id(S, Y), id(T, U)].into());
}

#[test]
fn a_paste_removing_a_conflicted_sig_cascades_from_every_visible_claimant() {
    let c = conflict();

    let missing = missing_cascade(&c.a.state().unwrap(), S, &[c.abc.sig_id].into()).unwrap();

    assert_eq!(missing.cascade.starts, [c.founded, id(S, Y)].into());
    assert_eq!(missing.cascade.systems, [T, U, Y].into());
}

#[test]
fn keeping_a_later_claim_removes_the_founding_loser_and_keeps_the_sig() {
    let mut c = conflict();

    let removed =
        c.a.resolve_conflict(&c.abc, Some(id(S, Y)), t(9_000))
            .unwrap()
            .unwrap();

    let state = c.a.state().unwrap();
    assert!(state.signatures.contains_key(&c.abc), "the sig is kept");
    assert_eq!(claimants(&state, &c.abc), [id(S, Y)]);
    assert!(!is_conflicting(&state, &c.abc));
    for s in [T, U] {
        assert_eq!(state.systems[&s].removed_at, Some(t(9_000)), "{s}");
    }
    for gone in [c.founded, id(T, U)] {
        assert_eq!(
            state.connections[&gone].removed_at,
            Some(t(9_000)),
            "{gone}"
        );
    }
    assert_eq!(
        state.connections[&c.founded].wormhole_in(S).unwrap().sig_id,
        None,
        "the removed founding loser gives the sig up, as re-pointing it would"
    );

    c.a.undo_removal(&removed).unwrap();

    let state = c.a.state().unwrap();
    assert!(is_conflicting(&state, &c.abc));
    assert_eq!(state.connections[&c.founded].removed_at, None);
    assert_eq!(claimants(&state, &c.abc), [c.founded, id(S, Y)]);
}

#[test]
fn un_claiming_the_kept_claim_brings_the_unknown_system_back() {
    let mut c = conflict();
    c.a.resolve_conflict(&c.abc, Some(id(S, Y)), t(9_000))
        .unwrap()
        .unwrap();

    c.a.unclaim_signature(id(S, Y), S).unwrap();

    assert!(unknown_systems(&c.a.state().unwrap()).any(|sig| sig.key() == c.abc));
}

#[test]
fn undoing_a_fix_another_member_made_too_leaves_the_removed_loser_without_the_sig() {
    // Both fixes mark the founding loser, so undo can't bring it back, nor
    // write the sig on it.
    let mut c = conflict();
    let removed =
        c.a.resolve_conflict(&c.abc, Some(id(S, Y)), t(9_000))
            .unwrap()
            .unwrap();
    c.b.resolve_conflict(&c.abc, Some(id(S, Y)), t(9_100))
        .unwrap()
        .unwrap();
    sync(&mut c.a, &mut c.b);

    c.a.undo_removal(&removed).unwrap();
    c.a.unclaim_signature(id(S, Y), S).unwrap();

    let state = c.a.state().unwrap();
    let loser = &state.connections[&c.founded];
    assert!(loser.removed_at.is_some());
    assert_eq!(loser.wormhole_in(S).unwrap().sig_id, None);
    assert!(unknown_systems(&state).any(|sig| sig.key() == c.abc));
}

#[test]
fn undoing_a_fix_leaves_the_sig_where_it_was_named_since() {
    let mut c = conflict();
    let removed =
        c.a.resolve_conflict(&c.abc, None, t(9_000))
            .unwrap()
            .unwrap();
    let named = c.a.name_unknown_system(&c.abc, H, t(9_100)).unwrap();

    c.a.undo_removal(&removed).unwrap();

    let state = c.a.state().unwrap();
    assert_eq!(claimants(&state, &c.abc), [named]);
    assert!(state.connections[&c.founded].removed_at.is_some());
    assert_eq!(state.systems[&U].removed_at, None, "the rest is undone");
}

#[test]
fn undoing_a_fix_gives_nothing_back_to_a_loser_removed_since() {
    // Neither claimant is founded on the sig, so the fix removes nothing.
    // S – Y, removed since, would claim it again once shown again.
    let (mut a, mut b, abc) = two_members();
    a.add_system(T, t(3_000)).unwrap();
    let other = a.add_connection(S, T, t(3_000)).unwrap();
    a.claim_signature(other, &abc).unwrap();
    b.claim_signature(id(S, Y), &abc).unwrap();
    sync(&mut a, &mut b);
    let removed = a.resolve_conflict(&abc, None, t(9_000)).unwrap().unwrap();
    a.mark_connection_removed(id(S, Y), t(9_100)).unwrap();

    a.undo_removal(&removed).unwrap();

    let state = a.state().unwrap();
    assert_eq!(claimants(&state, &abc), [other]);
    let loser = &state.connections[&id(S, Y)];
    assert_eq!(loser.wormhole_in(S).unwrap().sig_id, None);
    a.unclaim_signature(other, S).unwrap();
    assert!(unknown_systems(&a.state().unwrap()).any(|sig| sig.key() == abc));
}

#[test]
fn undoing_a_fix_another_member_made_too_gives_the_sig_back_to_no_loser() {
    let mut c = conflict();
    let removed =
        c.a.resolve_conflict(&c.abc, None, t(9_000))
            .unwrap()
            .unwrap();
    c.b.resolve_conflict(&c.abc, None, t(9_100))
        .unwrap()
        .unwrap();
    sync(&mut c.a, &mut c.b);

    c.a.undo_removal(&removed).unwrap();

    assert!(unknown_systems(&c.a.state().unwrap()).any(|sig| sig.key() == c.abc));
}

#[test]
fn keeping_the_founding_claim_un_claims_the_later_one_as_a_plain_edit() {
    let mut c = conflict();
    let state = c.a.state().unwrap();
    assert_eq!(
        conflict_cascade(&state, &c.abc, Some(c.founded)),
        Err(CascadeError::NotClaimed { system: S }),
        "nothing to preview"
    );

    let removed =
        c.a.resolve_conflict(&c.abc, Some(c.founded), t(9_000))
            .unwrap()
            .unwrap();

    assert!(removed.marks.is_empty());
    let state = c.a.state().unwrap();
    assert_eq!(claimants(&state, &c.abc), [c.founded]);
    assert_eq!(
        state.connections[&id(S, Y)].wormhole_in(S).unwrap().sig_id,
        None
    );
    assert_eq!(state.connections[&id(S, Y)].removed_at, None);
}

#[test]
fn keeping_neither_brings_the_unknown_system_back() {
    let mut c = conflict();

    let cascade = conflict_cascade(&c.a.state().unwrap(), &c.abc, None).unwrap();
    assert_eq!(cascade.starts, [c.founded].into());

    c.a.resolve_conflict(&c.abc, None, t(9_000))
        .unwrap()
        .unwrap();

    let state = c.a.state().unwrap();
    assert!(!is_claimed(&state, &c.abc));
    assert!(unknown_systems(&state).any(|sig| sig.key() == c.abc));
    assert_eq!(state.connections[&id(S, Y)].removed_at, None);
    assert_eq!(state.connections[&c.founded].removed_at, Some(t(9_000)));
}

#[test]
fn keeping_a_connection_that_does_not_claim_the_sig_is_refused() {
    let mut c = conflict();

    let refused = c.a.resolve_conflict(&c.abc, Some(id(H, S)), t(9_000));

    assert_eq!(
        refused,
        Err(EditError::NotAClaimant {
            signature: c.abc,
            connection: id(H, S),
        })
    );
    assert!(is_conflicting(&c.a.state().unwrap(), &c.abc));
}

#[test]
fn two_sigs_on_one_end_is_not_flagged_and_the_losing_sig_is_unknown_again() {
    let (mut a, mut b, abc) = two_members();
    let def = key(S, "DEF-456");
    a.upsert_signature(&wormhole_sig(def, 2_000)).unwrap();
    sync(&mut a, &mut b);
    a.claim_signature(id(S, Y), &abc).unwrap();
    b.claim_signature(id(S, Y), &def).unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    let held = state.connections[&id(S, Y)]
        .wormhole_in(S)
        .unwrap()
        .sig_id
        .unwrap();
    let (kept, lost) = if held == abc.sig_id {
        (abc, def)
    } else {
        (def, abc)
    };
    assert!(!is_conflicting(&state, &kept));
    assert_eq!(claimants(&state, &kept), [id(S, Y)]);
    assert!(claimants(&state, &lost).is_empty());
    assert!(
        unknown_systems(&state).any(|sig| sig.key() == lost),
        "the losing sig's unknown system reappears"
    );
}
