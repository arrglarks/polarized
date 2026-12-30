use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use polarized_core::{AccessPolicy, ActorId, Epoch, MapId};
use polarized_store::{
    DataDir, MAX_CHANGE_FILES, MapFiles, MapRecord, MapSecret, RolesRecord, SigningSecret,
};

fn record(n: u8) -> MapRecord {
    MapRecord {
        map_id: MapId([n; 16]),
        epoch: Some(Epoch {
            seq: 0,
            id: [n + 1; 16],
        }),
        onion_nickname: format!("pz-test-{n}"),
        actor_id: ActorId(vec![n; 16]),
        secret: MapSecret([n + 2; 32]),
        switches: BTreeMap::from([(90000001, true)]),
        switch_default: true,
        known_peers: Vec::new(),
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
    let map = maps.pop().unwrap();
    (dir, map)
}

#[test]
fn a_created_map_is_found_again_with_its_record_and_snapshot() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let dir = DataDir::open(tmp.path()).unwrap();
        dir.create_map(&record(1), b"snapshot one").unwrap();
    }

    let (_dir, map) = reopen_only_map(tmp.path());
    assert_eq!(map.record(), &record(1));
    let stored = map.load().unwrap().unwrap();
    assert_eq!(stored.snapshot, b"snapshot one");
    assert!(stored.changes.is_empty());
}

#[test]
fn appended_changes_are_loaded_after_the_snapshot_in_the_order_written() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let dir = DataDir::open(tmp.path()).unwrap();
        let mut map = dir.create_map(&record(1), b"snap").unwrap();
        for change in [&b"first"[..], b"second", b"third"] {
            map.append_change(change).unwrap();
        }
        // Dropped without compacting, as after a crash.
    }

    let (_dir, map) = reopen_only_map(tmp.path());
    let stored = map.load().unwrap().unwrap();
    assert_eq!(stored.snapshot, b"snap");
    assert_eq!(
        stored.changes,
        vec![b"first".to_vec(), b"second".to_vec(), b"third".to_vec()]
    );
    assert_eq!(map.change_files(), 3);
}

#[test]
fn appending_continues_after_the_changes_found_on_load() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let dir = DataDir::open(tmp.path()).unwrap();
        let mut map = dir.create_map(&record(1), b"snap").unwrap();
        map.append_change(b"a").unwrap();
    }
    {
        let (_dir, mut map) = reopen_only_map(tmp.path());
        map.append_change(b"b").unwrap();
    }

    let (_dir, map) = reopen_only_map(tmp.path());
    assert_eq!(
        map.load().unwrap().unwrap().changes,
        vec![b"a".to_vec(), b"b".to_vec()]
    );
}

#[test]
fn a_map_needs_compaction_once_it_has_more_than_ten_change_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let mut map = dir.create_map(&record(1), b"snap").unwrap();

    for i in 0..MAX_CHANGE_FILES {
        map.append_change(&[i as u8]).unwrap();
    }
    assert_eq!(MAX_CHANGE_FILES, 10);
    assert!(!map.needs_compaction());

    map.append_change(b"eleventh").unwrap();
    assert!(map.needs_compaction());
}

#[test]
fn compaction_replaces_the_snapshot_and_removes_the_change_files() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let dir = DataDir::open(tmp.path()).unwrap();
        let mut map = dir.create_map(&record(1), b"old").unwrap();
        map.append_change(b"x").unwrap();
        map.append_change(b"y").unwrap();
        map.compact(b"new").unwrap();
        assert_eq!(map.change_files(), 0);
        assert!(!map.needs_compaction());
        map.append_change(b"z").unwrap();
    }

    let (_dir, map) = reopen_only_map(tmp.path());
    let stored = map.load().unwrap().unwrap();
    assert_eq!(stored.snapshot, b"new");
    assert_eq!(stored.changes, vec![b"z".to_vec()]);
}

#[test]
fn a_half_written_change_file_is_ignored_on_load() {
    let tmp = tempfile::tempdir().unwrap();
    let changes_dir = {
        let dir = DataDir::open(tmp.path()).unwrap();
        let mut map = dir.create_map(&record(1), b"snap").unwrap();
        map.append_change(b"whole").unwrap();
        map.changes_dir().unwrap()
    };
    // A write that died before its rename leaves only a temp file behind.
    fs::write(changes_dir.join("00000000000000000099.am.tmp"), b"torn").unwrap();

    let (_dir, map) = reopen_only_map(tmp.path());
    assert_eq!(
        map.load().unwrap().unwrap().changes,
        vec![b"whole".to_vec()]
    );
}

#[test]
fn every_map_in_the_data_directory_is_found() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let dir = DataDir::open(tmp.path()).unwrap();
        dir.create_map(&record(1), b"one").unwrap();
        dir.create_map(&record(2), b"two").unwrap();
    }

    let dir = DataDir::open(tmp.path()).unwrap();
    let mut ids: Vec<_> = dir
        .maps()
        .unwrap()
        .iter()
        .map(|m| m.record().map_id)
        .collect();
    ids.sort();
    assert_eq!(ids, vec![MapId([1; 16]), MapId([2; 16])]);
}

#[test]
fn the_lock_is_held_while_a_map_taken_from_the_data_directory_is_alive() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let map = dir.create_map(&record(1), b"snap").unwrap();
    drop(dir);

    assert!(DataDir::open(tmp.path()).is_err());
    drop(map);
    DataDir::open(tmp.path()).unwrap();
}

#[cfg(unix)]
#[test]
fn map_json_is_readable_only_by_its_owner() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let map = dir.create_map(&record(1), b"snap").unwrap();

    let mode = fs::metadata(map.dir().join("map.json"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn the_map_secret_is_not_shown_in_debug_output() {
    let shown = format!("{:?}", record(1));
    assert!(!shown.contains("3, 3, 3"), "{shown}");
}

#[test]
fn an_updated_record_is_found_again_and_stays_private() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let dir = DataDir::open(tmp.path()).unwrap();
        let mut map = dir.create_map(&record(1), b"snap").unwrap();
        map.update_record(|r| {
            r.switches.insert(90000001, false);
            r.switches.insert(90000002, true);
        })
        .unwrap();
        assert!(!map.record().switches[&90000001]);
    }

    let (_dir, map) = reopen_only_map(tmp.path());
    let expected = BTreeMap::from([(90000001, false), (90000002, true)]);
    assert_eq!(map.record().switches, expected);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(map.dir().join("map.json"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_map_json_from_before_switch_defaults_switches_characters_on() {
    let tmp = tempfile::tempdir().unwrap();
    let path = {
        let dir = DataDir::open(tmp.path()).unwrap();
        let map = dir.create_map(&record(1), b"snap").unwrap();
        map.dir().join("map.json")
    };
    let mut json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    json.as_object_mut().unwrap().remove("switch_default");
    fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();

    let (_dir, map) = reopen_only_map(tmp.path());
    assert!(map.record().switch_default);
}

#[test]
fn a_gated_maps_policy_is_kept_next_to_the_secret() {
    let tmp = tempfile::tempdir().unwrap();
    let policy = AccessPolicy::new(vec![98_000_001], vec![99_000_001]).unwrap();
    let gated = MapRecord {
        policy: Some(policy.clone()),
        ..record(1)
    };
    let path = {
        let dir = DataDir::open(tmp.path()).unwrap();
        dir.join_map(&gated).unwrap().dir().join("map.json")
    };
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        json["policy"],
        serde_json::json!({"corp_ids": [98_000_001], "alliance_ids": [99_000_001]})
    );

    let (_dir, map) = reopen_only_map(tmp.path());
    assert_eq!(map.record().policy, Some(policy));
}

#[test]
fn a_gated_maps_owner_key_own_signing_key_and_snapshots_are_kept_as_hex() {
    let tmp = tempfile::tempdir().unwrap();
    let roles = RolesRecord {
        founding_owner: [0xab; 32],
        signing_key: SigningSecret([0xcd; 32]),
        snapshots: vec![vec![2, 0xff], vec![3]],
    };
    let gated = MapRecord {
        policy: Some(AccessPolicy::new(vec![98_000_001], vec![]).unwrap()),
        roles: Some(roles.clone()),
        ..record(1)
    };
    assert!(
        !format!("{gated:?}").contains("205"),
        "Debug leaves the signing key out"
    );
    let path = {
        let dir = DataDir::open(tmp.path()).unwrap();
        dir.join_map(&gated).unwrap().dir().join("map.json")
    };
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        json["roles"],
        serde_json::json!({
            "founding_owner": "ab".repeat(32),
            "signing_key": "cd".repeat(32),
            "snapshots": ["02ff", "03"],
        })
    );

    let (_dir, map) = reopen_only_map(tmp.path());
    assert_eq!(map.record().roles, Some(roles));
}

#[test]
fn an_ungated_map_json_has_no_policy_and_older_ones_load_as_ungated() {
    let tmp = tempfile::tempdir().unwrap();
    let path = {
        let dir = DataDir::open(tmp.path()).unwrap();
        dir.create_map(&record(1), b"snap")
            .unwrap()
            .dir()
            .join("map.json")
    };
    let json: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(json.get("policy").is_none(), "{json}");
    assert!(json.get("roles").is_none(), "{json}");

    let (_dir, map) = reopen_only_map(tmp.path());
    assert_eq!(map.record().policy, None);
    assert_eq!(map.record().roles, None);
}

#[test]
fn the_webs_picture_is_kept_as_it_came_and_replaced_by_the_next() {
    let tmp = tempfile::tempdir().unwrap();
    {
        let dir = DataDir::open(tmp.path()).unwrap();
        let mut map = dir.create_map(&record(1), b"snap").unwrap();
        assert_eq!(map.read_web_picture(), None);
        map.write_web_picture("the first").unwrap();
        map.write_web_picture("not even JSON: ä").unwrap();
    }

    let (_dir, map) = reopen_only_map(tmp.path());
    assert_eq!(map.read_web_picture().as_deref(), Some("not even JSON: ä"));
}

#[test]
fn a_picture_of_the_web_that_cant_be_read_counts_as_none() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let mut map = dir.create_map(&record(1), b"snap").unwrap();
    let path = map.dir().join("web.json");

    fs::write(&path, b"cut short \xff").unwrap();
    assert_eq!(map.read_web_picture(), None);
    map.write_web_picture("the next").unwrap();
    assert_eq!(map.read_web_picture().as_deref(), Some("the next"));

    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert_eq!(map.read_web_picture(), None);
}

#[test]
fn the_webs_picture_is_deleted_with_its_map() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = DataDir::open(tmp.path()).unwrap();
    let mut map = dir.create_map(&record(1), b"snap").unwrap();
    map.write_web_picture("a picture").unwrap();

    map.remove().unwrap();
    assert_eq!(fs::read_dir(tmp.path().join("maps")).unwrap().count(), 0);
    let map = dir.create_map(&record(1), b"snap").unwrap();
    assert_eq!(map.read_web_picture(), None);
}
