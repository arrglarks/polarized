//! The roster (ADR 0017): each member puts its own characters on it the
//! first time they are switched on in the map, and takes them off only as
//! it leaves.

mod common;

use common::*;
use polarized_runtime::{Character, Installation, Member, MemoryNetwork};

async fn log_in(installation: &Installation, id: u64, name: &str) {
    let character = Character {
        id,
        name: name.to_owned(),
    };
    installation
        .update_characters(move |list| list.push(character))
        .await
        .unwrap();
}

/// The map's roster as (member, character, name).
async fn roster(member: &Member) -> Vec<(String, u64, String)> {
    let state = member.state().await.unwrap();
    state
        .roster
        .into_iter()
        .map(|e| (e.member, e.character_id, e.name))
        .collect()
}

async fn wait_roster(member: &Member, what: &str, mut wanted: Vec<(String, u64, String)>) {
    wanted.sort();
    eventually(what, || async { roster(member).await == wanted }).await;
}

async fn line(member: &Member, id: u64, name: &str) -> (String, u64, String) {
    (
        address(member).await.as_str().to_owned(),
        id,
        name.to_owned(),
    )
}

#[tokio::test]
async fn a_character_switched_on_joins_the_roster_once_and_stays_when_switched_off() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    log_in(&a.installation, 1, "Arr").await;
    assert_eq!(
        roster(&map_b).await,
        [],
        "logged in, but switched on nowhere"
    );

    map_a.set_switch(1, true).await.unwrap();
    let arr = line(&map_a, 1, "Arr").await;
    wait_roster(&map_b, "B to see A's character", vec![arr.clone()]).await;
    let joined = map_b.state().await.unwrap().roster;

    map_a.set_switch(1, false).await.unwrap();
    map_a.set_switch(1, true).await.unwrap();
    // B's own comes after, so whatever A wrote before it has arrived.
    log_in(&b.installation, 2, "Bee").await;
    map_b.set_switch(2, true).await.unwrap();
    let bee = line(&map_b, 2, "Bee").await;
    wait_roster(&map_a, "A to see B's character", vec![arr, bee]).await;
    let after = map_a.state().await.unwrap().roster;
    assert!(after.contains(&joined[0]), "the entry never changed");

    map_a.set_switch(1, false).await.unwrap();
    b.installation
        .update_characters(|list| list.clear())
        .await
        .unwrap();
    add_system(&map_a, 31000009).await;
    converge(&[&map_a, &map_b]).await;
    assert_eq!(map_b.state().await.unwrap().roster, after);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_character_switched_on_before_the_map_arrives_joins_the_roster_once_it_does() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let map_a = a.installation.create_map(name("Chain")).await.unwrap();
    let invite = map_a.invite().await.unwrap();
    let map_id = map_a.map_id();
    a.installation.shutdown().await.unwrap();

    let b = Node::open(&network, &dirs, "b").await;
    log_in(&b.installation, 2, "Bee").await;
    let map_b = b.installation.join(invite).await.unwrap();
    map_b.set_switch(2, true).await.unwrap();
    assert!(map_b.state().await.is_err(), "nobody to send the map yet");
    b.installation.shutdown().await.unwrap();

    // Both come back, and the map arrives.
    let a = Node::open(&network, &dirs, "a").await;
    let b = Node::open(&network, &dirs, "b").await;
    let map_a = a.installation.member(map_id).unwrap();
    let map_b = b.installation.member(map_id).unwrap();
    let bee = line_of(&map_b, &map_a).await;
    wait_roster(&map_a, "A to see B's character", vec![bee]).await;
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}

/// Bee's line, once `joined`'s map has arrived so its address is known.
async fn line_of(joined: &Member, with: &Member) -> (String, u64, String) {
    eventually("the map to arrive", || async {
        joined.state().await.is_ok() && with.state().await.is_ok()
    })
    .await;
    line(joined, 2, "Bee").await
}

#[tokio::test]
async fn characters_already_switched_on_join_the_roster_on_start() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let a = Node::open(&network, &dirs, "a").await;
    let map = a
        .installation
        .create_map_for(name("Chain"), &[1])
        .await
        .unwrap();
    let map_id = map.map_id();
    // Listed only after the map started: as in a map from before the
    // roster, it is switched on but not on the roster.
    address(&map).await;
    log_in(&a.installation, 1, "Arr").await;
    assert_eq!(roster(&map).await, []);
    a.installation.shutdown().await.unwrap();

    let a = Node::open(&network, &dirs, "a").await;
    let map = a.installation.member(map_id).unwrap();
    let arr = line(&map, 1, "Arr").await;
    wait_roster(&map, "its character to be added", vec![arr]).await;
    a.installation.shutdown().await.unwrap();
}

#[tokio::test]
async fn leaving_takes_the_members_characters_off_the_roster_for_those_who_stay() {
    let network = MemoryNetwork::new();
    let dirs = Dirs::new();
    let (a, map_a, b, map_b) = shared_map(&network, &dirs).await;
    log_in(&a.installation, 1, "Arr").await;
    log_in(&b.installation, 2, "Bee").await;
    map_a.set_switch(1, true).await.unwrap();
    map_b.set_switch(2, true).await.unwrap();
    let arr = line(&map_a, 1, "Arr").await;
    let bee = line(&map_b, 2, "Bee").await;
    wait_roster(&map_a, "both on the roster", vec![arr.clone(), bee.clone()]).await;
    wait_roster(&map_b, "both on the roster", vec![arr.clone(), bee]).await;

    b.installation.leave(map_b.map_id()).await.unwrap();
    // B is gone, so A already has all it will ever get from it.
    assert_eq!(roster(&map_a).await, [arr]);
    a.installation.shutdown().await.unwrap();
    b.installation.shutdown().await.unwrap();
}
