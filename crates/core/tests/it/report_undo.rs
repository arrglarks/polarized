//! Undoing a Seen in game report (#336, ADR 0016 rule 13): only what is
//! still as the report left it is put back.

use polarized_core::{
    ActorId, ConnectionId, MapDocument, MapId, MapName, MassState, PeerSyncState, System, SystemId,
    Timestamp,
};

const MAP: MapId = MapId([7; 16]);
const HOME: SystemId = SystemId(31000005);
const OUT: SystemId = SystemId(30000142);

fn t(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis)
}

fn actor(byte: u8) -> ActorId {
    ActorId(vec![byte; 16])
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

/// Two members of a map with HOME - OUT on it.
fn two_members() -> (MapDocument, MapDocument, ConnectionId) {
    let mut a = MapDocument::create(MAP, MapName::new("Home".into()).unwrap(), actor(1));
    a.put_system(&System::new(HOME, t(1_000))).unwrap();
    a.put_system(&System::new(OUT, t(1_000))).unwrap();
    let id = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    (a, b, id)
}

#[test]
fn undoing_a_mass_report_reaches_a_peer() {
    let (mut a, mut b, id) = two_members();
    a.report_mass(id, MassState::Reduced, t(3_000)).unwrap();
    let written = a
        .report_mass(id, MassState::Critical, t(4_000))
        .unwrap()
        .unwrap();
    sync(&mut a, &mut b);

    a.undo_report(&written).unwrap();
    sync(&mut a, &mut b);

    let mass = b.state().unwrap().connections[&id].mass.clone().unwrap();
    assert_eq!(mass.value, MassState::Reduced);
    assert_eq!(mass.at, t(3_000));
}

#[test]
fn a_peers_report_written_since_stays_when_the_undo_comes() {
    let (mut a, mut b, id) = two_members();
    let written = a
        .report_mass(id, MassState::Reduced, t(3_000))
        .unwrap()
        .unwrap();
    sync(&mut a, &mut b);
    b.report_mass(id, MassState::Critical, t(4_000)).unwrap();
    sync(&mut a, &mut b);
    let heads = a.heads();

    a.undo_report(&written).unwrap();

    assert_eq!(a.heads(), heads);
    let mass = a.state().unwrap().connections[&id].mass.clone().unwrap();
    assert_eq!(mass.value, MassState::Critical);
}

#[test]
fn a_concurrent_collapse_by_a_peer_stays_when_the_undo_comes() {
    let (mut a, mut b, id) = two_members();
    let written = a.mark_collapsed(id, t(3_000)).unwrap().unwrap();
    b.mark_collapsed(id, t(3_100)).unwrap();
    sync(&mut a, &mut b);

    a.undo_report(&written).unwrap();

    assert!(a.state().unwrap().connections[&id].collapsed.is_some());
}

#[test]
fn undoing_collapsed_clears_only_the_mark() {
    let (mut a, _, id) = two_members();
    a.report_mass(id, MassState::Reduced, t(3_000)).unwrap();
    let before = a.state().unwrap().connections[&id].clone();
    let written = a.mark_collapsed(id, t(4_000)).unwrap().unwrap();

    a.undo_report(&written).unwrap();

    assert_eq!(a.state().unwrap().connections[&id], before);
}

#[test]
fn undoing_a_mass_report_cleared_since_writes_nothing() {
    let (mut a, _, id) = two_members();
    a.report_mass(id, MassState::Reduced, t(3_000)).unwrap();
    let written = a
        .report_mass(id, MassState::Critical, t(4_000))
        .unwrap()
        .unwrap();
    a.clear_mass(id).unwrap();
    let heads = a.heads();

    a.undo_report(&written).unwrap();

    assert_eq!(a.heads(), heads);
    assert_eq!(a.state().unwrap().connections[&id].mass, None);
}
