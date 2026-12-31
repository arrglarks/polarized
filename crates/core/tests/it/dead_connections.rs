//! A new hole between two systems replaces the dead connections between them,
//! however the member maps it (D29 of #745): Connect, "Leads to" and a
//! re-point. Jumps are tested in `jump.rs`, and when a connection is dead too.

use std::collections::BTreeSet;

use polarized_core::{
    ActorId, Connection, ConnectionChoice, ConnectionId, EditError, EolStage, LedTo, MapDocument,
    MapId, MapName, MassState, PeerSyncState, Removed, Repoint, ScanGroup, SigId, Signature,
    SignatureGroup, SignatureKey, SystemId, Timestamp, connections_on_map, open_connections,
};

use crate::no_data::NoData;

const S: SystemId = SystemId(31000001);
const T: SystemId = SystemId(31000002);
const X: SystemId = SystemId(31000003);
const Y: SystemId = SystemId(31000004);

const HOUR: i64 = 3_600_000;
/// When the connections that a test maps at 0 have died.
const LATER: Timestamp = Timestamp(48 * HOUR);

fn t(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis)
}

/// A map with S, T and their bare connection, first seen at 0.
fn joined() -> (MapDocument, ConnectionId) {
    let mut doc = MapDocument::create(
        MapId([7; 16]),
        MapName::new("Home".into()).unwrap(),
        ActorId(vec![1; 16]),
    );
    doc.add_system(S, t(0)).unwrap();
    doc.add_system(T, t(0)).unwrap();
    let bare = doc.add_connection(S, T, t(0)).unwrap();
    (doc, bare)
}

/// Adds wormhole signature `id` in `system`, first seen at `at`.
fn scan(doc: &mut MapDocument, system: SystemId, id: &str, at: Timestamp) -> SignatureKey {
    let signature = Signature {
        system_id: system,
        sig_id: SigId::parse(id).unwrap(),
        scan_group: ScanGroup::CosmicSignature,
        group: SignatureGroup::Wormhole,
        name: None,
        signal_strength: 100.0,
        created_at: at,
        updated_at: at,
        hole_type: None,
        class: None,
        size: None,
        eol: None,
        mass: None,
    };
    doc.upsert_signature(&signature).unwrap();
    signature.key()
}

/// A signature in `system`, first seen at 0 and claimed for `connection`.
fn claimed(
    doc: &mut MapDocument,
    connection: ConnectionId,
    system: SystemId,
    id: &str,
) -> SignatureKey {
    let key = scan(doc, system, id, t(0));
    doc.claim_signature(connection, &key).unwrap();
    key
}

fn connection(doc: &MapDocument, id: ConnectionId) -> Connection {
    doc.state().unwrap().connections[&id].clone()
}

fn on_map(doc: &MapDocument) -> Vec<ConnectionId> {
    connections_on_map(&doc.state().unwrap())
        .map(|c| c.id)
        .collect()
}

fn signatures(doc: &MapDocument) -> BTreeSet<SignatureKey> {
    doc.state().unwrap().signatures.into_keys().collect()
}

/// Exchanges sync messages in both directions until neither side has anything
/// left to send.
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

// ----- Connect -----

#[test]
fn connecting_over_only_dead_connections_leaves_one_new_hole() {
    let (mut doc, bare) = joined();
    claimed(&mut doc, bare, S, "AAA-111");
    claimed(&mut doc, bare, T, "BBB-222");
    let ccc = scan(&mut doc, S, "CCC-333", t(0));
    doc.name_unknown_system(&ccc, T, t(0)).unwrap();
    doc.report_eol(bare, EolStage::Eol4h, t(HOUR)).unwrap();
    doc.report_mass(bare, MassState::Critical, t(HOUR)).unwrap();
    doc.mark_collapsed(bare, t(HOUR)).unwrap();
    // It could be the one, but only a jump resolves an unknown system.
    let unknown = scan(&mut doc, S, "NEW-001", LATER);

    let connected = doc.connect(T, S, LATER, &NoData).unwrap();

    assert_eq!(connected, bare, "the pair's bare ID");
    assert_eq!(on_map(&doc), [bare]);
    let (mut fresh, _) = joined();
    fresh.set_first_seen(bare, LATER).unwrap();
    assert_eq!(connection(&doc, bare), connection(&fresh, bare));
    assert_eq!(signatures(&doc), BTreeSet::from([unknown]));
}

#[test]
fn connecting_over_a_connection_that_is_not_dead_writes_nothing() {
    // Beside a dead one, collapsed or not.
    for is_collapsed in [false, true] {
        let (mut doc, _) = joined();
        let old = scan(&mut doc, S, "OLD-001", t(0));
        doc.name_unknown_system(&old, T, t(0)).unwrap();
        let abc = scan(&mut doc, S, "ABC-123", t(HOUR));
        let alive = doc.name_unknown_system(&abc, T, t(HOUR)).unwrap();
        if is_collapsed {
            doc.mark_collapsed(alive, t(2 * HOUR)).unwrap();
        }
        let heads = doc.heads();

        for (a, b) in [(S, T), (T, S)] {
            assert_eq!(doc.connect(a, b, LATER, &NoData).unwrap(), alive);
        }

        assert_eq!(doc.heads(), heads);
    }
}

// ----- "Leads to" -----

fn lead(doc: &mut MapDocument, key: &SignatureKey, choice: ConnectionChoice) -> LedTo {
    doc.lead_to(key, T, choice, LATER, &NoData).unwrap()
}

/// The hole S–T founded on `key`.
fn founded(key: SignatureKey) -> ConnectionId {
    ConnectionId::founded(S, T, key).unwrap()
}

#[test]
fn naming_a_dead_connections_far_end_makes_a_new_hole_in_its_place() {
    let (mut doc, bare) = joined();
    claimed(&mut doc, bare, T, "BBB-222");
    let old = scan(&mut doc, T, "OLD-001", t(0));
    doc.name_unknown_system(&old, S, t(0)).unwrap();
    let new = scan(&mut doc, S, "NEW-001", t(47 * HOUR));

    let led = lead(&mut doc, &new, ConnectionChoice::Decide);

    assert_eq!(led, LedTo::Founded(founded(new)));
    assert_eq!(on_map(&doc), [founded(new)]);
    assert_eq!(connection(&doc, founded(new)).first_seen, t(47 * HOUR));
    assert_eq!(signatures(&doc), BTreeSet::from([new]));
}

#[test]
fn the_named_signature_stays_when_a_dead_connection_claimed_it() {
    let (mut doc, bare) = joined();
    let abc = claimed(&mut doc, bare, S, "ABC-123");
    claimed(&mut doc, bare, T, "BBB-222");

    let led = lead(&mut doc, &abc, ConnectionChoice::Decide);

    assert_eq!(led, LedTo::Founded(founded(abc)));
    assert_eq!(on_map(&doc), [founded(abc)]);
    assert_eq!(signatures(&doc), BTreeSet::from([abc]));
    assert_eq!(connection(&doc, bare).wormhole_in(S).unwrap().sig_id, None);
}

#[test]
fn leads_to_offers_every_open_end_but_a_dead_connections() {
    // Two open ends in S: a dead hole's and, beside it, that of one that is
    // still there, collapsed or not.
    for is_collapsed in [false, true] {
        let (mut doc, bare) = joined();
        claimed(&mut doc, bare, T, "OLD-001");
        let yyy = scan(&mut doc, T, "YYY-111", t(HOUR));
        let alive = doc.name_unknown_system(&yyy, S, t(HOUR)).unwrap();
        if is_collapsed {
            doc.mark_collapsed(alive, t(2 * HOUR)).unwrap();
        }
        let new = scan(&mut doc, S, "NEW-001", t(47 * HOUR));
        let open = |at| open_connections(&doc.state().unwrap(), S, T, at, &NoData);
        assert_eq!(open(t(48 * HOUR - 1)), [bare, alive]);
        assert_eq!(open(LATER), [alive]);

        let heads = doc.heads();
        let refused = doc.lead_to(&new, T, ConnectionChoice::Existing(bare), LATER, &NoData);
        let not_open = EditError::NotOpen {
            connection: bare,
            system: S,
        };
        assert_eq!(refused, Err(not_open));
        assert_eq!(doc.heads(), heads);

        let led = lead(&mut doc, &new, ConnectionChoice::Decide);
        assert_eq!(led, LedTo::Claimed(alive));
        assert_eq!(on_map(&doc), [bare, alive], "no new hole replaces it");
    }
}

#[test]
fn a_new_hole_beside_one_that_is_not_dead_replaces_the_dead_ones_alone() {
    // ABC-123 is claimed for the dead one. Without it, that one would look
    // like one hole with the other.
    let (mut doc, bare) = joined();
    let abc = claimed(&mut doc, bare, S, "ABC-123");
    let def = scan(&mut doc, S, "DEF-456", t(HOUR));
    let alive = doc.name_unknown_system(&def, T, t(HOUR)).unwrap();

    let led = lead(&mut doc, &abc, ConnectionChoice::Decide);

    assert_eq!(led, LedTo::Founded(founded(abc)));
    assert_eq!(on_map(&doc), [founded(abc), alive]);
    assert_eq!(signatures(&doc), BTreeSet::from([abc, def]));
}

/// An end that an earlier version marked removed keeps its connections off the
/// map until the edit brings it back.
#[test]
fn a_dead_connection_that_naming_its_end_brings_back_is_replaced_too() {
    let (mut doc, bare) = joined();
    let abc = claimed(&mut doc, bare, S, "ABC-123");
    claimed(&mut doc, bare, T, "BBB-222");
    doc.mark_system_removed(T, t(HOUR)).unwrap();

    let led = lead(&mut doc, &abc, ConnectionChoice::Decide);

    assert_eq!(led, LedTo::Founded(founded(abc)));
    assert_eq!(on_map(&doc), [founded(abc)]);
    assert_eq!(signatures(&doc), BTreeSet::from([abc]));
}

// ----- Re-pointing -----

/// [`joined`] with a signature claimed at each end of the dead S–T, and with
/// ABC-123 in S, first seen an hour ago, named as leading to X.
struct Named {
    doc: MapDocument,
    bare: ConnectionId,
    /// Claimed at the bare connection's end in T.
    bbb: SignatureKey,
    abc: SignatureKey,
    to_x: ConnectionId,
}

fn named() -> Named {
    let (mut doc, bare) = joined();
    claimed(&mut doc, bare, S, "AAA-111");
    let bbb = claimed(&mut doc, bare, T, "BBB-222");
    let abc = scan(&mut doc, S, "ABC-123", t(47 * HOUR));
    let to_x = doc.name_unknown_system(&abc, X, t(47 * HOUR)).unwrap();
    Named {
        doc,
        bare,
        bbb,
        abc,
        to_x,
    }
}

fn repoint(doc: &mut MapDocument, key: &SignatureKey, target: SystemId, at: Timestamp) -> Removed {
    let to = Repoint::To { target, onto: None };
    doc.repoint_founding(key, to, at, &NoData).unwrap().unwrap()
}

#[test]
fn a_re_point_replaces_the_dead_connections_and_undo_brings_them_back() {
    let mut n = named();
    let before = n.doc.state().unwrap();

    let removed = repoint(&mut n.doc, &n.abc, T, LATER);

    assert_eq!(on_map(&n.doc), [founded(n.abc)]);
    assert_eq!(connection(&n.doc, n.bare).removed_at, Some(LATER));
    assert_eq!(signatures(&n.doc), BTreeSet::from([n.abc]));

    n.doc.undo_removal(&removed).unwrap();

    let after = n.doc.state().unwrap();
    assert_eq!(on_map(&n.doc), [n.bare, n.to_x]);
    for id in [n.bare, n.to_x] {
        assert_eq!(after.connections[&id], before.connections[&id]);
    }
    assert_eq!(after.signatures, before.signatures);
}

#[test]
fn a_re_point_onto_a_dead_connection_is_refused() {
    let mut n = named();
    let open = scan(&mut n.doc, T, "OLD-001", t(0));
    let dead = n.doc.name_unknown_system(&open, S, t(0)).unwrap();
    let onto = Repoint::To {
        target: T,
        onto: Some(dead),
    };
    let heads = n.doc.heads();

    let refused = n.doc.repoint_founding(&n.abc, onto, LATER, &NoData);

    let not_open = EditError::NotOpen {
        connection: dead,
        system: S,
    };
    assert_eq!(refused, Err(not_open));
    assert_eq!(n.doc.heads(), heads);
}

/// The new hole may have the ID of the dead one, if that gave the signature up
/// and was added again since.
#[test]
fn undoing_a_re_point_puts_a_dead_connection_with_the_new_holes_id_back() {
    let mut n = named();
    n.doc.add_connection_by_id(founded(n.abc), t(0)).unwrap();
    n.doc.claim_signature(founded(n.abc), &n.bbb).unwrap();
    n.doc
        .report_mass(founded(n.abc), MassState::Critical, t(HOUR))
        .unwrap();
    let before = n.doc.state().unwrap();

    let removed = repoint(&mut n.doc, &n.abc, T, LATER);
    let new = connection(&n.doc, founded(n.abc));
    assert_eq!((new.first_seen, new.mass), (t(47 * HOUR), None));
    assert_eq!(signatures(&n.doc), BTreeSet::from([n.abc]));

    n.doc.undo_removal(&removed).unwrap();

    let after = n.doc.state().unwrap();
    let shown = |state| connections_on_map(state).collect::<Vec<_>>();
    assert_eq!(shown(&after), shown(&before));
    assert_eq!(after.signatures, before.signatures);
}

/// Beside the new hole, which stays then, it would look like one with it.
#[test]
fn the_replaced_connection_stays_away_if_the_undone_re_point_stands() {
    let mut n = named();
    let mut other = MapDocument::empty(n.doc.id(), ActorId(vec![2; 16]));
    sync(&mut n.doc, &mut other);
    let removed = repoint(&mut n.doc, &n.abc, T, LATER);
    // Another member corrected it too, without having seen this.
    repoint(&mut other, &n.abc, Y, LATER);
    sync(&mut n.doc, &mut other);
    let before = n.doc.state().unwrap();

    n.doc.undo_removal(&removed).unwrap();

    assert_eq!(n.doc.state().unwrap(), before);
}
