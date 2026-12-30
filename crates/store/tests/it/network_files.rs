//! What M2 adds to a map's files: joined maps without a document yet, known
//! peers, per-peer sync state and leaving.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use polarized_core::{ActorId, Epoch, MapId};
use polarized_store::{DataDir, MapFiles, MapRecord, MapSecret, SeenOnline};

const PEER_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";
const PEER_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.onion";

fn epoch(n: u8) -> Epoch {
    Epoch {
        seq: 0,
        id: [n; 16],
    }
}

fn joined_record(n: u8) -> MapRecord {
    MapRecord {
        map_id: MapId([n; 16]),
        epoch: None,
        onion_nickname: format!("pz-test-{n}"),
        actor_id: ActorId(vec![n; 16]),
        secret: MapSecret([n + 2; 32]),
        switches: BTreeMap::new(),
        switch_default: false,
        known_peers: vec![PEER_A.to_owned()],
        policy: None,
        gate_drops: Default::default(),
        roles: None,
        presence_shown: Default::default(),
        heard_of: Default::default(),
        known_seen: Default::default(),
    }
}

fn reopen_only_map(root: &Path) -> (DataDir, MapFiles) {
    let dir = DataDir::open(root).unwrap();
    let mut maps = dir.maps().unwrap();
    assert_eq!(maps.len(), 1);
    (dir, maps.pop().unwrap())
}

#[test]
fn a_joined_map_has_no_document_until_it_adopts_an_epoch() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let dir = DataDir::open(tmp.path()).unwrap();
        let map = dir.join_map(&joined_record(1)).unwrap();
        assert_eq!(map.load().unwrap(), None);
    }

    {
        let (_dir, mut map) = reopen_only_map(tmp.path());
        assert_eq!(map.record(), &joined_record(1));
        assert_eq!(map.load().unwrap(), None);
        assert!(!map.dir().join("epochs").exists());

        map.adopt_epoch(epoch(7), b"empty doc").unwrap();
        map.append_change(b"first sync").unwrap();
    }

    let (_dir, map) = reopen_only_map(tmp.path());
    assert_eq!(map.record().epoch, Some(epoch(7)));
    let stored = map.load().unwrap().unwrap();
    assert_eq!(stored.snapshot, b"empty doc");
    assert_eq!(stored.changes, vec![b"first sync".to_vec()]);
}

#[test]
fn heard_of_addresses_are_kept_apart_from_the_known_peers_and_older_files_load() {
    let tmp = tempfile::tempdir().unwrap();
    let seen = SeenOnline {
        last_heard_at: 1_798_113_600_000,
        hours: 1 << 12,
    };
    let path = {
        let dir = DataDir::open(tmp.path()).unwrap();
        let mut map = dir.join_map(&joined_record(1)).unwrap();
        let path = map.dir().join("map.json");
        let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        // As a file from before they were kept.
        assert!(json.get("heard_of").is_none(), "{json}");
        assert!(json.get("known_seen").is_none(), "{json}");
        map.update_record(|r| {
            r.heard_of.insert(PEER_B.to_owned(), seen);
            r.known_seen.insert(PEER_A.to_owned(), seen);
        })
        .unwrap();
        path
    };
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(json["known_peers"], serde_json::json!([PEER_A]));

    let (_dir, map) = reopen_only_map(tmp.path());
    let record = map.record();
    assert_eq!(record.known_peers, [PEER_A]);
    assert_eq!(record.heard_of, BTreeMap::from([(PEER_B.to_owned(), seen)]));
    assert_eq!(
        record.known_seen,
        BTreeMap::from([(PEER_A.to_owned(), seen)])
    );
}

#[test]
fn a_map_without_a_document_takes_no_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let mut map = dir.join_map(&joined_record(1)).unwrap();
    assert!(map.append_change(b"x").is_err());
    assert!(map.compact(b"x").is_err());
    assert!(map.write_sync_state(PEER_A, b"x").is_err());
}

#[test]
fn sync_state_is_kept_per_peer_and_found_again() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let dir = DataDir::open(tmp.path()).unwrap();
        let mut map = dir.join_map(&joined_record(1)).unwrap();
        map.adopt_epoch(epoch(7), b"doc").unwrap();
        assert_eq!(map.read_sync_state(PEER_A).unwrap(), None);
        map.write_sync_state(PEER_A, b"state a").unwrap();
        map.write_sync_state(PEER_B, b"state b").unwrap();
        map.write_sync_state(PEER_A, b"state a2").unwrap();
    }

    let (_dir, map) = reopen_only_map(tmp.path());
    assert_eq!(
        map.read_sync_state(PEER_A).unwrap(),
        Some(b"state a2".to_vec())
    );
    assert_eq!(
        map.read_sync_state(PEER_B).unwrap(),
        Some(b"state b".to_vec())
    );
    let file = map
        .dir()
        .join("epochs")
        .join(format!("0-{}", "07".repeat(16)))
        .join("sync")
        .join(format!("{PEER_A}.bin"));
    assert_eq!(fs::read(file).unwrap(), b"state a2");
}

#[test]
fn a_peer_name_that_is_not_an_onion_address_never_becomes_a_path() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let mut map = dir.join_map(&joined_record(1)).unwrap();
    map.adopt_epoch(epoch(7), b"doc").unwrap();
    for bad in [
        "../../evil.onion",
        "",
        "x/y.onion",
        "UPPER.onion",
        "a.onion\0",
    ] {
        assert!(map.write_sync_state(bad, b"x").is_err(), "{bad:?}");
        assert!(map.read_sync_state(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn known_peers_are_saved_and_old_map_json_has_none() {
    let tmp = tempfile::tempdir().unwrap();
    let path = {
        let dir = DataDir::open(tmp.path()).unwrap();
        let mut map = dir.join_map(&joined_record(1)).unwrap();
        map.update_record(|r| r.known_peers.push(PEER_B.to_owned()))
            .unwrap();
        map.dir().join("map.json")
    };
    {
        let (_dir, map) = reopen_only_map(tmp.path());
        assert_eq!(map.record().known_peers, vec![PEER_A, PEER_B]);
    }

    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    json.as_object_mut().unwrap().remove("known_peers");
    fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
    let (_dir, map) = reopen_only_map(tmp.path());
    assert!(map.record().known_peers.is_empty());
}

#[test]
fn removing_a_map_deletes_its_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let mut map = dir.join_map(&joined_record(1)).unwrap();
    map.adopt_epoch(epoch(7), b"doc").unwrap();
    map.write_sync_state(PEER_A, b"state").unwrap();
    let path = map.dir().to_owned();

    map.remove().unwrap();
    assert!(!path.exists());
    assert!(dir.maps().unwrap().is_empty());
    assert_eq!(fs::read_dir(tmp.path().join("maps")).unwrap().count(), 0);
}
