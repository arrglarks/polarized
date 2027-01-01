//! Behaviour of `MapDocument` through its public interface: typed edits, reads,
//! persistence and transport-agnostic sync.

use polarized_core::{
    ActorId, Connection, ConnectionChoice, ConnectionId, DocumentId, EditError, EolStage, Epoch,
    Heads, HoleType, Homes, LedTo, LoadError, MapDocument, MapId, MapName, MassState,
    PeerSyncState, ReadError, Removal, Removed, Report, ScanGroup, SelfConnection, SigId,
    Signature, SignatureGroup, SignatureKey, Size, System, SystemId, TargetClass, Timestamp,
    Wormhole, merged_connection,
};

use crate::no_data::NoData;

const MAP: MapId = MapId([7; 16]);
const HOME: SystemId = SystemId(31000005);
const OUT: SystemId = SystemId(30000142);
const THIRD: SystemId = SystemId(31000123);

fn t(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis)
}

fn actor(byte: u8) -> ActorId {
    ActorId(vec![byte; 16])
}

fn eol_report(stage: EolStage, at: Timestamp, by: ActorId) -> Report<EolStage> {
    Report {
        value: stage,
        at,
        by,
    }
}

fn eol4h(at: Timestamp, by: ActorId) -> Report<EolStage> {
    eol_report(EolStage::Eol4h, at, by)
}

fn eol1h(at: Timestamp, by: ActorId) -> Report<EolStage> {
    eol_report(EolStage::Eol1h, at, by)
}

fn name(text: &str) -> MapName {
    MapName::new(text.to_owned()).unwrap()
}

#[test]
fn a_created_map_holds_its_name_and_the_systems_added_to_it() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.meta.id, MAP);
    assert_eq!(state.meta.name.as_str(), "Home chain");
    assert_eq!(state.systems.len(), 1);
    assert_eq!(state.systems[&HOME], System::new(HOME, t(1_000)));
    assert_eq!(doc.id().map_id, MAP);
    assert_eq!(doc.id().epoch.seq, 0);
}

fn sig(system: SystemId, id: &str, group: SignatureGroup, at: i64) -> Signature {
    Signature {
        system_id: system,
        sig_id: SigId::parse(id).unwrap(),
        scan_group: ScanGroup::CosmicSignature,
        group,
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

fn wormhole(sig_id: &str, hole: &str) -> Wormhole {
    Wormhole {
        sig_id: Some(SigId::parse(sig_id).unwrap()),
        hole_type: Some(HoleType::parse(hole).unwrap()),
    }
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

/// A creator with HOME and OUT on the map, and a second member who has synced
/// it.
fn two_members() -> (MapDocument, MapDocument) {
    let mut a = MapDocument::create(MAP, name("Home chain"), actor(1));
    a.put_system(&System::new(HOME, t(1_000))).unwrap();
    a.put_system(&System::new(OUT, t(1_000))).unwrap();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    (a, b)
}

#[test]
fn concurrent_offline_edits_converge() {
    let (mut a, mut b) = two_members();
    a.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Unknown, 2_000))
        .unwrap();
    sync(&mut a, &mut b);

    // Offline: A maps HOME -> OUT and scans a sig; B maps OUT -> THIRD.
    let a_conn = a.add_connection(HOME, OUT, t(3_000)).unwrap();
    a.upsert_signature(&sig(HOME, "DEF-456", SignatureGroup::Data, 3_000))
        .unwrap();
    b.put_system(&System::new(THIRD, t(3_100))).unwrap();
    let b_conn = b.add_connection(OUT, THIRD, t(3_100)).unwrap();
    b.upsert_signature(&sig(THIRD, "GHI-789", SignatureGroup::Gas, 3_100))
        .unwrap();
    // Both edit the same signature.
    a.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Wormhole, 3_200))
        .unwrap();
    b.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Relic, 3_300))
        .unwrap();

    sync(&mut a, &mut b);

    let (sa, sb) = (a.state().unwrap(), b.state().unwrap());
    assert_eq!(sa, sb);
    assert_eq!(sa.systems.len(), 3);
    assert!(sa.connections.contains_key(&a_conn));
    assert!(sa.connections.contains_key(&b_conn));
    assert_eq!(sa.signatures.len(), 3);
}

#[test]
fn the_same_jump_mapped_in_opposite_directions_is_one_connection() {
    let (mut a, mut b) = two_members();
    a.add_connection(HOME, OUT, t(2_000)).unwrap();
    b.add_connection(OUT, HOME, t(2_001)).unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    assert_eq!(state.connections.len(), 1);
    assert!(
        state
            .connections
            .contains_key(&ConnectionId::new(HOME, OUT).unwrap())
    );
    assert_eq!(state, b.state().unwrap());
}

#[test]
fn a_collapse_and_a_concurrent_edit_both_survive() {
    let (mut a, mut b) = two_members();
    let id = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    sync(&mut a, &mut b);

    a.mark_collapsed(id, t(5_000)).unwrap();
    b.report_eol(id, EolStage::Eol4h, t(4_000)).unwrap();
    b.force_wormhole(id, HOME, &wormhole("ABC-123", "H296"))
        .unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    let c = &state.connections[&id];
    assert_eq!(c.collapsed, Some(Report::new(t(5_000), actor(1))));
    assert_eq!(c.eol, Some(eol4h(t(4_000), actor(2))));
    assert_eq!(c.wormhole_in(HOME), Some(&wormhole("ABC-123", "H296")));
    assert_eq!(state, b.state().unwrap());
}

#[test]
fn a_cleared_eol_report_leaves_the_connection_with_no_eol() {
    let (mut doc, _) = two_members();
    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    doc.report_eol(id, EolStage::Eol4h, t(3_000)).unwrap();

    doc.clear_eol(id).unwrap();

    assert_eq!(doc.state().unwrap().connections[&id].eol, None);
}

#[test]
fn a_joiner_refuses_edits_until_its_first_sync() {
    let mut a = MapDocument::create(MAP, name("Home chain"), actor(1));
    a.put_system(&System::new(HOME, t(1_000))).unwrap();
    let mut b = MapDocument::empty(a.id(), actor(2));

    assert_eq!(
        b.put_system(&System::new(OUT, t(1_000))),
        Err(EditError::NotInitialised)
    );
    assert_eq!(b.rename(name("Mine")), Err(EditError::NotInitialised));
    assert!(b.state().is_err());

    sync(&mut a, &mut b);
    assert_eq!(b.state().unwrap(), a.state().unwrap());
    b.put_system(&System::new(OUT, t(1_500))).unwrap();
    sync(&mut a, &mut b);
    assert!(a.state().unwrap().systems.contains_key(&OUT));
}

#[test]
fn garbage_sync_bytes_are_an_error_not_a_panic() {
    let (mut a, mut b) = two_members();
    let mut state = PeerSyncState::new();
    for garbage in [
        &b""[..],
        b"\x00",
        b"hello, world",
        &[0x42; 64],
        &[0x42, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x0f],
    ] {
        assert!(a.receive_sync_message(&mut state, garbage).is_err());
    }
    // Real messages, including one carrying the whole document to a joiner,
    // with their bytes corrupted one at a time.
    a.add_connection(HOME, OUT, t(2_000)).unwrap();
    let mut joiner = MapDocument::empty(a.id(), actor(3));
    let (mut to_joiner, mut from_a) = (PeerSyncState::new(), PeerSyncState::new());
    let mut messages = Vec::new();
    while let Some(msg) = a.generate_sync_message(&mut to_joiner) {
        joiner.receive_sync_message(&mut from_a, &msg).unwrap();
        messages.push(msg);
        if let Some(reply) = joiner.generate_sync_message(&mut from_a) {
            a.receive_sync_message(&mut to_joiner, &reply).unwrap();
        }
    }
    assert!(messages.len() >= 2);
    for msg in &messages {
        for i in 0..msg.len() {
            for flip in [0x01, 0xa5, 0xff] {
                let mut bad = msg.clone();
                bad[i] ^= flip;
                let mut fresh = MapDocument::empty(a.id(), actor(4));
                let _ = fresh.receive_sync_message(&mut PeerSyncState::new(), &bad);
                let _ = b.receive_sync_message(&mut PeerSyncState::new(), &bad);
            }
        }
        let _ = b.receive_sync_message(&mut PeerSyncState::new(), &msg[..msg.len() / 2]);
    }
}

#[test]
fn edits_on_unknown_systems_and_connections_are_refused() {
    let (mut a, _) = two_members();
    let unknown = ConnectionId::new(HOME, THIRD).unwrap();
    assert_eq!(
        a.add_connection(HOME, THIRD, t(1)),
        Err(EditError::UnknownSystem(THIRD))
    );
    assert_eq!(
        a.mark_collapsed(unknown, t(1)),
        Err(EditError::UnknownConnection(unknown))
    );
    assert_eq!(
        a.upsert_signature(&sig(THIRD, "ABC-123", SignatureGroup::Gas, 1)),
        Err(EditError::UnknownSystem(THIRD))
    );
    assert_eq!(
        a.set_pinned(THIRD, true),
        Err(EditError::UnknownSystem(THIRD))
    );
}

/// A map with something in every field.
fn busy_map() -> MapDocument {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    let mut home = System::new(HOME, t(1_000));
    home.label = Some("C5 static".into());
    home.notes = Some("bubbled on the K162".into());
    doc.put_system(&home).unwrap();
    doc.put_system(&System::new(OUT, t(1_100))).unwrap();
    doc.put_system(&System::new(THIRD, t(1_200))).unwrap();
    doc.set_pinned(THIRD, true).unwrap();
    let mut homes = Homes::new(HOME);
    homes.add(OUT);
    doc.set_homes(&homes).unwrap();
    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    doc.force_wormhole(id, HOME, &wormhole("ABC-123", "H296"))
        .unwrap();
    doc.force_wormhole(id, OUT, &wormhole("XYZ-789", "K162"))
        .unwrap();
    doc.set_first_seen(id, t(1_900)).unwrap();
    doc.report_eol(id, EolStage::Eol4h, t(3_000)).unwrap();
    doc.report_mass(id, MassState::Critical, t(3_100)).unwrap();
    let other = doc.add_connection(OUT, THIRD, t(2_500)).unwrap();
    doc.mark_collapsed(other, t(4_000)).unwrap();
    let mut named = sig(HOME, "ABC-123", SignatureGroup::Wormhole, 2_000);
    named.name = Some("Unstable Wormhole".into());
    named.signal_strength = 42.5;
    doc.upsert_signature(&named).unwrap();
    doc.upsert_signature(&sig(OUT, "QQQ-111", SignatureGroup::Ore, 2_100))
        .unwrap();
    doc
}

fn key(system: SystemId, sig_id: &str) -> SignatureKey {
    SignatureKey {
        system_id: system,
        sig_id: SigId::parse(sig_id).unwrap(),
    }
}

#[test]
fn every_edit_reads_back_as_domain_types() {
    let state = busy_map().state().unwrap();
    let home = &state.systems[&HOME];
    assert_eq!(home.label.as_deref(), Some("C5 static"));
    assert_eq!(home.notes.as_deref(), Some("bubbled on the K162"));
    assert!(state.systems[&THIRD].pinned);
    assert_eq!(state.homes.as_ref().unwrap().as_slice(), &[HOME, OUT]);

    let c = &state.connections[&ConnectionId::new(HOME, OUT).unwrap()];
    assert_eq!(c.wormhole_in(HOME), Some(&wormhole("ABC-123", "H296")));
    assert_eq!(c.wormhole_in(OUT), Some(&wormhole("XYZ-789", "K162")));
    assert_eq!(c.first_seen, t(1_900));
    assert_eq!(c.eol, Some(eol4h(t(3_000), actor(1))));
    assert_eq!(
        c.mass,
        Some(Report {
            value: MassState::Critical,
            at: t(3_100),
            by: actor(1)
        })
    );
    assert!(!c.is_collapsed());
    let other = &state.connections[&ConnectionId::new(OUT, THIRD).unwrap()];
    assert_eq!(other.collapsed, Some(Report::new(t(4_000), actor(1))));

    let s = &state.signatures[&key(HOME, "ABC-123")];
    assert_eq!(s.name.as_deref(), Some("Unstable Wormhole"));
    assert_eq!(s.signal_strength, 42.5);
    assert_eq!(s.group, SignatureGroup::Wormhole);
    assert_eq!(
        state.signatures[&key(OUT, "QQQ-111")].group,
        SignatureGroup::Ore
    );
}

#[test]
fn write_once_facts_are_not_overwritten() {
    let mut doc = busy_map();
    let id = ConnectionId::new(OUT, THIRD).unwrap();
    doc.mark_collapsed(id, t(9_000)).unwrap();
    doc.add_connection(THIRD, OUT, t(9_000)).unwrap();
    doc.put_system(&System::new(HOME, t(9_000))).unwrap();
    doc.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Wormhole, 9_000))
        .unwrap();

    let state = doc.state().unwrap();
    let c = &state.connections[&id];
    assert_eq!(c.collapsed, Some(Report::new(t(4_000), actor(1))));
    assert_eq!(c.first_seen, t(2_500));
    assert_eq!(state.systems[&HOME].added_at, t(1_000));
    let s = &state.signatures[&key(HOME, "ABC-123")];
    assert_eq!(s.created_at, t(2_000));
    assert_eq!(s.updated_at, t(9_000));
}

#[test]
fn repeating_an_edit_adds_nothing_to_the_history() {
    let mut doc = busy_map();
    let before = doc.heads();
    let id = ConnectionId::new(HOME, OUT).unwrap();
    doc.force_wormhole(id, HOME, &wormhole("ABC-123", "H296"))
        .unwrap();
    doc.report_mass(id, MassState::Critical, t(3_100)).unwrap();
    doc.set_pinned(THIRD, true).unwrap();
    doc.set_pinned(OUT, false).unwrap();
    doc.rename(name("Home chain")).unwrap();
    let mut homes = Homes::new(HOME);
    homes.add(OUT);
    doc.set_homes(&homes).unwrap();
    assert_eq!(doc.heads(), before);
}

#[test]
fn removed_signatures_are_gone_and_renames_sync() {
    let mut a = busy_map();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    let gone = key(OUT, "QQQ-111");
    assert_eq!(b.remove_signature(&gone), Ok(true));
    assert_eq!(b.remove_signature(&gone), Ok(false));
    a.rename(name("Renamed")).unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    assert!(!state.signatures.contains_key(&gone));
    assert_eq!(state.signatures.len(), 1);
    assert_eq!(state.meta.name.as_str(), "Renamed");
    assert_eq!(state, b.state().unwrap());
}

#[test]
fn save_and_load_keep_all_state() {
    let mut doc = busy_map();
    let bytes = doc.save();
    let loaded = MapDocument::load(doc.id(), actor(1), &bytes).unwrap();
    assert_eq!(loaded.state().unwrap(), doc.state().unwrap());
    assert_eq!(loaded.id(), doc.id());

    // A snapshot plus incremental changes, as `store` writes them.
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    let snapshot = doc.save();
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();
    let first = doc.save_incremental();
    doc.put_system(&System::new(OUT, t(1_100))).unwrap();
    let second = doc.save_incremental();
    let mut loaded = MapDocument::load(doc.id(), actor(1), &snapshot).unwrap();
    loaded.load_incremental(&first).unwrap();
    loaded.load_incremental(&second).unwrap();
    assert_eq!(loaded.state().unwrap(), doc.state().unwrap());
}

#[test]
fn a_signature_keyed_connection_is_its_own_connection_and_survives_save_and_sync() {
    let (mut a, mut b) = two_members();
    let bare = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    let founded = ConnectionId::founded(HOME, OUT, key(HOME, "ABC-123")).unwrap();
    assert_eq!(a.add_connection_by_id(founded, t(2_100)), Ok(founded));
    a.force_wormhole(founded, HOME, &wormhole("ABC-123", "H296"))
        .unwrap();
    a.report_eol(founded, EolStage::Eol4h, t(2_200)).unwrap();

    let state = a.state().unwrap();
    assert_eq!(state.connections.len(), 2);
    let read = &state.connections[&founded];
    assert_eq!(read.id.to_string(), "30000142:31000005@31000005/ABC-123");
    assert_eq!(read.first_seen, t(2_100));
    assert_eq!(read.wormhole_in(HOME), Some(&wormhole("ABC-123", "H296")));
    assert!(read.eol.is_some());
    let untouched = &state.connections[&bare];
    assert_eq!(untouched.first_seen, t(2_000));
    assert_eq!(untouched.wormhole_in(HOME), Some(&Wormhole::default()));
    assert_eq!(untouched.eol, None);

    let loaded = MapDocument::load(a.id(), actor(1), &a.save()).unwrap();
    assert_eq!(loaded.state().unwrap(), state);
    sync(&mut a, &mut b);
    assert_eq!(b.state().unwrap(), state);
}

#[test]
fn a_signature_keyed_connection_needs_both_systems_on_the_map() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();
    let founded = ConnectionId::founded(HOME, OUT, key(HOME, "ABC-123")).unwrap();
    assert_eq!(
        doc.add_connection_by_id(founded, t(2_000)),
        Err(EditError::UnknownSystem(OUT))
    );
}

#[test]
fn load_refuses_another_map_or_epoch() {
    let mut doc = busy_map();
    let bytes = doc.save();
    let mut other_map = doc.id();
    other_map.map_id = MapId([8; 16]);
    let mut other_epoch = doc.id();
    other_epoch.epoch.id[0] ^= 1;
    let mut later_epoch = doc.id();
    later_epoch.epoch.seq = 1;
    for id in [other_map, other_epoch, later_epoch] {
        assert_eq!(
            MapDocument::load(id, actor(1), &bytes).err(),
            Some(LoadError::WrongDocument {
                expected: id,
                found: doc.id()
            })
        );
    }
    assert_eq!(
        MapDocument::load(doc.id(), actor(1), b"garbage").err(),
        Some(LoadError::NotAMapDocument)
    );
    assert!(MapDocument::load(doc.id(), actor(1), &bytes[..bytes.len() / 2]).is_err());
}

#[test]
fn each_created_map_gets_its_own_random_epoch() {
    let a = MapDocument::create(MAP, name("A"), actor(1));
    let b = MapDocument::create(MAP, name("A"), actor(1));
    assert_ne!(a.id().epoch.id, b.id().epoch.id);
}

#[test]
fn the_map_can_be_read_as_it_was_at_earlier_heads() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();
    let earlier = doc.heads();
    let before = doc.state().unwrap();

    doc.put_system(&System::new(OUT, t(1_100))).unwrap();
    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    doc.mark_collapsed(id, t(3_000)).unwrap();
    doc.rename(name("Later")).unwrap();

    assert_ne!(doc.state().unwrap(), before);
    assert_eq!(doc.state_at(&earlier).unwrap(), before);
    let now = doc.heads();
    assert_eq!(doc.state_at(&now).unwrap(), doc.state().unwrap());
    assert_eq!(
        doc.state_at(&Heads(vec![[9; 32]])),
        Err(ReadError::UnknownHeads)
    );
}

#[test]
fn members_write_under_the_actor_id_they_were_given() {
    let mut a = MapDocument::create(MAP, name("Home chain"), actor(1));
    a.put_system(&System::new(HOME, t(1_000))).unwrap();
    a.put_system(&System::new(OUT, t(1_000))).unwrap();
    let id = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    let mut b = MapDocument::load(a.id(), actor(2), &a.save()).unwrap();
    assert_eq!(a.actor_id(), actor(1));
    assert_eq!(b.actor_id(), actor(2));

    a.report_eol(id, EolStage::Eol4h, t(3_000)).unwrap();
    b.mark_collapsed(id, t(3_500)).unwrap();
    b.put_system(&System::new(THIRD, t(3_600))).unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    assert_eq!(state, b.state().unwrap());
    assert!(state.systems.contains_key(&THIRD));
    assert_eq!(state.connections[&id].eol.as_ref().unwrap().by, actor(1));
    assert_eq!(
        state.connections[&id].collapsed.as_ref().unwrap().by,
        actor(2)
    );
}

#[test]
fn peer_sync_state_survives_encoding() {
    let (mut a, mut b) = two_members();
    let mut a_to_b = PeerSyncState::new();
    let mut b_to_a = PeerSyncState::new();
    a.put_system(&System::new(THIRD, t(5_000))).unwrap();
    while let Some(msg) = a.generate_sync_message(&mut a_to_b) {
        b.receive_sync_message(&mut b_to_a, &msg).unwrap();
        if let Some(reply) = b.generate_sync_message(&mut b_to_a) {
            a.receive_sync_message(&mut a_to_b, &reply).unwrap();
        }
    }
    let restored = PeerSyncState::decode(&a_to_b.encode()).unwrap();
    assert_eq!(restored.encode(), a_to_b.encode());
    assert!(PeerSyncState::decode(b"garbage").is_err());
}

#[test]
fn each_side_knows_when_the_peer_has_exactly_its_changes() {
    let (mut a, mut b) = two_members();
    a.put_system(&System::new(THIRD, t(5_000))).unwrap();
    let mut a_to_b = PeerSyncState::new();
    let mut b_to_a = PeerSyncState::new();
    assert!(!a.is_in_sync(&a_to_b));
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
            break;
        }
    }
    assert!(a.is_in_sync(&a_to_b));
    assert!(b.is_in_sync(&b_to_a));

    a.put_system(&System::new(SystemId(31000099), t(6_000)))
        .unwrap();
    assert!(!a.is_in_sync(&a_to_b));
}

#[test]
fn a_peer_hears_that_its_change_arrived_even_if_it_reports_the_same_map_first() {
    let (mut a, mut b) = two_members();
    let mut a_to_b = PeerSyncState::new();
    let mut b_to_a = PeerSyncState::new();
    while let Some(msg) = a.generate_sync_message(&mut a_to_b) {
        b.receive_sync_message(&mut b_to_a, &msg).unwrap();
        if let Some(reply) = b.generate_sync_message(&mut b_to_a) {
            a.receive_sync_message(&mut a_to_b, &reply).unwrap();
        }
    }

    // Their changes cross, and A doesn't answer B's at once.
    a.put_system(&System::new(THIRD, t(5_000))).unwrap();
    let from_a = a.generate_sync_message(&mut a_to_b).unwrap();
    b.put_system(&System::new(SystemId(31000099), t(5_000)))
        .unwrap();
    let from_b = b.generate_sync_message(&mut b_to_a).unwrap();
    a.receive_sync_message(&mut a_to_b, &from_b).unwrap();
    b.receive_sync_message(&mut b_to_a, &from_a).unwrap();
    let from_b = b.generate_sync_message(&mut b_to_a).unwrap();
    a.receive_sync_message(&mut a_to_b, &from_b).unwrap();

    assert!(a.is_in_sync(&a_to_b));
    assert!(!b.is_in_sync(&b_to_a));
    let answer = a.generate_sync_message(&mut a_to_b).expect("an answer");
    b.receive_sync_message(&mut b_to_a, &answer).unwrap();
    assert!(b.is_in_sync(&b_to_a));
    assert_eq!(a.generate_sync_message(&mut a_to_b), None);
    assert_eq!(b.generate_sync_message(&mut b_to_a), None);
}

// ----- Removed systems and connections (ADR 0011) -----

#[test]
fn a_system_or_connection_can_be_marked_removed_and_read_back() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    let conn = doc.add_connection(HOME, OUT, t(2_000)).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.systems[&OUT].removed_at, None);
    assert_eq!(state.connections[&conn].removed_at, None);

    doc.mark_system_removed(OUT, t(5_000)).unwrap();
    doc.mark_connection_removed(conn, t(5_000)).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.systems[&OUT].removed_at, Some(t(5_000)));
    assert_eq!(state.systems[&HOME].removed_at, None);
    assert_eq!(state.connections[&conn].removed_at, Some(t(5_000)));
    // Nothing is deleted: both are still in the map, with their facts.
    assert_eq!(state.systems[&OUT].added_at, t(1_000));
    assert_eq!(state.connections[&conn].first_seen, t(2_000));

    assert_eq!(
        doc.mark_system_removed(THIRD, t(5_000)),
        Err(EditError::UnknownSystem(THIRD))
    );
    let missing = ConnectionId::new(HOME, THIRD).unwrap();
    assert_eq!(
        doc.mark_connection_removed(missing, t(5_000)),
        Err(EditError::UnknownConnection(missing))
    );
}

#[test]
fn adding_a_system_puts_it_on_the_map_once() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.add_system(OUT, t(1_000)).unwrap();
    doc.add_system(OUT, t(2_000)).unwrap();
    assert_eq!(
        doc.state().unwrap().systems[&OUT],
        System::new(OUT, t(1_000))
    );
}

#[test]
fn adding_a_removed_system_again_brings_it_back_as_it_was() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    let mut out = System::new(OUT, t(1_000));
    out.label = Some("Staging".into());
    out.notes = Some("Ask first".into());
    out.pinned = true;
    doc.put_system(&out).unwrap();
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();
    doc.put_system(&System::new(THIRD, t(1_000))).unwrap();
    doc.upsert_signature(&sig(OUT, "ABC-123", SignatureGroup::Data, 1_500))
        .unwrap();
    let to_home = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    let to_third = doc.add_connection(OUT, THIRD, t(2_000)).unwrap();
    doc.mark_system_removed(OUT, t(5_000)).unwrap();
    doc.mark_connection_removed(to_home, t(5_000)).unwrap();
    doc.mark_connection_removed(to_third, t(5_000)).unwrap();
    let heads = doc.heads();

    doc.add_system(OUT, t(9_000)).unwrap();
    assert_ne!(doc.heads(), heads, "clearing the mark is an edit");

    let state = doc.state().unwrap();
    assert_eq!(
        state.systems[&OUT], out,
        "label, notes, pin and added_at kept"
    );
    assert!(state.signatures.contains_key(&key(OUT, "ABC-123")));
    // Its removed connections stay removed.
    assert_eq!(state.connections[&to_home].removed_at, Some(t(5_000)));
    assert_eq!(state.connections[&to_third].removed_at, Some(t(5_000)));

    // Adding it again now writes nothing.
    let heads = doc.heads();
    doc.add_system(OUT, t(9_500)).unwrap();
    assert_eq!(doc.heads(), heads);
}

#[test]
fn adding_a_removed_connection_again_writes_it_as_a_new_hole() {
    let (mut doc, _) = two_members();
    let conn = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    doc.force_wormhole(conn, HOME, &wormhole("ABC-123", "H296"))
        .unwrap();
    doc.force_wormhole(conn, OUT, &wormhole("XYZ-987", "K162"))
        .unwrap();
    doc.report_eol(conn, EolStage::Eol4h, t(3_000)).unwrap();
    doc.report_mass(conn, MassState::Critical, t(3_000))
        .unwrap();
    doc.mark_collapsed(conn, t(4_000)).unwrap();
    doc.mark_connection_removed(conn, t(5_000)).unwrap();

    // While removed it keeps its fields, its claims among them.
    let removed = doc.state().unwrap().connections[&conn].clone();
    assert_eq!(
        removed.wormhole_in(HOME),
        Some(&wormhole("ABC-123", "H296"))
    );
    assert!(removed.collapsed.is_some());

    assert_eq!(doc.add_connection(OUT, HOME, t(9_000)).unwrap(), conn);

    // Fresh first_seen; wormholes, EOL, mass and collapsed cleared.
    let fresh = Connection::new(HOME, OUT, t(9_000)).unwrap();
    assert_eq!(doc.state().unwrap().connections[&conn], fresh);

    // Adding it again now changes nothing.
    let heads = doc.heads();
    doc.add_connection(HOME, OUT, t(9_500)).unwrap();
    assert_eq!(doc.heads(), heads);
}

#[test]
fn overlapping_concurrent_removals_leave_the_union_marked() {
    let (mut a, mut b) = two_members();
    a.put_system(&System::new(THIRD, t(1_000))).unwrap();
    let to_out = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    let to_third = a.add_connection(OUT, THIRD, t(2_000)).unwrap();
    sync(&mut a, &mut b);

    // A removes OUT and its connection to HOME; B removes OUT and THIRD.
    a.mark_system_removed(OUT, t(5_000)).unwrap();
    a.mark_connection_removed(to_out, t(5_000)).unwrap();
    b.mark_system_removed(OUT, t(5_100)).unwrap();
    b.mark_system_removed(THIRD, t(5_100)).unwrap();
    b.mark_connection_removed(to_third, t(5_100)).unwrap();
    sync(&mut a, &mut b);

    let (sa, sb) = (a.state().unwrap(), b.state().unwrap());
    assert_eq!(sa, sb);
    assert!(sa.systems[&OUT].removed_at.is_some());
    assert!(sa.systems[&THIRD].removed_at.is_some());
    assert!(sa.connections[&to_out].removed_at.is_some());
    assert!(sa.connections[&to_third].removed_at.is_some());
    assert_eq!(sa.systems[&HOME].removed_at, None);
}

#[test]
fn a_concurrent_re_mark_wins_over_a_clear_its_author_had_not_seen() {
    let (mut a, mut b) = two_members();
    let conn = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    a.mark_system_removed(OUT, t(5_000)).unwrap();
    a.mark_connection_removed(conn, t(5_000)).unwrap();
    sync(&mut a, &mut b);

    // A adds both back; B, not having seen that, removes them again.
    a.add_system(OUT, t(6_000)).unwrap();
    a.add_connection(HOME, OUT, t(6_000)).unwrap();
    b.mark_system_removed(OUT, t(6_100)).unwrap();
    b.mark_connection_removed(conn, t(6_100)).unwrap();
    sync(&mut a, &mut b);

    let (sa, sb) = (a.state().unwrap(), b.state().unwrap());
    assert_eq!(sa, sb);
    assert_eq!(sa.systems[&OUT].removed_at, Some(t(6_100)));
    assert_eq!(sa.connections[&conn].removed_at, Some(t(6_100)));
}

#[test]
fn an_edit_made_without_seeing_the_mark_stays_behind_it() {
    let (mut a, mut b) = two_members();
    let conn = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    sync(&mut a, &mut b);

    a.mark_system_removed(OUT, t(5_000)).unwrap();
    a.mark_connection_removed(conn, t(5_000)).unwrap();
    b.set_pinned(OUT, true).unwrap();
    b.report_eol(conn, EolStage::Eol4h, t(5_100)).unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    assert!(state.systems[&OUT].pinned);
    assert_eq!(state.systems[&OUT].removed_at, Some(t(5_000)));
    assert!(state.connections[&conn].eol.is_some());
    assert_eq!(state.connections[&conn].removed_at, Some(t(5_000)));
}

// ----- Writing a removal (#84 §3) -----

#[test]
fn a_removal_marks_its_connections_and_deletes_its_signatures() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    for s in [HOME, OUT, THIRD] {
        doc.add_system(s, t(1_000)).unwrap();
    }
    let start = doc.add_connection(HOME, OUT, t(1_000)).unwrap();
    let beyond = doc.add_connection(OUT, THIRD, t(1_000)).unwrap();
    let home_sig = sig(HOME, "ABC-123", SignatureGroup::Wormhole, 1_000);
    let kept_sig = sig(OUT, "DEF-456", SignatureGroup::Wormhole, 1_000);
    doc.upsert_signature(&home_sig).unwrap();
    doc.upsert_signature(&kept_sig).unwrap();
    let before = doc.heads();

    let removal = Removal {
        connections: [start, beyond].into(),
        signatures: [home_sig.key()].into(),
    };
    let removed = doc.remove(&removal, t(9_000)).unwrap();

    let state = doc.state().unwrap();
    for s in [HOME, OUT, THIRD] {
        assert_eq!(state.systems[&s].removed_at, None);
    }
    assert_eq!(state.connections[&start].removed_at, Some(t(9_000)));
    assert_eq!(state.connections[&beyond].removed_at, Some(t(9_000)));
    assert!(!state.signatures.contains_key(&home_sig.key()));
    assert!(state.signatures.contains_key(&kept_sig.key()));

    // What undo needs: one op per mark, and a copy of each deleted signature.
    let marked: Vec<ConnectionId> = removed.marks.iter().map(|m| m.connection).collect();
    assert_eq!(marked, vec![start, beyond]);
    assert_eq!(removed.signatures, vec![home_sig]);
    // One commit on top of what was there.
    let after = doc.heads();
    assert_eq!(after.0.len(), 1);
    assert_ne!(after, before);
}

#[test]
fn a_removal_naming_something_not_on_the_map_writes_nothing() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.add_system(HOME, t(1_000)).unwrap();
    doc.add_system(OUT, t(1_000)).unwrap();
    let start = doc.add_connection(HOME, OUT, t(1_000)).unwrap();
    let before = doc.state().unwrap();

    let missing = ConnectionId::new(OUT, THIRD).unwrap();
    let removal = Removal {
        connections: [start, missing].into(),
        signatures: Default::default(),
    };
    assert_eq!(
        doc.remove(&removal, t(9_000)),
        Err(EditError::UnknownConnection(missing))
    );
    assert_eq!(doc.state().unwrap(), before);
}

// ----- Undoing a removal (#84 §7) -----

/// HOME - OUT - THIRD, HOME's signature claimed for the wormhole to OUT,
/// and a removal of both connections that deleted that signature.
struct RemovedChain {
    start: ConnectionId,
    beyond: ConnectionId,
    home_sig: Signature,
    removed: Removed,
}

fn removed_chain(doc: &mut MapDocument) -> RemovedChain {
    for s in [HOME, OUT, THIRD] {
        doc.add_system(s, t(1_000)).unwrap();
    }
    let start = doc.add_connection(HOME, OUT, t(1_000)).unwrap();
    let beyond = doc.add_connection(OUT, THIRD, t(1_000)).unwrap();
    let home_sig = sig(HOME, "ABC-123", SignatureGroup::Wormhole, 1_000);
    doc.upsert_signature(&home_sig).unwrap();
    doc.force_wormhole(start, HOME, &wormhole("ABC-123", "N062"))
        .unwrap();
    let removal = Removal {
        connections: [start, beyond].into(),
        signatures: [home_sig.key()].into(),
    };
    let removed = doc.remove(&removal, t(9_000)).unwrap();
    RemovedChain {
        start,
        beyond,
        home_sig,
        removed,
    }
}

#[test]
fn undo_clears_the_marks_and_writes_back_the_signatures_in_one_commit() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    let chain = removed_chain(&mut doc);
    let before = doc.heads();

    doc.undo_removal(&chain.removed).unwrap();

    let state = doc.state().unwrap();
    for c in [chain.start, chain.beyond] {
        assert_eq!(state.connections[&c].removed_at, None);
    }
    assert_eq!(state.signatures[&chain.home_sig.key()], chain.home_sig);
    // The written-back signature is claimed again with no other work.
    let claimed = state.connections[&chain.start].wormhole_in(HOME).unwrap();
    assert_eq!(claimed.sig_id, Some(SigId::parse("ABC-123").unwrap()));
    let after = doc.heads();
    assert_eq!(after.0.len(), 1);
    assert_ne!(after, before);
}

#[test]
fn undo_leaves_a_mark_another_member_wrote_since() {
    let mut a = MapDocument::create(MAP, name("Home chain"), actor(1));
    let chain = removed_chain(&mut a);
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);

    // B adds HOME - OUT back, then removes it again in a removal of its own.
    b.add_connection(HOME, OUT, t(10_000)).unwrap();
    b.mark_connection_removed(chain.start, t(11_000)).unwrap();
    sync(&mut a, &mut b);
    a.undo_removal(&chain.removed).unwrap();

    let state = a.state().unwrap();
    let removed_at = |id| state.connections[&id].removed_at;
    assert_eq!(removed_at(chain.start), Some(t(11_000)));
    assert_eq!(removed_at(chain.beyond), None);
}

#[test]
fn undo_leaves_a_mark_that_holds_a_conflict() {
    let mut a = MapDocument::create(MAP, name("Home chain"), actor(1));
    for s in [HOME, OUT, THIRD] {
        a.add_system(s, t(1_000)).unwrap();
    }
    a.add_connection(HOME, OUT, t(1_000)).unwrap();
    let mut b = MapDocument::empty(a.id(), actor(2));
    sync(&mut a, &mut b);
    let chain = removed_chain(&mut a);

    // B removes HOME - OUT without having seen A's removal.
    b.mark_connection_removed(chain.start, t(9_500)).unwrap();
    sync(&mut a, &mut b);
    a.undo_removal(&chain.removed).unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    assert!(state.connections[&chain.start].removed_at.is_some());
    assert_eq!(state.connections[&chain.beyond].removed_at, None);
    assert_eq!(b.state().unwrap(), state);
}

/// `doc`'s map with the same history, carried into a new epoch.
fn in_a_new_epoch(doc: &mut MapDocument) -> MapDocument {
    let next = DocumentId {
        map_id: MAP,
        epoch: Epoch {
            seq: doc.id().epoch.seq + 1,
            id: [9; 16],
        },
    };
    let mut rebased = MapDocument::empty(next, actor(1));
    sync(doc, &mut rebased);
    rebased
}

#[test]
fn undo_is_refused_in_another_epoch() {
    let mut a = MapDocument::create(MAP, name("Home chain"), actor(1));
    let chain = removed_chain(&mut a);
    let mut rebased = in_a_new_epoch(&mut a);
    let before = rebased.heads();

    assert_eq!(
        rebased.undo_removal(&chain.removed),
        Err(EditError::OtherEpoch)
    );
    assert_eq!(rebased.heads(), before);
    let state = rebased.state().unwrap();
    assert!(state.connections[&chain.start].removed_at.is_some());
}

#[test]
fn undoing_an_unpin_is_refused_in_another_epoch() {
    let mut a = MapDocument::create(MAP, name("Home chain"), actor(1));
    a.add_system(OUT, t(1_000)).unwrap();
    a.set_pinned(OUT, true).unwrap();
    let unpinned = a.unpin(OUT).unwrap();
    let mut rebased = in_a_new_epoch(&mut a);
    let before = rebased.heads();

    assert_eq!(rebased.undo_unpin(&unpinned), Err(EditError::OtherEpoch));

    assert_eq!(rebased.heads(), before);
    assert!(!rebased.state().unwrap().systems[&OUT].pinned);
}

#[test]
fn undo_writes_nothing_for_what_was_added_back_since() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    let chain = removed_chain(&mut doc);
    // A jump over both connections, and the signature scanned again.
    doc.add_connection(HOME, OUT, t(10_000)).unwrap();
    doc.add_connection(OUT, THIRD, t(10_000)).unwrap();
    let rescanned = Signature {
        signal_strength: 50.0,
        updated_at: t(10_000),
        ..sig(HOME, "ABC-123", SignatureGroup::Wormhole, 10_000)
    };
    doc.upsert_signature(&rescanned).unwrap();
    let before = doc.heads();
    let state_before = doc.state().unwrap();

    doc.undo_removal(&chain.removed).unwrap();

    assert_eq!(doc.state().unwrap(), state_before);
    assert_eq!(doc.heads(), before);
}

// ----- What is seen on a wormhole signature before a jump (ADR 0009) -----

fn h296() -> HoleType {
    HoleType::parse("H296").unwrap()
}

/// A map with HOME and its wormhole signature ABC-123, first seen at 2 000.
fn with_wormhole_sig() -> (MapDocument, SignatureKey) {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();
    doc.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Wormhole, 2_000))
        .unwrap();
    (doc, key(HOME, "ABC-123"))
}

#[test]
fn a_signature_holds_a_hole_type_and_eol_and_mass_reports() {
    let (mut doc, abc) = with_wormhole_sig();

    doc.set_signature_hole(&abc, Some(&h296())).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(3_000))
        .unwrap();
    doc.report_signature_mass(&abc, MassState::Critical, t(4_000))
        .unwrap();

    let s = &doc.state().unwrap().signatures[&abc];
    assert_eq!(s.hole_type, Some(h296()));
    assert_eq!(s.eol, Some(eol4h(t(3_000), actor(1))));
    assert_eq!(
        s.mass,
        Some(Report {
            value: MassState::Critical,
            at: t(4_000),
            by: actor(1),
        })
    );

    doc.set_signature_hole(&abc, None).unwrap();
    assert_eq!(doc.state().unwrap().signatures[&abc].hole_type, None);
}

#[test]
fn a_signature_that_is_not_on_the_map_refuses_its_facts() {
    let (mut doc, _) = with_wormhole_sig();
    let missing = key(HOME, "XYZ-999");
    let before = doc.heads();

    assert_eq!(
        doc.report_signature_eol(&missing, EolStage::Eol4h, t(3_000)),
        Err(EditError::UnknownSignature(missing))
    );
    assert_eq!(
        doc.set_signature_hole(&missing, Some(&h296())),
        Err(EditError::UnknownSignature(missing))
    );
    assert_eq!(
        doc.report_signature_mass(&missing, MassState::Reduced, t(3_000)),
        Err(EditError::UnknownSignature(missing))
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn a_signatures_facts_merge_field_by_field() {
    let (mut a, mut b) = two_members();
    a.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Wormhole, 2_000))
        .unwrap();
    sync(&mut a, &mut b);
    let abc = key(HOME, "ABC-123");

    a.set_signature_hole(&abc, Some(&h296())).unwrap();
    b.report_signature_eol(&abc, EolStage::Eol4h, t(4_000))
        .unwrap();
    b.report_signature_mass(&abc, MassState::Reduced, t(4_100))
        .unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    let s = &state.signatures[&abc];
    assert_eq!(s.hole_type, Some(h296()));
    assert_eq!(s.eol, Some(eol4h(t(4_000), actor(2))));
    assert_eq!(s.mass.as_ref().map(|m| m.value), Some(MassState::Reduced));
    assert_eq!(state, b.state().unwrap());
}

#[test]
fn a_signatures_kind_and_name_are_each_written_alone() {
    let (mut a, mut b) = two_members();
    a.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Unknown, 2_000))
        .unwrap();
    sync(&mut a, &mut b);
    let abc = key(HOME, "ABC-123");

    // Offline, A changes the kind and B the name: each write touches only
    // its own fields, so both survive the merge.
    a.set_signature_kind(&abc, ScanGroup::CosmicAnomaly, SignatureGroup::Combat)
        .unwrap();
    b.set_signature_name(&abc, Some("Forgotten Frontier"))
        .unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    let s = &state.signatures[&abc];
    assert_eq!(s.group, SignatureGroup::Combat);
    assert_eq!(s.scan_group, ScanGroup::CosmicAnomaly);
    assert_eq!(s.name.as_deref(), Some("Forgotten Frontier"));
    assert_eq!(s.signal_strength, 100.0, "the rest is as it was");
    assert_eq!(state, b.state().unwrap());

    a.set_signature_name(&abc, None).unwrap();
    assert_eq!(a.state().unwrap().signatures[&abc].name, None);
}

#[test]
fn a_signatures_kind_writes_only_the_fields_that_change() {
    let (mut a, mut b) = two_members();
    a.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Unknown, 2_000))
        .unwrap();
    sync(&mut a, &mut b);
    let abc = key(HOME, "ABC-123");

    let before = a.heads();
    a.set_signature_kind(&abc, ScanGroup::CosmicSignature, SignatureGroup::Unknown)
        .unwrap();
    assert_eq!(a.heads(), before, "the kind it already has writes nothing");

    // Two kinds picked at once: B's leaves the scan group alone, so the two
    // mix. Both members see the same mix (#350).
    a.set_signature_kind(&abc, ScanGroup::CosmicAnomaly, SignatureGroup::Unknown)
        .unwrap();
    b.set_signature_kind(&abc, ScanGroup::CosmicSignature, SignatureGroup::Data)
        .unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    let s = &state.signatures[&abc];
    assert_eq!(s.scan_group, ScanGroup::CosmicAnomaly);
    assert_eq!(s.group, SignatureGroup::Data);
    assert_eq!(state, b.state().unwrap());
}

#[test]
fn writing_one_field_of_a_signature_that_is_not_on_the_map_is_refused() {
    let (mut doc, _) = with_wormhole_sig();
    let missing = key(HOME, "XYZ-999");
    let before = doc.heads();

    assert_eq!(
        doc.set_signature_kind(&missing, ScanGroup::CosmicAnomaly, SignatureGroup::Ore),
        Err(EditError::UnknownSignature(missing))
    );
    assert_eq!(
        doc.set_signature_name(&missing, Some("Ruined Site")),
        Err(EditError::UnknownSignature(missing))
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn rescanning_a_signature_keeps_its_facts() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.set_signature_hole(&abc, Some(&h296())).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(3_000))
        .unwrap();

    // A paste or an edit by hand writes the signature again, knowing
    // nothing of its facts.
    let rescanned = Signature {
        signal_strength: 50.0,
        updated_at: t(5_000),
        ..sig(HOME, "ABC-123", SignatureGroup::Wormhole, 5_000)
    };
    doc.upsert_signature(&rescanned).unwrap();

    let s = &doc.state().unwrap().signatures[&abc];
    assert_eq!(s.hole_type, Some(h296()));
    assert_eq!(s.eol, Some(eol4h(t(3_000), actor(1))));
}

#[test]
fn undo_writes_a_signature_back_with_its_facts() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.set_signature_hole(&abc, Some(&h296())).unwrap();
    doc.report_signature_mass(&abc, MassState::Reduced, t(3_000))
        .unwrap();
    let kept = doc.state().unwrap().signatures[&abc].clone();
    let removal = Removal {
        signatures: [abc].into(),
        ..Removal::default()
    };
    let removed = doc.remove(&removal, t(9_000)).unwrap();

    doc.undo_removal(&removed).unwrap();

    assert_eq!(doc.state().unwrap().signatures[&abc], kept);
}

// ----- A hand-set class (#171) -----

#[test]
fn a_signature_holds_a_hand_set_class_until_it_is_cleared() {
    let (mut doc, abc) = with_wormhole_sig();

    doc.set_signature_class(&abc, Some(TargetClass::Wormhole(3)))
        .unwrap();
    assert_eq!(
        doc.state().unwrap().signatures[&abc].class,
        Some(TargetClass::Wormhole(3))
    );

    doc.set_signature_class(&abc, None).unwrap();
    assert_eq!(doc.state().unwrap().signatures[&abc].class, None);
}

#[test]
fn a_signature_that_is_not_on_the_map_refuses_a_class() {
    let (mut doc, _) = with_wormhole_sig();
    let missing = key(HOME, "XYZ-999");
    let before = doc.heads();

    assert_eq!(
        doc.set_signature_class(&missing, Some(TargetClass::Wormhole(3))),
        Err(EditError::UnknownSignature(missing))
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn a_hand_set_class_is_kept_beside_a_hole_type() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.set_signature_class(&abc, Some(TargetClass::Wormhole(3)))
        .unwrap();

    doc.set_signature_hole(&abc, Some(&h296())).unwrap();

    let s = &doc.state().unwrap().signatures[&abc];
    assert_eq!(s.hole_type, Some(h296()));
    assert_eq!(s.class, Some(TargetClass::Wormhole(3)));
}

#[test]
fn concurrent_hand_set_classes_settle_on_one() {
    let (mut a, mut b) = two_members();
    a.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Wormhole, 2_000))
        .unwrap();
    sync(&mut a, &mut b);
    let abc = key(HOME, "ABC-123");

    a.set_signature_class(&abc, Some(TargetClass::Wormhole(3)))
        .unwrap();
    b.set_signature_class(&abc, Some(TargetClass::HighSec))
        .unwrap();
    sync(&mut a, &mut b);

    let class = a.state().unwrap().signatures[&abc].class;
    assert!(
        [Some(TargetClass::Wormhole(3)), Some(TargetClass::HighSec)].contains(&class),
        "{class:?}"
    );
    assert_eq!(b.state().unwrap().signatures[&abc].class, class);
}

#[test]
fn rescanning_a_signature_keeps_its_hand_set_class() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.set_signature_class(&abc, Some(TargetClass::Wormhole(3)))
        .unwrap();

    doc.upsert_signature(&Signature {
        signal_strength: 50.0,
        updated_at: t(5_000),
        ..sig(HOME, "ABC-123", SignatureGroup::Wormhole, 5_000)
    })
    .unwrap();

    assert_eq!(
        doc.state().unwrap().signatures[&abc].class,
        Some(TargetClass::Wormhole(3))
    );
}

#[test]
fn undo_writes_a_signature_back_with_its_hand_set_class() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.set_signature_class(&abc, Some(TargetClass::Wormhole(3)))
        .unwrap();
    let removal = Removal {
        signatures: [abc].into(),
        ..Removal::default()
    };
    let removed = doc.remove(&removal, t(9_000)).unwrap();
    assert!(!doc.state().unwrap().signatures.contains_key(&abc));

    doc.undo_removal(&removed).unwrap();

    assert_eq!(
        doc.state().unwrap().signatures[&abc].class,
        Some(TargetClass::Wormhole(3))
    );
}

#[test]
fn claiming_a_signature_leaves_its_hand_set_class_on_it() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    doc.set_signature_class(&abc, Some(TargetClass::Wormhole(3)))
        .unwrap();
    let before = doc.state().unwrap().connections[&id].clone();

    doc.claim_signature(id, &abc).unwrap();
    let claimed = doc.state().unwrap();
    assert_eq!(
        claimed.connections[&id],
        Connection {
            high_wormhole: Wormhole {
                sig_id: Some(abc.sig_id),
                ..before.high_wormhole.clone()
            },
            ..before.clone()
        },
        "only the claim is written; HOME is the high end"
    );
    assert_eq!(
        claimed.signatures[&abc].class,
        Some(TargetClass::Wormhole(3))
    );

    doc.unclaim_signature(id, HOME).unwrap();
    assert_eq!(
        doc.state().unwrap().signatures[&abc].class,
        Some(TargetClass::Wormhole(3))
    );
}

// ----- A hand-set size (#256) -----

#[test]
fn a_signature_holds_a_hand_set_size_until_it_is_cleared() {
    let (mut doc, abc) = with_wormhole_sig();

    doc.set_signature_size(&abc, Some(Size::L)).unwrap();
    assert_eq!(doc.state().unwrap().signatures[&abc].size, Some(Size::L));

    doc.set_signature_size(&abc, None).unwrap();
    assert_eq!(doc.state().unwrap().signatures[&abc].size, None);
}

#[test]
fn a_signature_that_is_not_on_the_map_refuses_a_size() {
    let (mut doc, _) = with_wormhole_sig();
    let missing = key(HOME, "XYZ-999");
    let before = doc.heads();

    assert_eq!(
        doc.set_signature_size(&missing, Some(Size::M)),
        Err(EditError::UnknownSignature(missing))
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn concurrent_hand_set_signature_sizes_settle_on_one() {
    let (mut a, mut b) = two_members();
    a.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Wormhole, 2_000))
        .unwrap();
    sync(&mut a, &mut b);
    let abc = key(HOME, "ABC-123");

    a.set_signature_size(&abc, Some(Size::M)).unwrap();
    b.set_signature_size(&abc, Some(Size::Xl)).unwrap();
    sync(&mut a, &mut b);

    let size = a.state().unwrap().signatures[&abc].size;
    assert!([Some(Size::M), Some(Size::Xl)].contains(&size), "{size:?}");
    assert_eq!(b.state().unwrap().signatures[&abc].size, size);
}

#[test]
fn undo_writes_a_signature_back_with_its_hand_set_size() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.set_signature_size(&abc, Some(Size::S)).unwrap();
    let removal = Removal {
        signatures: [abc].into(),
        ..Removal::default()
    };
    let removed = doc.remove(&removal, t(9_000)).unwrap();

    doc.undo_removal(&removed).unwrap();

    assert_eq!(doc.state().unwrap().signatures[&abc].size, Some(Size::S));
}

#[test]
fn a_connection_holds_a_hand_set_size_until_it_is_cleared() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();

    doc.set_connection_size(id, Some(Size::Xl)).unwrap();
    assert_eq!(doc.state().unwrap().connections[&id].size, Some(Size::Xl));

    doc.set_connection_size(id, None).unwrap();
    assert_eq!(doc.state().unwrap().connections[&id].size, None);
}

#[test]
fn a_connection_that_is_not_on_the_map_refuses_a_size() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    let id = ConnectionId::new(HOME, OUT).unwrap();
    let before = doc.heads();

    assert_eq!(
        doc.set_connection_size(id, Some(Size::M)),
        Err(EditError::UnknownConnection(id))
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn concurrent_hand_set_connection_sizes_settle_on_one() {
    let (mut a, mut b) = two_members();
    let id = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    sync(&mut a, &mut b);

    a.set_connection_size(id, Some(Size::M)).unwrap();
    b.set_connection_size(id, Some(Size::L)).unwrap();
    sync(&mut a, &mut b);

    let size = a.state().unwrap().connections[&id].size;
    assert!([Some(Size::M), Some(Size::L)].contains(&size), "{size:?}");
    assert_eq!(b.state().unwrap().connections[&id].size, size);
}

#[test]
fn setting_a_connection_size_writes_both_entries_of_a_merged_hole() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 1_500))
        .unwrap();
    let founded = doc
        .name_unknown_system(&key(OUT, "XYZ-999"), HOME, t(3_000))
        .unwrap();
    let bare = doc.add_connection(HOME, OUT, t(3_000)).unwrap();
    doc.claim_signature(founded, &abc).unwrap();

    doc.set_connection_size(bare, Some(Size::L)).unwrap();

    let state = doc.state().unwrap();
    for id in [founded, bare] {
        assert_eq!(state.connections[&id].size, Some(Size::L), "{id}");
    }

    doc.set_connection_size(founded, None).unwrap();

    let state = doc.state().unwrap();
    for id in [founded, bare] {
        assert_eq!(state.connections[&id].size, None, "{id}");
    }
}

#[test]
fn claiming_a_signature_carries_its_size_only_onto_a_connection_without_one() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.set_signature_size(&abc, Some(Size::M)).unwrap();

    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    doc.claim_signature(id, &abc).unwrap();
    assert_eq!(doc.state().unwrap().connections[&id].size, Some(Size::M));

    doc.unclaim_signature(id, HOME).unwrap();
    doc.set_connection_size(id, Some(Size::Xl)).unwrap();
    doc.claim_signature(id, &abc).unwrap();
    assert_eq!(doc.state().unwrap().connections[&id].size, Some(Size::Xl));
}

#[test]
fn naming_a_signature_carries_its_size_onto_its_connection() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.set_signature_size(&abc, Some(Size::S)).unwrap();

    let id = doc.name_unknown_system(&abc, OUT, t(3_000)).unwrap();

    assert_eq!(doc.state().unwrap().connections[&id].size, Some(Size::S));
}

#[test]
fn adding_a_removed_connection_again_clears_its_size() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.put_system(&System::new(HOME, t(1_000))).unwrap();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    doc.set_connection_size(id, Some(Size::L)).unwrap();
    doc.mark_connection_removed(id, t(3_000)).unwrap();

    doc.add_connection(HOME, OUT, t(4_000)).unwrap();

    assert_eq!(doc.state().unwrap().connections[&id].size, None);
}

// ----- Naming an unknown system's system by hand ("Leads to", #105) -----

#[test]
fn naming_a_signature_writes_its_connection_with_what_was_seen_on_it() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.set_signature_hole(&abc, Some(&h296())).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(3_000))
        .unwrap();
    doc.report_signature_mass(&abc, MassState::Reduced, t(4_000))
        .unwrap();

    let id = doc.name_unknown_system(&abc, OUT, t(9_000)).unwrap();

    assert_eq!(id.to_string(), "30000142:31000005@31000005/ABC-123");
    let state = doc.state().unwrap();
    assert_eq!(state.systems[&OUT].added_at, t(9_000));
    let c = &state.connections[&id];
    assert_eq!(c.first_seen, t(2_000), "first seen is the signature's");
    assert_eq!(c.wormhole_in(HOME), Some(&wormhole("ABC-123", "H296")));
    assert_eq!(c.wormhole_in(OUT), Some(&Wormhole::default()));
    assert_eq!(c.eol, Some(eol4h(t(3_000), actor(1))));
    assert_eq!(
        c.mass,
        Some(Report {
            value: MassState::Reduced,
            at: t(4_000),
            by: actor(1),
        })
    );
    assert_eq!(state.connections.len(), 1);
}

#[test]
fn naming_a_signature_after_its_own_system_is_refused() {
    let (mut doc, abc) = with_wormhole_sig();
    let before = doc.heads();
    assert_eq!(
        doc.name_unknown_system(&abc, HOME, t(9_000)),
        Err(EditError::SelfConnection(SelfConnection(HOME)))
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn naming_a_signature_that_is_not_on_the_map_is_refused() {
    let (mut doc, _) = with_wormhole_sig();
    let missing = key(HOME, "XYZ-999");
    assert_eq!(
        doc.name_unknown_system(&missing, OUT, t(9_000)),
        Err(EditError::UnknownSignature(missing))
    );
    assert!(!doc.state().unwrap().systems.contains_key(&OUT));
}

#[test]
fn naming_a_removed_system_and_connection_adds_them_again_as_a_new_hole() {
    let (mut doc, abc) = with_wormhole_sig();
    let id = doc.name_unknown_system(&abc, OUT, t(9_000)).unwrap();
    doc.report_eol(id, EolStage::Eol4h, t(9_500)).unwrap();
    doc.force_wormhole(id, OUT, &wormhole("XYZ-999", "K162"))
        .unwrap();
    doc.mark_connection_removed(id, t(10_000)).unwrap();
    doc.mark_system_removed(OUT, t(10_000)).unwrap();

    assert_eq!(doc.name_unknown_system(&abc, OUT, t(11_000)), Ok(id));

    let state = doc.state().unwrap();
    assert_eq!(state.systems[&OUT].removed_at, None);
    let c = &state.connections[&id];
    assert_eq!(c.removed_at, None);
    assert_eq!(c.first_seen, t(2_000), "still the signature's first seen");
    assert_eq!(c.eol, None, "a new hole");
    assert_eq!(c.wormhole_in(OUT), Some(&Wormhole::default()));
    assert_eq!(c.wormhole_in(HOME).and_then(|w| w.sig_id), Some(abc.sig_id));
}

// ----- Claiming a signature for a connection already on the map (#107) -----

/// HOME with wormhole signature ABC-123 (first seen at 2 000) and the bare
/// connection HOME-OUT, first seen at `first_seen`.
fn with_sig_and_connection(first_seen: i64) -> (MapDocument, SignatureKey, ConnectionId) {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    let id = doc.add_connection(HOME, OUT, t(first_seen)).unwrap();
    (doc, abc, id)
}

#[test]
fn a_claim_writes_the_sig_and_carries_over_what_was_seen_on_it() {
    let (mut doc, abc, id) = with_sig_and_connection(5_000);
    doc.set_signature_hole(&abc, Some(&h296())).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(3_000))
        .unwrap();
    doc.report_signature_mass(&abc, MassState::Reduced, t(4_000))
        .unwrap();

    doc.claim_signature(id, &abc).unwrap();

    let c = &doc.state().unwrap().connections[&id];
    assert_eq!(c.wormhole_in(HOME), Some(&wormhole("ABC-123", "H296")));
    assert_eq!(c.eol, Some(eol4h(t(3_000), actor(1))));
    assert_eq!(c.mass.as_ref().map(|r| r.value), Some(MassState::Reduced));
    assert_eq!(c.first_seen, t(2_000), "the signature's, being earlier");
}

#[test]
fn a_claim_fills_only_empty_fields_and_keeps_an_earlier_first_seen() {
    let (mut doc, abc, id) = with_sig_and_connection(1_500);
    doc.set_signature_hole(&abc, Some(&h296())).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(3_000))
        .unwrap();
    doc.force_wormhole(
        id,
        HOME,
        &Wormhole {
            sig_id: None,
            hole_type: Some(HoleType::parse("N062").unwrap()),
        },
    )
    .unwrap();
    doc.report_eol(id, EolStage::Eol4h, t(3_500)).unwrap();

    doc.claim_signature(id, &abc).unwrap();

    let c = &doc.state().unwrap().connections[&id];
    assert_eq!(c.wormhole_in(HOME), Some(&wormhole("ABC-123", "N062")));
    assert_eq!(
        c.eol.as_ref().map(|r| r.at),
        Some(t(3_500)),
        "the connection's report, being later"
    );
    assert_eq!(c.first_seen, t(1_500));
}

#[test]
fn a_claim_carries_a_signatures_eol_report_that_is_later_than_the_connections() {
    let (mut doc, abc, id) = with_sig_and_connection(5_000);
    doc.report_eol(id, EolStage::Eol4h, t(9_000)).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol1h, t(10_400))
        .unwrap();

    doc.claim_signature(id, &abc).unwrap();

    let c = &doc.state().unwrap().connections[&id];
    assert_eq!(c.eol, Some(eol1h(t(10_400), actor(1))));
}

#[test]
fn un_claiming_clears_only_the_sig() {
    let (mut doc, abc, id) = with_sig_and_connection(5_000);
    doc.set_signature_hole(&abc, Some(&h296())).unwrap();
    doc.claim_signature(id, &abc).unwrap();

    doc.unclaim_signature(id, HOME).unwrap();

    let state = doc.state().unwrap();
    let c = &state.connections[&id];
    assert_eq!(c.wormhole_in(HOME).unwrap().sig_id, None);
    assert_eq!(c.wormhole_in(HOME).unwrap().hole_type, Some(h296()));
    assert_eq!(c.first_seen, t(2_000), "carried-over values stay");
    assert!(state.signatures.contains_key(&abc));
}

#[test]
fn the_founding_side_can_be_neither_claimed_nor_un_claimed() {
    let (mut doc, abc) = with_wormhole_sig();
    let founded = doc.name_unknown_system(&abc, OUT, t(9_000)).unwrap();
    doc.upsert_signature(&sig(HOME, "DEF-456", SignatureGroup::Wormhole, 3_000))
        .unwrap();
    let before = doc.heads();

    let refused = Err(EditError::FoundingSide {
        connection: founded,
        system: HOME,
    });
    assert_eq!(doc.claim_signature(founded, &key(HOME, "DEF-456")), refused);
    assert_eq!(doc.unclaim_signature(founded, HOME), refused);
    assert_eq!(doc.heads(), before);
}

#[test]
fn a_sig_claimed_by_another_connection_is_refused_until_that_is_removed() {
    let (mut doc, abc, id) = with_sig_and_connection(5_000);
    doc.put_system(&System::new(THIRD, t(1_000))).unwrap();
    let other = doc.add_connection(HOME, THIRD, t(5_000)).unwrap();
    doc.claim_signature(other, &abc).unwrap();
    let before = doc.heads();

    assert_eq!(
        doc.claim_signature(id, &abc),
        Err(EditError::AlreadyClaimed {
            signature: abc,
            by: other,
        })
    );
    assert_eq!(doc.heads(), before);
    assert_eq!(doc.claim_signature(other, &abc), Ok(()), "its own claim");

    doc.mark_connection_removed(other, t(6_000)).unwrap();
    assert_eq!(doc.claim_signature(id, &abc), Ok(()));
}

#[test]
fn a_claim_and_an_un_claim_write_to_both_entries_of_a_merged_hole() {
    let (mut doc, abc) = with_wormhole_sig();
    let founded = doc.name_unknown_system(&abc, OUT, t(9_000)).unwrap();
    let bare = doc.add_connection(HOME, OUT, t(9_500)).unwrap();
    doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 8_000))
        .unwrap();
    let xyz = key(OUT, "XYZ-999");

    doc.claim_signature(bare, &xyz).unwrap();

    let state = doc.state().unwrap();
    for (id, first_seen) in [(bare, t(8_000)), (founded, t(2_000))] {
        let c = &state.connections[&id];
        assert_eq!(c.wormhole_in(OUT).unwrap().sig_id, Some(xyz.sig_id), "{id}");
        assert_eq!(c.first_seen, first_seen, "{id}");
    }

    doc.unclaim_signature(founded, OUT).unwrap();

    let state = doc.state().unwrap();
    for id in [bare, founded] {
        assert_eq!(
            state.connections[&id].wormhole_in(OUT).unwrap().sig_id,
            None
        );
    }
    assert_eq!(
        doc.claim_signature(bare, &key(HOME, "ABC-123")),
        Err(EditError::FoundingSide {
            connection: bare,
            system: HOME,
        }),
        "the merged hole's founding side"
    );
}

// ----- "Leads to" claims onto an existing connection (#108) -----

#[test]
fn naming_claims_onto_the_one_connection_whose_end_is_open() {
    let (mut doc, abc, id) = with_sig_and_connection(5_000);
    doc.set_signature_hole(&abc, Some(&h296())).unwrap();

    assert_eq!(
        doc.lead_to(&abc, OUT, ConnectionChoice::Decide, t(9_000), &NoData),
        Ok(LedTo::Claimed(id))
    );

    let state = doc.state().unwrap();
    assert_eq!(state.connections.len(), 1, "no new connection");
    let c = &state.connections[&id];
    assert_eq!(c.wormhole_in(HOME), Some(&wormhole("ABC-123", "H296")));
    assert_eq!(c.first_seen, t(2_000), "carried over as a claim");
}

/// HOME with wormhole signature ABC-123, and two holes to OUT whose ends in
/// HOME are open: the bare connection (with XYZ-999 claimed in OUT) and one
/// founded on JKL-012 in OUT. Their OUT sides differ, so the view keeps
/// them apart.
fn with_two_open_ends() -> (MapDocument, SignatureKey, ConnectionId, ConnectionId) {
    let (mut doc, abc, bare) = with_sig_and_connection(5_000);
    doc.force_wormhole(bare, OUT, &wormhole("XYZ-999", "K162"))
        .unwrap();
    doc.upsert_signature(&sig(OUT, "JKL-012", SignatureGroup::Wormhole, 4_000))
        .unwrap();
    let from_out = doc
        .name_unknown_system(&key(OUT, "JKL-012"), HOME, t(9_000))
        .unwrap();
    (doc, abc, bare, from_out)
}

#[test]
fn with_several_open_ends_nothing_is_written_until_the_member_picks() {
    let (mut doc, abc, bare, from_out) = with_two_open_ends();
    let before = doc.heads();

    let led = doc
        .lead_to(&abc, OUT, ConnectionChoice::Decide, t(9_500), &NoData)
        .unwrap();

    let mut expected = vec![bare, from_out];
    expected.sort();
    assert_eq!(led, LedTo::Choose(expected));
    assert_eq!(doc.heads(), before, "nothing written");

    assert_eq!(
        doc.lead_to(
            &abc,
            OUT,
            ConnectionChoice::Existing(from_out),
            t(9_500),
            &NoData
        ),
        Ok(LedTo::Claimed(from_out))
    );
    let state = doc.state().unwrap();
    assert_eq!(
        state.connections[&from_out]
            .wormhole_in(HOME)
            .unwrap()
            .sig_id,
        Some(abc.sig_id)
    );
    assert_eq!(
        state.connections[&bare].wormhole_in(HOME).unwrap().sig_id,
        None
    );
}

#[test]
fn a_new_hole_can_be_picked_over_open_ends() {
    let (mut doc, abc, bare, from_out) = with_two_open_ends();

    let led = doc
        .lead_to(&abc, OUT, ConnectionChoice::New, t(9_500), &NoData)
        .unwrap();

    let LedTo::Founded(id) = led else {
        panic!("expected a new hole, got {led:?}")
    };
    assert_eq!(id.founding_signature(), Some(&abc));
    let state = doc.state().unwrap();
    assert_eq!(state.connections.len(), 3);
    for open in [bare, from_out] {
        assert_eq!(
            state.connections[&open].wormhole_in(HOME).unwrap().sig_id,
            None
        );
    }
}

#[test]
fn a_connection_whose_end_is_not_open_cannot_be_picked() {
    let (mut doc, abc, bare) = with_sig_and_connection(5_000);
    doc.upsert_signature(&sig(HOME, "DEF-456", SignatureGroup::Wormhole, 3_000))
        .unwrap();
    doc.claim_signature(bare, &key(HOME, "DEF-456")).unwrap();
    let before = doc.heads();

    assert_eq!(
        doc.lead_to(
            &abc,
            OUT,
            ConnectionChoice::Existing(bare),
            t(9_000),
            &NoData
        ),
        Err(EditError::NotOpen {
            connection: bare,
            system: HOME,
        })
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn with_no_open_end_naming_adds_a_new_hole_even_if_already_connected() {
    let (mut doc, abc, bare) = with_sig_and_connection(5_000);
    doc.upsert_signature(&sig(HOME, "DEF-456", SignatureGroup::Wormhole, 3_000))
        .unwrap();
    doc.claim_signature(bare, &key(HOME, "DEF-456")).unwrap();

    let led = doc
        .lead_to(&abc, OUT, ConnectionChoice::Decide, t(9_000), &NoData)
        .unwrap();

    let LedTo::Founded(id) = led else {
        panic!("expected a new hole, got {led:?}")
    };
    assert_eq!(id.to_string(), "30000142:31000005@31000005/ABC-123");
    assert_eq!(doc.state().unwrap().connections.len(), 2);
}

#[test]
fn a_removed_connection_is_no_open_end() {
    let (mut doc, abc, bare) = with_sig_and_connection(5_000);
    doc.mark_connection_removed(bare, t(6_000)).unwrap();

    let led = doc
        .lead_to(&abc, OUT, ConnectionChoice::Decide, t(9_000), &NoData)
        .unwrap();

    assert!(matches!(led, LedTo::Founded(_)), "{led:?}");
}

#[test]
fn naming_the_far_sides_k162_claims_it_onto_the_hole_already_named() {
    let (mut doc, abc) = with_wormhole_sig();
    let founded = doc.name_unknown_system(&abc, OUT, t(9_000)).unwrap();
    doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 9_500))
        .unwrap();
    let xyz = key(OUT, "XYZ-999");

    assert_eq!(
        doc.lead_to(&xyz, HOME, ConnectionChoice::Decide, t(10_000), &NoData),
        Ok(LedTo::Claimed(founded))
    );

    let state = doc.state().unwrap();
    assert_eq!(state.connections.len(), 1, "no second hole");
    assert_eq!(
        state.connections[&founded].wormhole_in(OUT).unwrap().sig_id,
        Some(xyz.sig_id)
    );
}

#[test]
fn a_merged_hole_is_one_open_end_and_the_claim_goes_to_both_entries() {
    let (mut doc, abc) = with_wormhole_sig();
    let founded = doc.name_unknown_system(&abc, OUT, t(9_000)).unwrap();
    let bare = doc.add_connection(HOME, OUT, t(9_500)).unwrap();
    doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 9_500))
        .unwrap();
    let xyz = key(OUT, "XYZ-999");

    assert_eq!(
        doc.lead_to(&xyz, HOME, ConnectionChoice::Decide, t(10_000), &NoData),
        Ok(LedTo::Claimed(founded))
    );

    let state = doc.state().unwrap();
    for id in [founded, bare] {
        assert_eq!(
            state.connections[&id].wormhole_in(OUT).unwrap().sig_id,
            Some(xyz.sig_id),
            "{id}"
        );
    }
}

#[test]
fn leads_to_on_a_sig_claimed_later_re_points_it() {
    let (mut doc, abc, bare) = with_sig_and_connection(5_000);
    doc.claim_signature(bare, &abc).unwrap();
    doc.put_system(&System::new(THIRD, t(1_000))).unwrap();

    let led = doc
        .lead_to(&abc, THIRD, ConnectionChoice::Decide, t(9_000), &NoData)
        .unwrap();

    let LedTo::Founded(id) = led else {
        panic!("expected a new hole, got {led:?}")
    };
    let state = doc.state().unwrap();
    assert_eq!(
        state.connections[&bare].wormhole_in(HOME).unwrap().sig_id,
        None
    );
    assert_eq!(
        state.connections[&id].wormhole_in(HOME).unwrap().sig_id,
        Some(abc.sig_id)
    );
}

#[test]
fn leads_to_on_a_sig_claimed_later_can_claim_it_back_onto_the_same_hole() {
    let (mut doc, abc, bare) = with_sig_and_connection(5_000);
    doc.claim_signature(bare, &abc).unwrap();

    assert_eq!(
        doc.lead_to(&abc, OUT, ConnectionChoice::Decide, t(9_000), &NoData),
        Ok(LedTo::Claimed(bare)),
        "its own end is open once it is un-claimed"
    );
    assert_eq!(doc.state().unwrap().connections.len(), 1);
}

#[test]
fn leads_to_on_a_founding_signature_is_refused_here() {
    let (mut doc, abc) = with_wormhole_sig();
    let founded = doc.name_unknown_system(&abc, OUT, t(9_000)).unwrap();
    doc.put_system(&System::new(THIRD, t(1_000))).unwrap();
    let before = doc.heads();

    assert_eq!(
        doc.lead_to(&abc, THIRD, ConnectionChoice::Decide, t(9_500), &NoData),
        Err(EditError::FoundingSide {
            connection: founded,
            system: HOME,
        })
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn re_pointing_a_later_claim_leaves_a_removed_claimant_its_claim() {
    // HOME – OUT claims ABC-123 later; a removed HOME – THIRD still holds
    // it too (spec #100 §6.3).
    let (mut doc, abc, bare) = with_sig_and_connection(5_000);
    doc.claim_signature(bare, &abc).unwrap();
    doc.put_system(&System::new(THIRD, t(1_000))).unwrap();
    let removed = doc.add_connection(HOME, THIRD, t(5_000)).unwrap();
    doc.force_wormhole(removed, HOME, &wormhole("ABC-123", "H296"))
        .unwrap();
    doc.mark_connection_removed(removed, t(6_000)).unwrap();
    let fourth = SystemId(31000200);

    let led = doc
        .lead_to(&abc, fourth, ConnectionChoice::Decide, t(9_000), &NoData)
        .unwrap();

    let LedTo::Founded(id) = led else {
        panic!("expected a new hole, got {led:?}")
    };
    let state = doc.state().unwrap();
    let sig_at = |c: ConnectionId| state.connections[&c].wormhole_in(HOME).unwrap().sig_id;
    assert_eq!(sig_at(bare), None, "the visible claimant gives it up");
    assert_eq!(
        sig_at(removed),
        Some(abc.sig_id),
        "the removed one keeps it"
    );
    assert_eq!(sig_at(id), Some(abc.sig_id));
}

#[test]
fn re_pointing_a_later_claim_on_a_merged_hole_un_claims_both_entries() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 1_500))
        .unwrap();
    let founded = doc
        .name_unknown_system(&key(OUT, "XYZ-999"), HOME, t(3_000))
        .unwrap();
    let bare = doc.add_connection(HOME, OUT, t(3_000)).unwrap();
    doc.claim_signature(bare, &abc).unwrap();

    doc.lead_to(&abc, THIRD, ConnectionChoice::Decide, t(9_000), &NoData)
        .unwrap();

    let state = doc.state().unwrap();
    for id in [bare, founded] {
        assert_eq!(
            state.connections[&id].wormhole_in(HOME).unwrap().sig_id,
            None,
            "{id}"
        );
    }
}

#[test]
fn leads_to_on_a_conflicted_sig_is_refused() {
    let (mut doc, abc, bare) = with_sig_and_connection(5_000);
    doc.claim_signature(bare, &abc).unwrap();
    doc.put_system(&System::new(THIRD, t(1_000))).unwrap();
    let other = doc.add_connection(HOME, THIRD, t(5_000)).unwrap();
    doc.force_wormhole(other, HOME, &wormhole("ABC-123", "H296"))
        .unwrap();
    let before = doc.heads();

    assert_eq!(
        doc.lead_to(&abc, OUT, ConnectionChoice::Decide, t(9_000), &NoData),
        Err(EditError::Conflicting(abc)),
        "the conflict's picker settles it, not \"Leads to\""
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn setting_a_hole_type_leaves_the_sig_alone_and_writes_both_entries_of_a_merged_hole() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 1_500))
        .unwrap();
    let founded = doc
        .name_unknown_system(&key(OUT, "XYZ-999"), HOME, t(3_000))
        .unwrap();
    let bare = doc.add_connection(HOME, OUT, t(3_000)).unwrap();
    doc.claim_signature(founded, &abc).unwrap();

    doc.set_hole_type(founded, HOME, Some(&h296())).unwrap();

    let state = doc.state().unwrap();
    for id in [founded, bare] {
        assert_eq!(
            state.connections[&id].wormhole_in(HOME),
            Some(&wormhole("ABC-123", "H296")),
            "{id}"
        );
    }
    assert_eq!(
        state.connections[&founded].wormhole_in(OUT).unwrap().sig_id,
        Some(key(OUT, "XYZ-999").sig_id)
    );

    doc.set_hole_type(bare, HOME, None).unwrap();

    let state = doc.state().unwrap();
    for id in [founded, bare] {
        let w = state.connections[&id].wormhole_in(HOME).unwrap();
        assert_eq!(
            (w.sig_id, w.hole_type.as_ref()),
            (Some(abc.sig_id), None),
            "{id}"
        );
    }
}

#[test]
fn clearing_eol_on_either_entry_of_a_merged_hole_clears_both() {
    for clear_founded in [true, false] {
        let (mut doc, _) = with_wormhole_sig();
        doc.put_system(&System::new(OUT, t(1_000))).unwrap();
        doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 1_500))
            .unwrap();
        let founded = doc
            .name_unknown_system(&key(OUT, "XYZ-999"), HOME, t(3_000))
            .unwrap();
        let bare = doc.add_connection(HOME, OUT, t(3_000)).unwrap();
        doc.report_eol(founded, EolStage::Eol4h, t(4_000)).unwrap();
        doc.report_eol(bare, EolStage::Eol4h, t(5_000)).unwrap();

        doc.clear_eol(if clear_founded { founded } else { bare })
            .unwrap();

        let state = doc.state().unwrap();
        for id in [founded, bare] {
            assert_eq!(state.connections[&id].eol, None, "{id}");
        }
    }
}

#[test]
fn clearing_a_connections_eol_clears_the_report_its_claimed_signature_carried() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(3_000))
        .unwrap();
    let id = doc.add_connection(HOME, OUT, t(4_000)).unwrap();
    doc.claim_signature(id, &abc).unwrap();
    assert!(doc.state().unwrap().connections[&id].eol.is_some());

    doc.clear_eol(id).unwrap();
    // Un-claimed again, the signature's unknown system mustn't bring the
    // cleared report back.
    doc.unclaim_signature(id, HOME).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.connections[&id].eol, None);
    assert_eq!(state.signatures[&abc].eol, None);
}

#[test]
fn clearing_eol_clears_a_removed_twin_that_merges_back_on_undo() {
    let (mut doc, _) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 1_500))
        .unwrap();
    let founded = doc
        .name_unknown_system(&key(OUT, "XYZ-999"), HOME, t(3_000))
        .unwrap();
    let bare = doc.add_connection(HOME, OUT, t(3_000)).unwrap();
    doc.report_eol(founded, EolStage::Eol4h, t(4_000)).unwrap();
    doc.report_eol(bare, EolStage::Eol4h, t(5_000)).unwrap();
    let removed = doc
        .remove(
            &Removal {
                connections: [founded].into(),
                signatures: Default::default(),
            },
            t(6_000),
        )
        .unwrap();

    doc.clear_eol(bare).unwrap();
    doc.undo_removal(&removed).unwrap();

    let state = doc.state().unwrap();
    for id in [founded, bare] {
        assert_eq!(state.connections[&id].eol, None, "{id}");
    }
}

#[test]
fn a_claimed_signatures_eol_is_cleared_on_its_connection_not_the_signature() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(3_000))
        .unwrap();
    let id = doc.add_connection(HOME, OUT, t(4_000)).unwrap();
    doc.claim_signature(id, &abc).unwrap();
    let before = doc.heads();

    assert_eq!(
        doc.clear_signature_eol(&abc),
        Err(EditError::AlreadyClaimed {
            signature: abc,
            by: id
        })
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn a_clear_and_a_concurrent_eol_report_leave_the_report() {
    let (mut a, mut b) = two_members();
    let id = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    a.report_eol(id, EolStage::Eol4h, t(3_000)).unwrap();
    sync(&mut a, &mut b);

    a.clear_eol(id).unwrap();
    b.report_eol(id, EolStage::Eol4h, t(4_000)).unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    assert_eq!(state.connections[&id].eol, Some(eol4h(t(4_000), actor(2))));
    assert_eq!(state, b.state().unwrap());
}

#[test]
fn a_cleared_signature_eol_report_leaves_the_signature_with_no_eol() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(3_000))
        .unwrap();

    doc.clear_signature_eol(&abc).unwrap();

    assert_eq!(doc.state().unwrap().signatures[&abc].eol, None);
}

#[test]
fn clearing_eol_needs_the_connection_or_signature_on_the_map() {
    let (mut doc, _) = with_wormhole_sig();
    let missing = key(HOME, "XYZ-999");
    let no_connection = ConnectionId::new(HOME, OUT).unwrap();
    let before = doc.heads();

    assert_eq!(
        doc.clear_signature_eol(&missing),
        Err(EditError::UnknownSignature(missing))
    );
    assert_eq!(
        doc.clear_eol(no_connection),
        Err(EditError::UnknownConnection(no_connection))
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn clearing_an_eol_report_that_is_not_there_writes_nothing() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    let before = doc.heads();

    doc.clear_eol(id).unwrap();
    doc.clear_signature_eol(&abc).unwrap();

    assert_eq!(doc.heads(), before);
}

#[test]
fn a_cleared_mass_report_leaves_the_connection_with_no_mass() {
    let (mut doc, _) = two_members();
    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    doc.report_mass(id, MassState::Reduced, t(3_000)).unwrap();

    doc.clear_mass(id).unwrap();

    assert_eq!(doc.state().unwrap().connections[&id].mass, None);
}

#[test]
fn clearing_mass_on_either_entry_of_a_merged_hole_clears_both() {
    for clear_founded in [true, false] {
        let (mut doc, _) = with_wormhole_sig();
        doc.put_system(&System::new(OUT, t(1_000))).unwrap();
        doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 1_500))
            .unwrap();
        let founded = doc
            .name_unknown_system(&key(OUT, "XYZ-999"), HOME, t(3_000))
            .unwrap();
        let bare = doc.add_connection(HOME, OUT, t(3_000)).unwrap();
        doc.report_mass(founded, MassState::Reduced, t(4_000))
            .unwrap();
        doc.report_mass(bare, MassState::Reduced, t(5_000)).unwrap();

        doc.clear_mass(if clear_founded { founded } else { bare })
            .unwrap();

        let state = doc.state().unwrap();
        for id in [founded, bare] {
            assert_eq!(state.connections[&id].mass, None, "{id}");
        }
    }
}

#[test]
fn clearing_a_connections_mass_clears_the_report_its_claimed_signature_carried() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.report_signature_mass(&abc, MassState::Reduced, t(3_000))
        .unwrap();
    let id = doc.add_connection(HOME, OUT, t(4_000)).unwrap();
    doc.claim_signature(id, &abc).unwrap();
    assert!(doc.state().unwrap().connections[&id].mass.is_some());

    doc.clear_mass(id).unwrap();
    // Un-claimed again, the signature's unknown system mustn't bring the
    // cleared report back.
    doc.unclaim_signature(id, HOME).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.connections[&id].mass, None);
    assert_eq!(state.signatures[&abc].mass, None);

    doc.claim_signature(id, &abc).unwrap();
    assert_eq!(doc.state().unwrap().connections[&id].mass, None);
}

#[test]
fn clearing_mass_clears_a_removed_twin_that_merges_back_on_undo() {
    let (mut doc, _) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.upsert_signature(&sig(OUT, "XYZ-999", SignatureGroup::Wormhole, 1_500))
        .unwrap();
    let founded = doc
        .name_unknown_system(&key(OUT, "XYZ-999"), HOME, t(3_000))
        .unwrap();
    let bare = doc.add_connection(HOME, OUT, t(3_000)).unwrap();
    doc.report_mass(founded, MassState::Reduced, t(4_000))
        .unwrap();
    doc.report_mass(bare, MassState::Reduced, t(5_000)).unwrap();
    let removed = doc
        .remove(
            &Removal {
                connections: [founded].into(),
                signatures: Default::default(),
            },
            t(6_000),
        )
        .unwrap();

    doc.clear_mass(bare).unwrap();
    doc.undo_removal(&removed).unwrap();

    let state = doc.state().unwrap();
    for id in [founded, bare] {
        assert_eq!(state.connections[&id].mass, None, "{id}");
    }
}

#[test]
fn a_claimed_signatures_mass_is_cleared_on_its_connection_not_the_signature() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    doc.report_signature_mass(&abc, MassState::Reduced, t(3_000))
        .unwrap();
    let id = doc.add_connection(HOME, OUT, t(4_000)).unwrap();
    doc.claim_signature(id, &abc).unwrap();
    let before = doc.heads();

    assert_eq!(
        doc.clear_signature_mass(&abc),
        Err(EditError::AlreadyClaimed {
            signature: abc,
            by: id
        })
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn a_clear_and_a_concurrent_mass_report_leave_the_report() {
    let (mut a, mut b) = two_members();
    let id = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    a.report_mass(id, MassState::Reduced, t(3_000)).unwrap();
    sync(&mut a, &mut b);

    a.clear_mass(id).unwrap();
    b.report_mass(id, MassState::Reduced, t(4_000)).unwrap();
    sync(&mut a, &mut b);

    let state = a.state().unwrap();
    let mass = state.connections[&id].mass.as_ref().unwrap();
    assert_eq!((mass.at, &mass.by), (t(4_000), &actor(2)));
    assert_eq!(state, b.state().unwrap());
}

#[test]
fn a_cleared_signature_mass_report_leaves_the_signature_with_no_mass() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.report_signature_mass(&abc, MassState::Reduced, t(3_000))
        .unwrap();

    doc.clear_signature_mass(&abc).unwrap();

    assert_eq!(doc.state().unwrap().signatures[&abc].mass, None);
}

#[test]
fn undoing_a_signatures_mass_report_cleared_since_writes_nothing() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.report_signature_mass(&abc, MassState::Reduced, t(3_000))
        .unwrap();
    let written = doc
        .report_signature_mass(&abc, MassState::Critical, t(4_000))
        .unwrap()
        .unwrap();
    doc.clear_signature_mass(&abc).unwrap();
    let before = doc.heads();

    doc.undo_report(&written).unwrap();

    assert_eq!(doc.heads(), before);
    assert_eq!(doc.state().unwrap().signatures[&abc].mass, None);
}

#[test]
fn clearing_mass_needs_the_connection_or_signature_on_the_map() {
    let (mut doc, _) = with_wormhole_sig();
    let missing = key(HOME, "XYZ-999");
    let no_connection = ConnectionId::new(HOME, OUT).unwrap();
    let before = doc.heads();

    assert_eq!(
        doc.clear_signature_mass(&missing),
        Err(EditError::UnknownSignature(missing))
    );
    assert_eq!(
        doc.clear_mass(no_connection),
        Err(EditError::UnknownConnection(no_connection))
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn clearing_a_mass_report_that_is_not_there_writes_nothing() {
    let (mut doc, abc) = with_wormhole_sig();
    doc.put_system(&System::new(OUT, t(1_000))).unwrap();
    let id = doc.add_connection(HOME, OUT, t(2_000)).unwrap();
    let before = doc.heads();

    doc.clear_mass(id).unwrap();
    doc.clear_signature_mass(&abc).unwrap();

    assert_eq!(doc.heads(), before);
}

#[test]
fn a_signature_never_leads_to_an_abyssal_system() {
    let (mut doc, abc) = with_wormhole_sig();
    let abyssal = SystemId(32000001);
    let before = doc.heads();

    assert_eq!(
        doc.lead_to(&abc, abyssal, ConnectionChoice::Decide, t(9_000), &NoData),
        Err(EditError::Abyssal(abyssal))
    );
    assert_eq!(
        doc.name_unknown_system(&abc, abyssal, t(9_000)),
        Err(EditError::Abyssal(abyssal))
    );
    assert_eq!(doc.heads(), before);
}

#[test]
fn an_eol_1h_report_reads_back_with_its_stage() {
    let (mut doc, abc, id) = with_sig_and_connection(5_000);
    doc.report_eol(id, EolStage::Eol1h, t(6_000)).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol1h, t(7_000))
        .unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.connections[&id].eol, Some(eol1h(t(6_000), actor(1))));
    assert_eq!(state.signatures[&abc].eol, Some(eol1h(t(7_000), actor(1))));
}

#[test]
fn a_newer_eol_report_replaces_the_last_whatever_its_stage() {
    let (mut doc, abc, id) = with_sig_and_connection(5_000);
    doc.report_eol(id, EolStage::Eol1h, t(6_000)).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol1h, t(6_000))
        .unwrap();

    doc.report_eol(id, EolStage::Eol4h, t(7_000)).unwrap();
    doc.report_signature_eol(&abc, EolStage::Eol4h, t(7_000))
        .unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.connections[&id].eol, Some(eol4h(t(7_000), actor(1))));
    assert_eq!(state.signatures[&abc].eol, Some(eol4h(t(7_000), actor(1))));
}

/// Two members, each with HOME, OUT, the connection between them and the
/// wormhole signature ABC-123 in HOME, all synced.
fn two_members_with_a_hole() -> (MapDocument, MapDocument, ConnectionId, SignatureKey) {
    let (mut a, mut b) = two_members();
    let id = a.add_connection(HOME, OUT, t(2_000)).unwrap();
    a.upsert_signature(&sig(HOME, "ABC-123", SignatureGroup::Wormhole, 2_000))
        .unwrap();
    sync(&mut a, &mut b);
    (a, b, id, key(HOME, "ABC-123"))
}

#[test]
fn concurrent_eol_reports_settle_on_the_latest_report_time() {
    // Whichever member reports the later one, and so whichever edit
    // Automerge's own rule keeps, every member reads the later report.
    for later_by_a in [true, false] {
        let (mut a, mut b, id, abc) = two_members_with_a_hole();
        let (late, early) = if later_by_a {
            (&mut a, &mut b)
        } else {
            (&mut b, &mut a)
        };
        late.report_eol(id, EolStage::Eol1h, t(10_400)).unwrap();
        late.report_signature_eol(&abc, EolStage::Eol1h, t(10_400))
            .unwrap();
        early.report_eol(id, EolStage::Eol4h, t(10_300)).unwrap();
        early
            .report_signature_eol(&abc, EolStage::Eol4h, t(10_300))
            .unwrap();
        sync(&mut a, &mut b);

        let by = if later_by_a { actor(1) } else { actor(2) };
        for doc in [&a, &b] {
            let state = doc.state().unwrap();
            assert_eq!(
                state.connections[&id].eol,
                Some(eol1h(t(10_400), by.clone())),
                "later by a: {later_by_a}"
            );
            assert_eq!(
                state.signatures[&abc].eol,
                Some(eol1h(t(10_400), by.clone())),
                "later by a: {later_by_a}"
            );
        }
    }
}

#[test]
fn concurrent_eol_reports_made_at_the_same_time_settle_the_same_for_everyone() {
    let (mut a, mut b, id, _) = two_members_with_a_hole();
    a.report_eol(id, EolStage::Eol1h, t(10_400)).unwrap();
    b.report_eol(id, EolStage::Eol4h, t(10_400)).unwrap();
    sync(&mut a, &mut b);

    let eol = a.state().unwrap().connections[&id].eol.clone();
    assert!(eol.is_some());
    assert_eq!(b.state().unwrap().connections[&id].eol, eol);
}

#[test]
fn clearing_eol_clears_an_eol_1h_report_and_the_copy_a_claim_carried() {
    let (mut doc, abc, id) = with_sig_and_connection(5_000);
    doc.report_signature_eol(&abc, EolStage::Eol1h, t(6_000))
        .unwrap();
    doc.claim_signature(id, &abc).unwrap();
    assert!(doc.state().unwrap().connections[&id].eol.is_some());

    doc.clear_eol(id).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.connections[&id].eol, None);
    assert_eq!(state.signatures[&abc].eol, None);

    let (mut doc, abc) = with_wormhole_sig();
    doc.report_signature_eol(&abc, EolStage::Eol1h, t(6_000))
        .unwrap();
    doc.clear_signature_eol(&abc).unwrap();
    assert_eq!(doc.state().unwrap().signatures[&abc].eol, None);
}

#[test]
fn an_eol_report_in_the_old_stage_less_format_reads_as_no_report() {
    let (mut doc, abc, id) = with_sig_and_connection(5_000);
    // A raw copy of the document, to write what an older member wrote: the
    // time (8 bytes, big-endian), then the reporter's actor ID.
    let mut raw = automerge::AutoCommit::load(&doc.save_incremental()).unwrap();
    let mut old = 6_000_i64.to_be_bytes().to_vec();
    old.extend_from_slice(&actor(1).0);
    for (collection, key) in [
        ("connections", format!("{id}/eol")),
        (
            "signatures",
            format!("{}:{}/eol", abc.system_id, abc.sig_id),
        ),
    ] {
        use automerge::ReadDoc;
        use automerge::transaction::Transactable;
        let (_, obj) = raw.get(automerge::ROOT, collection).unwrap().unwrap();
        raw.put(&obj, key, automerge::ScalarValue::Bytes(old.clone()))
            .unwrap();
    }
    doc.load_incremental(&raw.save_incremental()).unwrap();

    let state = doc.state().unwrap();
    assert_eq!(state.connections[&id].eol, None);
    assert_eq!(state.signatures[&abc].eol, None);
}

#[test]
fn a_merged_hole_ranks_its_entries_eol_reports_as_concurrent_ones_are() {
    // Same report time: the greater reporter wins, whichever entry holds it.
    let bare = Connection {
        eol: Some(eol1h(t(5_000), actor(2))),
        ..Connection::new(HOME, OUT, t(1_000)).unwrap()
    };
    let founded = ConnectionId::founded(HOME, OUT, key(HOME, "ABC-123")).unwrap();
    let keyed = Connection {
        id: founded,
        eol: Some(eol4h(t(5_000), actor(1))),
        ..Connection::new(HOME, OUT, t(1_000)).unwrap()
    };

    for (a, b) in [(&bare, &keyed), (&keyed, &bare)] {
        assert_eq!(merged_connection(a, b).eol, Some(eol1h(t(5_000), actor(2))));
    }
}

/// The systems showing to a member who knows of no online character.
fn showing(doc: &MapDocument) -> Vec<SystemId> {
    let chains = polarized_core::chains(&doc.state().unwrap(), &Default::default());
    chains.showing().collect()
}

#[test]
fn signed_homes_are_the_maps_homes_whatever_the_document_says() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    let far = SystemId(31000200);
    for system in [HOME, OUT, THIRD, far] {
        doc.add_system(system, t(1)).unwrap();
    }
    doc.add_connection(HOME, THIRD, t(1)).unwrap();
    doc.add_connection(THIRD, far, t(1)).unwrap();
    doc.set_homes(&Homes::new(far)).unwrap();
    let homes = |doc: &MapDocument| doc.state().unwrap().homes.map(Vec::from);
    assert_eq!(homes(&doc), Some(vec![far]));

    doc.set_signed_homes(Some(vec![OUT, HOME]));
    assert_eq!(homes(&doc), Some(vec![OUT, HOME]));
    assert_eq!(doc.document_homes(), Some(vec![far]));
    // An old client writes the document's homes.
    doc.set_homes(&Homes::new(THIRD)).unwrap();
    assert_eq!(homes(&doc), Some(vec![OUT, HOME]));
    // What shows is worked out from the signed ones.
    assert_eq!(showing(&doc), [OUT, HOME, THIRD, far]);

    // An empty signed list is no homes; no signed list, the document's.
    doc.set_signed_homes(Some(vec![]));
    assert_eq!(homes(&doc), None);
    doc.set_signed_homes(None);
    assert_eq!(homes(&doc), Some(vec![THIRD]));
}

#[test]
fn a_signed_home_the_document_lacks_causes_no_error_and_shows_once_it_arrives() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    doc.add_system(HOME, t(1)).unwrap();
    doc.add_system(OUT, t(1)).unwrap();
    doc.add_connection(HOME, OUT, t(1)).unwrap();
    doc.set_signed_homes(Some(vec![THIRD, HOME]));
    let state = doc.state().unwrap();
    assert!(!state.systems.contains_key(&THIRD));
    assert_eq!(showing(&doc), [OUT, HOME]);
    doc.import_eve_scout(&[], &Default::default(), t(2))
        .unwrap();
    doc.add_system(THIRD, t(3)).unwrap();
    let state = doc.state().unwrap();
    assert!(state.homes.unwrap().contains(THIRD) && state.systems.contains_key(&THIRD));
}

#[test]
fn copying_homes_into_the_document_can_empty_them_and_writes_only_a_change() {
    let mut doc = MapDocument::create(MAP, name("Home chain"), actor(1));
    let start = doc.heads();
    doc.write_homes(&[]).unwrap();
    assert_eq!(doc.heads(), start, "it had none");
    doc.write_homes(&[OUT, HOME]).unwrap();
    assert_eq!(doc.document_homes(), Some(vec![OUT, HOME]));
    let written = doc.heads();
    doc.write_homes(&[OUT, HOME]).unwrap();
    assert_eq!(doc.heads(), written);
    doc.write_homes(&[]).unwrap();
    assert_eq!(doc.document_homes(), Some(vec![]));
    assert_eq!(doc.state().unwrap().homes, None);

    let id = doc.id();
    let mut joiner = MapDocument::empty(id, actor(2));
    assert_eq!(joiner.document_homes(), None, "not arrived yet");
    assert_eq!(joiner.write_homes(&[HOME]), Err(EditError::NotInitialised));
}
