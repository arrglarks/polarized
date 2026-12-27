//! A connection that isn't shown claims nothing (#611): a signature it
//! leaves behind stands for an unknown system again, which "Leads to", a
//! jump or a claim by hand can take. Its stored claim stays, so it claims
//! the signature again once it is shown again.

use std::time::Duration;

use polarized_core::{
    ActorId, ConnectionChoice, ConnectionId, EolStage, HoleType, HoleTypeInfo, HoleTypes, Homes,
    LedTo, MapDocument, MapId, MapName, MassState, PeerSyncState, Removal, Removed, ScanGroup,
    SigId, Signature, SignatureGroup, SignatureKey, SystemClasses, SystemId, TargetClass,
    Timestamp, cascade_removal, claimants, is_claimed, is_conflicting, signature_cascade,
    unknown_systems,
};

const H: SystemId = SystemId(31000001);
const J: SystemId = SystemId(31000002);
const X: SystemId = SystemId(31000003);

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

/// Static data that knows no hole type and no class, so every unknown system
/// may be the one a jump went through.
struct NoData;

impl HoleTypes for NoData {
    fn lookup(&self, _: &HoleType) -> Option<HoleTypeInfo> {
        None
    }

    fn longest_lifetime(&self) -> Duration {
        Duration::from_secs(48 * 3600)
    }
}

impl SystemClasses for NoData {
    fn class_of(&self, _: SystemId) -> Option<TargetClass> {
        None
    }
}

/// Home H – J, founded on H's ABC-123, with J's return signature DEF-456
/// claimed for it.
struct Chain {
    doc: MapDocument,
    abc: SignatureKey,
    def: SignatureKey,
    hj: ConnectionId,
}

fn chain() -> Chain {
    let mut doc = MapDocument::create(
        MapId([6; 16]),
        MapName::new("Chain".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(H, t(1_000)).unwrap();
    doc.set_homes(&Homes::new(H)).unwrap();
    let (abc, def) = (key(H, "ABC-123"), key(J, "DEF-456"));
    doc.upsert_signature(&wormhole_sig(abc, 1_500)).unwrap();
    let hj = doc.name_unknown_system(&abc, J, t(2_000)).unwrap();
    doc.upsert_signature(&wormhole_sig(def, 2_500)).unwrap();
    doc.claim_signature(hj, &def).unwrap();
    Chain { doc, abc, def, hj }
}

/// [`chain`] with H – J removed by hand, which takes J and deletes ABC-123.
fn removed_chain() -> (Chain, Removed) {
    let mut c = chain();
    let cascade = cascade_removal(&c.doc.state().unwrap(), c.hj, None).unwrap();
    let removed = c
        .doc
        .remove(
            &Removal {
                systems: cascade.systems,
                connections: cascade.connections,
                signatures: [c.abc].into(),
            },
            t(4_000),
        )
        .unwrap();
    (c, removed)
}

fn is_unknown(doc: &MapDocument, key: SignatureKey) -> bool {
    let state = doc.state().unwrap();
    let unknown = unknown_systems(&state).any(|s| s.key() == key);
    assert_ne!(unknown, is_claimed(&state, &key));
    unknown
}

fn claimed_for(doc: &MapDocument, key: SignatureKey) -> Vec<ConnectionId> {
    claimants(&doc.state().unwrap(), &key)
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
fn a_signature_only_a_removed_connection_claims_is_an_unknown_system() {
    let (mut c, _) = removed_chain();
    assert!(is_unknown(&c.doc, c.def), "at once");

    c.doc.add_system(J, t(5_000)).unwrap();
    assert!(is_unknown(&c.doc, c.def), "once J is back");

    c.doc.upsert_signature(&wormhole_sig(c.def, 6_000)).unwrap();
    assert!(is_unknown(&c.doc, c.def), "once pasted again");
}

#[test]
fn leads_to_names_where_it_goes_or_claims_it_for_an_open_end() {
    let (mut c, _) = removed_chain();
    c.doc.add_system(J, t(5_000)).unwrap();
    let led = c
        .doc
        .lead_to(&c.def, X, ConnectionChoice::Decide, t(6_000))
        .unwrap();
    let founded = ConnectionId::founded(J, X, c.def).unwrap();
    assert_eq!(led, LedTo::Founded(founded));
    assert_eq!(claimed_for(&c.doc, c.def), [founded]);

    let (mut c, _) = removed_chain();
    c.doc.add_system(J, t(5_000)).unwrap();
    c.doc.add_system(X, t(5_000)).unwrap();
    let open = c.doc.add_connection(J, X, t(5_000)).unwrap();
    let led = c
        .doc
        .lead_to(&c.def, X, ConnectionChoice::Decide, t(6_000))
        .unwrap();
    assert_eq!(led, LedTo::Claimed(open));
    assert_eq!(claimed_for(&c.doc, c.def), [open]);
}

#[test]
fn a_jump_out_of_the_system_resolves_it() {
    let (mut c, _) = removed_chain();

    let jump = c.doc.map_jump(J, X, t(5_000), &NoData).unwrap();

    assert_eq!(jump.connection, ConnectionId::founded(J, X, c.def).unwrap());
    assert_eq!(claimed_for(&c.doc, c.def), [jump.connection]);
}

#[test]
fn undoing_the_removal_brings_the_claim_back() {
    let (mut c, removed) = removed_chain();

    c.doc.undo_removal(&removed).unwrap();

    assert!(!is_unknown(&c.doc, c.def));
    assert_eq!(claimed_for(&c.doc, c.def), [c.hj]);
}

/// What undoing the removal shows once "Leads to" named a system for
/// DEF-456: the old connection and the new one, both claiming it.
fn assert_conflicts(c: &Chain, doc: &MapDocument, target: SystemId) {
    let state = doc.state().unwrap();
    assert_eq!(state.connections[&c.hj].removed_at, None);
    let founded = ConnectionId::founded(J, target, c.def).unwrap();
    let mut both = [c.hj, founded];
    both.sort();
    assert_eq!(claimants(&state, &c.def), both);
    assert!(is_conflicting(&state, &c.def));
}

#[test]
fn undoing_the_removal_after_leads_to_is_a_conflicting_claim() {
    // H is where it led all along: the member named it again.
    for target in [X, H] {
        let (mut c, removed) = removed_chain();
        c.doc.add_system(J, t(5_000)).unwrap();
        c.doc
            .lead_to(&c.def, target, ConnectionChoice::Decide, t(6_000))
            .unwrap();

        c.doc.undo_removal(&removed).unwrap();

        assert_conflicts(&c, &c.doc, target);
    }
}

#[test]
fn undoing_the_removal_while_another_member_uses_leads_to_is_a_conflicting_claim() {
    let (mut c, removed) = removed_chain();
    let mut b = MapDocument::empty(c.doc.id(), ActorId(vec![2; 16]));
    sync(&mut c.doc, &mut b);

    c.doc.undo_removal(&removed).unwrap();
    b.add_system(J, t(5_000)).unwrap();
    b.lead_to(&c.def, X, ConnectionChoice::Decide, t(6_000))
        .unwrap();
    sync(&mut c.doc, &mut b);

    assert_conflicts(&c, &c.doc, X);
    assert_conflicts(&c, &b, X);
}

#[test]
fn the_signature_a_loop_keeps_at_the_far_end_is_an_unknown_system() {
    // H – J a second way, so J stays when ABC-123 is removed with its ×.
    let mut c = chain();
    c.doc.add_system(X, t(2_000)).unwrap();
    c.doc.add_connection(H, X, t(2_000)).unwrap();
    c.doc.add_connection(X, J, t(2_000)).unwrap();
    let cascade = signature_cascade(&c.doc.state().unwrap(), &c.abc).unwrap();
    assert!(cascade.systems.is_empty());
    let removed = c
        .doc
        .remove(&cascade.removing_signature(c.abc), t(4_000))
        .unwrap();

    assert!(is_unknown(&c.doc, c.def));

    c.doc.undo_removal(&removed).unwrap();
    assert!(!is_unknown(&c.doc, c.def));
    assert_eq!(claimed_for(&c.doc, c.def), [c.hj]);
}

#[test]
fn a_jump_leaves_a_signature_claimed_by_a_connection_it_shows_again() {
    // Hidden only by an end's mark, as concurrent edits can leave it, a
    // connection shows again once the jump puts that end back.
    let k = SystemId(31000004);
    for (to, removed_end) in [(X, J), (k, k)] {
        let (mut c, _) = removed_chain();
        c.doc.add_system(J, t(5_000)).unwrap();
        c.doc.add_system(k, t(5_000)).unwrap();
        let xyz = key(k, "XYZ-789");
        c.doc.upsert_signature(&wormhole_sig(xyz, 5_000)).unwrap();
        let jk = c.doc.name_unknown_system(&xyz, J, t(5_000)).unwrap();
        c.doc.claim_signature(jk, &c.def).unwrap();
        c.doc.mark_system_removed(removed_end, t(5_500)).unwrap();
        assert!(is_unknown(&c.doc, c.def));

        c.doc.map_jump(J, to, t(6_000), &NoData).unwrap();

        assert_eq!(claimed_for(&c.doc, c.def), [jk], "jump to {to}");
    }
}

#[test]
fn clearing_a_report_clears_the_copy_a_hidden_twin_carried_but_no_later_one() {
    // DEF-456 was reported before H – J claimed it. H – J is removed and
    // jumped again, which adds the pair's bare connection: the two would
    // show as one if the removal were undone.
    for reported_since in [false, true] {
        let mut c = chain();
        c.doc.unclaim_signature(c.hj, J).unwrap();
        c.doc
            .report_signature_eol(&c.def, EolStage::Eol4h, t(2_600))
            .unwrap();
        c.doc
            .report_signature_mass(&c.def, MassState::Reduced, t(2_600))
            .unwrap();
        c.doc.claim_signature(c.hj, &c.def).unwrap();
        let cascade = cascade_removal(&c.doc.state().unwrap(), c.hj, None).unwrap();
        c.doc
            .remove(&cascade.removing_signature(c.abc), t(4_000))
            .unwrap();
        c.doc.add_system(J, t(5_000)).unwrap();
        let bare = c.doc.add_connection(H, J, t(5_000)).unwrap();
        if reported_since {
            c.doc
                .report_signature_eol(&c.def, EolStage::Eol1h, t(5_500))
                .unwrap();
            c.doc
                .report_signature_mass(&c.def, MassState::Critical, t(5_500))
                .unwrap();
        }

        c.doc.clear_eol(bare).unwrap();
        c.doc.clear_mass(bare).unwrap();

        let sig = c.doc.state().unwrap().signatures[&c.def].clone();
        assert_eq!(
            (sig.eol.is_some(), sig.mass.is_some()),
            (reported_since, reported_since),
            "a report on the unknown system it has become is its own"
        );
    }
}
