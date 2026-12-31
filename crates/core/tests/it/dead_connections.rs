//! A new hole between two systems replaces the dead connections between them,
//! however the member maps it (D29 of #745): Connect, "Leads to" and a
//! re-point. Jumps are tested in `jump.rs`, and when a connection is dead too.

use std::collections::BTreeSet;

use polarized_core::{
    ActorId, Connection, ConnectionId, EolStage, MapDocument, MapId, MapName, MassState, ScanGroup,
    SigId, Signature, SignatureGroup, SignatureKey, SystemId, Timestamp, connections_on_map,
};

use crate::no_data::NoData;

const S: SystemId = SystemId(31000001);
const T: SystemId = SystemId(31000002);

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
