//! A data directory written by M1 opens unchanged in M2, and its maps can
//! be shared.

use std::fs;

use crate::common::*;
use polarized_core::{ActorId, MapDocument, MapId};
use polarized_runtime::MemoryNetwork;

fn byte_list(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

#[tokio::test]
async fn an_m1_data_directory_still_opens_and_its_map_can_be_shared() {
    let dirs = Dirs::new();
    let root = dirs.path("m1");
    let map_id = MapId([0x11; 16]);
    let mut doc = MapDocument::create(map_id, name("Old map"), ActorId(vec![0x33; 16]));
    let epoch = doc.id().epoch;
    let map_dir = root.join("maps").join(map_id.to_string());
    let epoch_hex: String = epoch.id.iter().map(|b| format!("{b:02x}")).collect();
    let epoch_dir = map_dir
        .join("epochs")
        .join(format!("{}-{epoch_hex}", epoch.seq));
    fs::create_dir_all(epoch_dir.join("changes")).unwrap();
    fs::write(epoch_dir.join("snapshot.am"), doc.save()).unwrap();
    fs::write(root.join("installation.json"), r#"{"format_version":1}"#).unwrap();
    // map.json as M1 wrote it: a plain epoch and no known peers.
    let map_json = format!(
        concat!(
            "{{\n",
            "  \"map_id\": [{}],\n",
            "  \"epoch\": {{ \"seq\": {}, \"id\": [{}] }},\n",
            "  \"onion_nickname\": \"pz-0123456789abcdef0123\",\n",
            "  \"actor_id\": [{}],\n",
            "  \"secret\": [{}],\n",
            "  \"switches\": {{ \"90000001\": true }},\n",
            "  \"switch_default\": false\n",
            "}}\n"
        ),
        byte_list(&[0x11; 16]),
        epoch.seq,
        byte_list(&epoch.id),
        byte_list(&[0x33; 16]),
        byte_list(&[0x44; 32]),
    );
    fs::write(map_dir.join("map.json"), map_json).unwrap();

    let network = MemoryNetwork::new();
    let old = Node::open(&network, &dirs, "m1").await;
    let member = old.installation.member(map_id).unwrap();
    assert_eq!(member.state().await.unwrap().meta.name.as_str(), "Old map");
    assert_eq!(member.epoch(), Some(epoch));
    assert!(member.is_switched_on(90000001));
    assert!(member.known_peers().is_empty());
    add_system(&member, 31000001).await;

    let b = Node::open(&network, &dirs, "b").await;
    let joined = b
        .installation
        .join(member.invite().await.unwrap())
        .await
        .unwrap()
        .member;
    converge(&[&member, &joined]).await;
    old.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}
