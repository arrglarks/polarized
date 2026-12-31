//! Removing a connection takes only the connection (ADR 0024). D numbers are
//! those of #745.
//!
//! What the three triggers that also take signatures write: the Connection
//! panel's Remove, removing a claimed signature, and a paste's offer.

use std::collections::BTreeSet;
use std::time::Duration;

use polarized_core::{
    ActorId, CascadeError, ConnectionId, HoleSpawns, HoleType, HoleTypeInfo, HoleTypes, Homes,
    MapDocument, MapId, MapName, MapState, MassState, PeerSyncState, Removal, Removed, ScanGroup,
    SigId, Signature, SignatureGroup, SignatureKey, SpawnClass, SystemClasses, SystemId,
    TargetClass, Timestamp, Wormhole, claimants, connection_removal, missing_removal,
    signature_removal, unknown_systems,
};

/// The home, with H – A – B – C.
const H: SystemId = SystemId(31000001);
const A: SystemId = SystemId(31000002);
const B: SystemId = SystemId(31000003);
const C: SystemId = SystemId(31000004);
const D: SystemId = SystemId(31000006);

fn t(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis)
}

fn id(a: SystemId, b: SystemId) -> ConnectionId {
    ConnectionId::new(a, b).unwrap()
}

fn sig_ids(ids: &[&str]) -> BTreeSet<SigId> {
    ids.iter().map(|id| SigId::parse(id).unwrap()).collect()
}

/// A map that home H and the connections `links` are on.
fn map(links: &[(SystemId, SystemId)]) -> MapDocument {
    let mut doc = MapDocument::create(
        MapId([7; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(H, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(H)).unwrap();
    for &(a, b) in links {
        connect(&mut doc, a, b);
    }
    doc
}

fn connect(doc: &mut MapDocument, a: SystemId, b: SystemId) -> ConnectionId {
    for system in [a, b] {
        doc.add_system(system, t(1_000)).unwrap();
    }
    doc.add_connection(a, b, t(1_000)).unwrap()
}

/// Adds wormhole signature `sig_id` in `system`, as a paste does.
fn scan(doc: &mut MapDocument, system: SystemId, sig_id: &str) -> SignatureKey {
    scan_as(doc, system, sig_id, SignatureGroup::Wormhole)
}

fn scan_as(
    doc: &mut MapDocument,
    system: SystemId,
    sig_id: &str,
    group: SignatureGroup,
) -> SignatureKey {
    let key = SignatureKey {
        system_id: system,
        sig_id: SigId::parse(sig_id).unwrap(),
    };
    doc.upsert_signature(&Signature {
        system_id: key.system_id,
        sig_id: key.sig_id,
        scan_group: ScanGroup::CosmicSignature,
        group,
        name: None,
        signal_strength: 100.0,
        created_at: t(2_000),
        updated_at: t(2_000),
        hole_type: None,
        class: None,
        size: None,
        eol: None,
        mass: None,
    })
    .unwrap();
    key
}

/// The same, claimed for `connection`.
fn claim(
    doc: &mut MapDocument,
    connection: ConnectionId,
    system: SystemId,
    sig_id: &str,
) -> SignatureKey {
    let key = scan(doc, system, sig_id);
    doc.claim_signature(connection, &key).unwrap();
    key
}

/// Static data that knows no hole type and no class.
struct NoData;

impl HoleTypes for NoData {
    fn lookup(&self, _: &HoleType) -> Option<HoleTypeInfo> {
        None
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

impl HoleSpawns for NoData {
    fn hole_type_codes(&self) -> Vec<HoleType> {
        Vec::new()
    }

    fn spawn_classes(&self, _: &HoleType) -> Option<Vec<SpawnClass>> {
        None
    }

    fn statics_of(&self, _: SystemId) -> Vec<HoleType> {
        Vec::new()
    }
}

impl SystemClasses for NoData {
    fn class_of(&self, _: SystemId) -> Option<TargetClass> {
        None
    }
}

/// A second member's copy of `doc`.
fn copy(doc: &mut MapDocument) -> MapDocument {
    let mut other = MapDocument::empty(doc.id(), ActorId(vec![2; 16]));
    sync(doc, &mut other);
    other
}

/// Claims `key` for `connection` whoever else claims it, as merged edits do.
fn claim_too(doc: &mut MapDocument, connection: ConnectionId, key: SignatureKey) {
    let wormhole = Wormhole {
        sig_id: Some(key.sig_id),
        hole_type: None,
    };
    doc.force_wormhole(connection, key.system_id, &wormhole)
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

fn remove(doc: &mut MapDocument, removal: &Removal) -> Removed {
    doc.remove(removal, t(9_000)).unwrap()
}

fn removed_connections(state: &MapState) -> Vec<ConnectionId> {
    let removed = (state.connections.values()).filter(|c| c.removed_at.is_some());
    removed.map(|c| c.id).collect()
}

fn removed_systems(state: &MapState) -> Vec<SystemId> {
    let removed = (state.systems.values()).filter(|s| s.removed_at.is_some());
    removed.map(|s| s.id).collect()
}

fn unknown(state: &MapState) -> Vec<SignatureKey> {
    unknown_systems(state).map(Signature::key).collect()
}

// ----- The connection itself (D12, D13) -----

#[test]
fn removing_a_connection_marks_only_it_and_deletes_its_signatures_at_both_ends() {
    let mut doc = map(&[(H, A), (A, B), (B, C)]);
    let near = claim(&mut doc, id(A, B), A, "ABC-123");
    let far = claim(&mut doc, id(A, B), B, "DEF-456");
    let other = claim(&mut doc, id(B, C), B, "GHI-789");

    let removal = connection_removal(&doc.state().unwrap(), id(A, B)).unwrap();
    remove(&mut doc, &removal);

    let state = doc.state().unwrap();
    assert_eq!(removed_connections(&state), [id(A, B)]);
    assert_eq!(removed_systems(&state), []);
    assert!(!state.signatures.contains_key(&near));
    assert!(!state.signatures.contains_key(&far));
    assert!(state.signatures.contains_key(&other));
    assert_eq!(unknown(&state), []);
}

/// What it takes doesn't depend on what anchors which end.
#[test]
fn a_system_left_without_connections_is_not_marked_either() {
    let mut doc = map(&[(H, A), (C, D)]);

    for connection in [id(H, A), id(C, D)] {
        let removal = connection_removal(&doc.state().unwrap(), connection).unwrap();
        assert_eq!(removal.connections, [connection].into());
        remove(&mut doc, &removal);
    }

    assert_eq!(removed_systems(&doc.state().unwrap()), []);
}

#[test]
fn a_hole_recorded_twice_goes_whole_with_the_signatures_on_either_entry() {
    let mut doc = map(&[(H, A)]);
    let bare = connect(&mut doc, A, B);
    let far = claim(&mut doc, bare, B, "DEF-456");
    let near = scan(&mut doc, A, "ABC-123");
    let founded = doc.name_unknown_system(&near, B, t(3_000)).unwrap();

    for start in [bare, founded] {
        let removal = connection_removal(&doc.state().unwrap(), start).unwrap();
        assert_eq!(removal.connections, [bare, founded].into());
        assert_eq!(removal.signatures, [near, far].into());
    }
}

/// D15: that also settles a conflicting claim.
#[test]
fn a_signature_another_connection_on_the_map_claims_stays() {
    let mut c = conflict();

    let removal = connection_removal(&c.doc.state().unwrap(), id(A, B)).unwrap();
    assert_eq!(removal.connections, [id(A, B)].into());
    assert_eq!(removal.signatures, [c.at_b].into());
    remove(&mut c.doc, &removal);

    let state = c.doc.state().unwrap();
    assert_eq!(claimants(&state, &c.disputed), [id(A, C)]);
    assert_eq!(unknown(&state), []);

    // The removed one still has it stored, but claims it no longer (#611).
    let removal = connection_removal(&state, id(A, C)).unwrap();
    assert_eq!(removal.signatures, [c.disputed, c.at_c].into());
}

#[test]
fn a_connection_off_the_map_cannot_be_removed() {
    let mut doc = map(&[(H, A)]);
    let refused = |doc: &MapDocument, connection| {
        let removal = connection_removal(&doc.state().unwrap(), connection);
        assert_eq!(removal, Err(CascadeError::NotOnMap(connection)));
    };
    refused(&doc, id(A, B));
    doc.mark_connection_removed(id(H, A), t(5_000)).unwrap();
    refused(&doc, id(H, A));
}

// ----- A claimed signature, and a paste's offer (D13, D15) -----

#[test]
fn removing_a_claimed_signature_takes_the_connections_signatures_at_both_ends() {
    let mut doc = map(&[(H, A), (A, B), (B, C)]);
    let near = claim(&mut doc, id(A, B), A, "ABC-123");
    let far = claim(&mut doc, id(A, B), B, "DEF-456");

    // On either end's row.
    for key in [near, far] {
        let removal = signature_removal(&doc.state().unwrap(), &key).unwrap();
        assert_eq!(removal.connections, [id(A, B)].into());
        assert_eq!(removal.signatures, [near, far].into());
    }

    let unclaimed = scan(&mut doc, A, "GHI-789");
    assert_eq!(
        signature_removal(&doc.state().unwrap(), &unclaimed),
        Err(CascadeError::NotClaimed { system: A })
    );
}

#[test]
fn a_pastes_offer_takes_what_each_missing_signature_does() {
    let mut doc = map(&[(H, A), (A, B), (A, C), (B, C)]);
    let to_b = claim(&mut doc, id(A, B), A, "AAA-111");
    let at_b = claim(&mut doc, id(A, B), B, "BBB-111");
    let to_c = claim(&mut doc, id(A, C), A, "AAA-222");
    let unclaimed = scan(&mut doc, A, "AAA-333");
    let elsewhere = claim(&mut doc, id(B, C), B, "BBB-222");

    let missing = sig_ids(&["AAA-111", "AAA-222", "AAA-333", "AAA-999", "BBB-222"]);
    let removal = missing_removal(&doc.state().unwrap(), A, &missing);
    assert_eq!(removal.connections, [id(A, B), id(A, C)].into());
    // AAA-999 isn't in A, and neither is BBB-222.
    assert_eq!(removal.signatures, [to_b, to_c, unclaimed, at_b].into());
    remove(&mut doc, &removal);

    let state = doc.state().unwrap();
    assert_eq!(unknown(&state), []);
    assert_eq!(claimants(&state, &elsewhere), [id(B, C)]);
}

/// H – A, and A's ABC-123 claimed for both A – B and A – C, each with a
/// signature at its far end.
struct Conflict {
    doc: MapDocument,
    disputed: SignatureKey,
    at_b: SignatureKey,
    at_c: SignatureKey,
}

fn conflict() -> Conflict {
    let mut doc = map(&[(H, A), (A, B), (A, C)]);
    let disputed = claim(&mut doc, id(A, B), A, "ABC-123");
    claim_too(&mut doc, id(A, C), disputed);
    let at_b = claim(&mut doc, id(A, B), B, "BBB-111");
    let at_c = claim(&mut doc, id(A, C), C, "CCC-111");
    Conflict {
        doc,
        disputed,
        at_b,
        at_c,
    }
}

/// D15: one of the far ends' may belong to a live hole.
#[test]
fn removing_a_disputed_signature_takes_every_claimant_but_not_the_far_signatures() {
    let mut c = conflict();
    let unclaimed = scan(&mut c.doc, A, "GHI-789");
    let state = c.doc.state().unwrap();

    let by_row = signature_removal(&state, &c.disputed).unwrap();
    let by_paste = missing_removal(&state, A, &sig_ids(&["ABC-123", "GHI-789"]));

    for (removal, also) in [(by_row, vec![]), (by_paste, vec![unclaimed])] {
        assert_eq!(removal.connections, [id(A, B), id(A, C)].into());
        let deleted: BTreeSet<_> = [c.disputed].into_iter().chain(also).collect();
        assert_eq!(removal.signatures, deleted);
    }

    let removal = signature_removal(&state, &c.disputed).unwrap();
    let removed = remove(&mut c.doc, &removal);
    let after = c.doc.state().unwrap();
    assert_eq!(unknown(&after), [unclaimed, c.at_b, c.at_c]);

    c.doc.undo_removal(&removed).unwrap();
    let after = c.doc.state().unwrap();
    assert_eq!(after.connections, state.connections);
    assert_eq!(after.signatures, state.signatures);
}

/// The hole that BBB-111 belongs to may be the disputed one, which may live.
#[test]
fn a_far_signature_is_kept_if_any_claim_that_goes_with_it_was_disputed() {
    let mut c = conflict();
    let certain = scan(&mut c.doc, A, "GHI-789");
    let second = c.doc.name_unknown_system(&certain, B, t(3_000)).unwrap();
    claim_too(&mut c.doc, second, c.at_b);

    let missing = sig_ids(&["ABC-123", "GHI-789"]);
    let removal = missing_removal(&c.doc.state().unwrap(), A, &missing);

    assert_eq!(removal.connections, [id(A, B), id(A, C), second].into());
    assert_eq!(removal.signatures, [c.disputed, certain].into());
}

// ----- Other members, and undo (D19, D20) -----

#[test]
fn what_a_peer_maps_beyond_the_connection_meanwhile_is_untouched() {
    let mut ours = map(&[(H, A), (A, B)]);
    claim(&mut ours, id(A, B), A, "ABC-123");
    let mut peer = copy(&mut ours);

    let removal = connection_removal(&ours.state().unwrap(), id(A, B)).unwrap();
    remove(&mut ours, &removal);
    // The peer jumps through it, edits it and maps on.
    let jump = peer.map_jump(A, B, t(9_500), &NoData).unwrap();
    assert!(jump.was_connected);
    peer.report_mass(id(A, B), MassState::Reduced, t(9_500))
        .unwrap();
    peer.map_jump(B, C, t(9_600), &NoData).unwrap();
    let beyond = scan(&mut peer, C, "CCC-111");
    sync(&mut ours, &mut peer);

    for doc in [&mut ours, &mut peer] {
        let state = doc.state().unwrap();
        assert_eq!(removed_connections(&state), [id(A, B)]);
        assert_eq!(removed_systems(&state), []);
        assert!(state.connections.contains_key(&id(B, C)));
        assert_eq!(unknown(&state), [beyond]);

        // The next jump maps a new hole.
        let jump = doc.map_jump(A, B, t(20_000), &NoData).unwrap();
        assert!(!jump.was_connected);
        let hole = &doc.state().unwrap().connections[&id(A, B)];
        assert_eq!((hole.removed_at, hole.first_seen), (None, t(20_000)));
        assert_eq!(hole.mass, None);
    }
}

#[test]
fn undo_brings_back_the_connection_and_its_signatures() {
    let mut doc = map(&[(H, A), (A, B)]);
    claim(&mut doc, id(A, B), A, "ABC-123");
    claim(&mut doc, id(A, B), B, "DEF-456");
    let before = doc.state().unwrap();
    let removal = connection_removal(&before, id(A, B)).unwrap();
    let removed = remove(&mut doc, &removal);

    doc.undo_removal(&removed).unwrap();

    let after = doc.state().unwrap();
    assert_eq!(after.connections, before.connections);
    assert_eq!(after.signatures, before.signatures);
    assert_eq!(after.systems, before.systems);
}

#[test]
fn undo_leaves_what_a_peer_changed_since() {
    let mut ours = map(&[(H, A), (A, B)]);
    let near = claim(&mut ours, id(A, B), A, "ABC-123");
    let far = claim(&mut ours, id(A, B), B, "DEF-456");
    let removal = signature_removal(&ours.state().unwrap(), &near).unwrap();
    let removed = remove(&mut ours, &removal);
    let mut peer = copy(&mut ours);

    // It finds ABC-123 again, as something else.
    scan_as(&mut peer, A, "ABC-123", SignatureGroup::Relic);
    sync(&mut ours, &mut peer);
    ours.undo_removal(&removed).unwrap();

    let state = ours.state().unwrap();
    assert_eq!(state.connections[&id(A, B)].removed_at, None);
    assert_eq!(state.signatures[&near].group, SignatureGroup::Relic);
    assert!(state.signatures.contains_key(&far));
}

#[test]
fn undo_leaves_a_connection_that_a_peer_removed_too() {
    let mut ours = map(&[(H, A), (A, B)]);
    let mut peer = copy(&mut ours);
    let removal = connection_removal(&ours.state().unwrap(), id(A, B)).unwrap();
    let removed = remove(&mut ours, &removal);
    remove(&mut peer, &removal);
    sync(&mut ours, &mut peer);

    ours.undo_removal(&removed).unwrap();

    assert_eq!(removed_connections(&ours.state().unwrap()), [id(A, B)]);
}

// ----- Marks from before (D51) -----

/// H – A – B – C with all but H marked, as earlier versions removed it from
/// H – A on.
#[test]
fn adding_a_system_with_an_old_mark_brings_back_only_that_system() {
    let mut doc = map(&[(H, A), (A, B), (B, C)]);
    for (a, b) in [(H, A), (A, B), (B, C)] {
        doc.mark_connection_removed(id(a, b), t(5_000)).unwrap();
    }
    for system in [A, B, C] {
        doc.mark_system_removed(system, t(5_000)).unwrap();
    }

    doc.add_system(B, t(6_000)).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(removed_systems(&state), [A, C]);
    assert_eq!(removed_connections(&state).len(), 3);
}

/// The value of the `restored` counter that earlier versions kept for
/// `system`, read from the document itself.
fn old_restored_counter(doc: &mut MapDocument, system: SystemId) -> Option<i64> {
    use automerge::{AutoCommit, ROOT, ReadDoc};
    let raw = AutoCommit::load(&copy(doc).save_incremental()).unwrap();
    let (_, systems) = raw.get(ROOT, "systems").unwrap().unwrap();
    let (value, _) = raw.get(&systems, format!("{system}/restored")).unwrap()?;
    Some(value.as_i64().unwrap())
}

#[test]
fn a_map_whose_systems_have_restored_counters_loads_and_syncs_and_leaves_them_alone() {
    let mut saved = map(&[(H, A), (A, B)]);
    saved.mark_system_removed(A, t(5_000)).unwrap();
    assert_eq!(old_restored_counter(&mut saved, A), Some(0));

    let mut ours = MapDocument::load(saved.id(), ActorId(vec![3; 16]), &saved.save()).unwrap();
    assert_eq!(ours.state(), saved.state());
    let mut peer = copy(&mut ours);
    // Both add it again without having seen the other do so.
    ours.add_system(A, t(6_000)).unwrap();
    peer.add_system(A, t(6_100)).unwrap();
    sync(&mut ours, &mut peer);

    assert_eq!(ours.state(), peer.state());
    assert_eq!(removed_systems(&ours.state().unwrap()), []);
    for doc in [&mut ours, &mut peer] {
        assert_eq!(old_restored_counter(doc, A), Some(0));
        assert_eq!(old_restored_counter(doc, B), None);
    }
}
