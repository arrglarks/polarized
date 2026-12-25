//! A gated map with no character switched on for it is disconnected, so it
//! takes no kills until one is (spec #382 §6, ADR 0019, ADR 0020). Whole
//! installations on an in-memory network, against one fake zKillboard and
//! a fake EVE SSO and ESI.

use std::sync::Arc;
use std::time::Duration;

use crate::common::kill_world::{
    J150625, KillWorld, MINUTE, SECOND, connected, create, feed, join, shows,
};
use crate::common::{Recorder, eventually, invite, log_in_with_gate, sso_login, switch_on};
use polarized_app::Shell;
use polarized_app::topic::{CharacterId, KillFeedState, Kills, KillsChoice, PolicyIds, UiMapId};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};

const ARR: u64 = 2112625428;
const BEE: u64 = 2112000001;

const CORP: u32 = 109299958;
const OTHER_CORP: u32 = 98388312;

const NOBODY_ASKED: [Option<u64>; 0] = [];

/// The world, and a fake EVE where Arr and Bee are in the corporation the
/// gated maps let in.
struct Gated {
    world: KillWorld,
    sso: FakeSso,
}

impl Gated {
    async fn new() -> Self {
        let sso = FakeSso::start().await;
        sso.set_affiliation(ARR, CORP, None);
        sso.set_affiliation(BEE, CORP, None);
        Self {
            world: KillWorld::new().await,
            sso,
        }
    }

    /// How often anyone's affiliation was asked for.
    fn checks(&self) -> usize {
        let requests = self.sso.public_requests();
        (requests.iter())
            .filter(|request| request.path.contains("affiliation"))
            .count()
    }

    /// An installation that reads, with `character` logged in.
    async fn reader(&self, name: &str, spread: Duration, character: u64) -> Shell<Recorder> {
        let zkillboard = Some(self.world.zkillboard.config());
        let login = sso_login(&self.sso, Arc::new(MemoryKeychain::default()));
        let shell = self.world.open_with(name, zkillboard, spread, login).await;
        log_in_with_gate(&shell, &self.sso, character, name).await;
        // It may be on in several maps.
        shell.confirm_shared_characters().await.unwrap();
        shell
    }
}

/// `shell` creates a gated map with home J150625 and no character switched
/// on. It is the active map then.
async fn create_gated(shell: &Shell<Recorder>) -> UiMapId {
    let policy = PolicyIds {
        corp_ids: vec![CORP],
        alliance_ids: vec![],
    };
    let map = (shell.create_gated_map("Night Ops".into(), policy).await).unwrap();
    shell.add_home(map.clone(), J150625).await.unwrap();
    map
}

/// Switches `character` off for `map`, though it is the last one there.
async fn switch_off(shell: &Shell<Recorder>, character: u64, map: &UiMapId) {
    (shell
        .switch_off_last_character(CharacterId(character), map.clone())
        .await)
        .unwrap();
}

/// A gated map with two members, A and B, connected, each with its own
/// character on. A reads, and both show kill 1.
async fn a_reads_for_b(gated: &Gated) -> (Shell<Recorder>, Shell<Recorder>, UiMapId) {
    let world = &gated.world;
    let a = gated.reader("a", Duration::ZERO, ARR).await;
    let map = create_gated(&a).await;
    switch_on(&a, ARR, &map).await;
    world.publish(1);
    world.run(20 * SECOND, [&a]).await;
    let b = gated.reader("b", Duration::ZERO, BEE).await;
    b.join_map(invite(&a, &map).await).await.unwrap();
    switch_on(&b, BEE, &map).await;
    for shell in [&a, &b] {
        connected(shell, 1).await;
        shows(shell, 1, world.killed_at()).await;
    }
    (a, b, map)
}

#[tokio::test]
async fn a_gated_map_with_no_character_on_asks_zkillboard_for_nothing_and_says_so() {
    let gated = Gated::new().await;
    let world = &gated.world;
    world.publish(1);
    let a = gated.reader("a", Duration::ZERO, ARR).await;
    let map = create_gated(&a).await;

    let [by_a] = world.run(200 * SECOND, [&a]).await;

    assert_eq!(by_a, NOBODY_ASKED);
    assert_eq!(feed(&a).await, KillFeedState::Paused);
    assert!(!a.get_kills().feed.danger);

    // With kills off, that is what matters.
    a.set_kills(KillsChoice::Off).await.unwrap();
    assert_eq!(feed(&a).await, KillFeedState::Off);
    a.set_kills(KillsChoice::Show).await.unwrap();
    assert_eq!(feed(&a).await, KillFeedState::Paused);

    // Alone on it, it reads as soon as a character is on.
    switch_on(&a, ARR, &map).await;
    let checks = gated.checks();
    let [by_a] = world.run(20 * SECOND, [&a]).await;
    assert_eq!(by_a[0], None, "the pointer");
    shows(&a, 1, world.killed_at()).await;

    // Only the switch counts, not whether the character still passes.
    gated.sso.set_affiliation(ARR, OTHER_CORP, None);
    world.publish(2);
    world.run(20 * SECOND, [&a]).await;
    shows(&a, 2, world.killed_at()).await;
    assert_eq!(gated.checks(), checks, "no fresh check");
    a.shutdown().await;
}

#[tokio::test]
async fn it_gets_nothing_read_for_another_map_until_a_character_is_on_then_all_at_once() {
    let gated = Gated::new().await;
    let world = &gated.world;
    let a = gated.reader("a", Duration::ZERO, ARR).await;
    let map = create_gated(&a).await;
    // Alone on this one, it reads for it.
    create(&a, "Alone").await;
    world.publish(1);
    world.run(20 * SECOND, [&a]).await;
    shows(&a, 1, world.killed_at()).await;

    a.set_active_map(map.clone()).await.unwrap();
    let mut newest = world.publish(2);
    let [by_a] = world.run(20 * SECOND, [&a]).await;
    assert!(by_a.contains(&Some(newest)), "it reads on");
    assert_eq!(a.get_kills().systems, []);
    assert_eq!(feed(&a).await, KillFeedState::Paused);

    // Before anything more is read.
    switch_on(&a, ARR, &map).await;
    shows(&a, 2, world.killed_at()).await;
    let [by_a] = world.run(20 * SECOND, [&a]).await;
    assert!(by_a.iter().all(|n| *n == Some(newest + 1)), "{by_a:?}");
    let latest_at = Some(world.killed_at());
    assert_eq!(feed(&a).await, KillFeedState::Reading { latest_at });

    // Off again, it keeps what it has until that is too old.
    switch_off(&a, ARR, &map).await;
    eventually("a push of paused", || async {
        let pushed = a.sink().last::<Kills>()?;
        (pushed.feed.state == KillFeedState::Paused).then_some(())
    })
    .await;
    newest = world.publish(3);
    let [by_a] = world.run(20 * SECOND, [&a]).await;
    assert!(by_a.contains(&Some(newest)), "it reads on");
    shows(&a, 2, world.killed_at()).await;
    a.age_kills_at(world.started + 180 * MINUTE);
    eventually("no kills", || async {
        a.sink().last::<Kills>()?.systems.is_empty().then_some(())
    })
    .await;
    a.shutdown().await;
}

#[tokio::test]
async fn a_member_with_no_character_on_gets_none_from_the_others_until_one_is() {
    let gated = Gated::new().await;
    let world = &gated.world;
    let (a, b, map) = a_reads_for_b(&gated).await;

    switch_off(&b, BEE, &map).await;
    world.publish(2);
    let [by_a, by_b] = world.run(4 * MINUTE, [&a, &b]).await;
    assert!(!by_a.is_empty());
    assert_eq!(by_b, NOBODY_ASKED);
    shows(&a, 2, world.killed_at()).await;
    shows(&b, 1, world.killed_at()).await;
    assert_eq!(feed(&b).await, KillFeedState::Paused);

    // Before the reader has seen that a character is on, and after.
    switch_on(&b, BEE, &map).await;
    shows(&b, 2, world.killed_at()).await;
    let latest_at = Some(world.killed_at());
    let from_a = KillFeedState::FromAnotherMember { latest_at };
    assert_eq!(feed(&b).await, from_a);
    let [_, by_b] = world.run(20 * SECOND, [&a, &b]).await;
    assert_eq!(by_b, NOBODY_ASKED);
    assert_eq!(feed(&b).await, from_a);
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn what_was_read_since_taking_over_isnt_read_again_for_a_map_that_is_back() {
    let gated = Gated::new().await;
    let world = &gated.world;
    // A and B are both in an open map too, and B takes over in both.
    let (a, b, map) = a_reads_for_b(&gated).await;
    let open = create(&a, "Chain").await;
    join(&b, invite(&a, &open).await, &open, 1).await;
    world.run(20 * SECOND, [&a, &b]).await;
    a.shutdown().await;
    world.run(3 * MINUTE, [&b]).await;
    b.set_active_map(map.clone()).await.unwrap();

    switch_off(&b, BEE, &map).await;
    let newest = world.publish(2);
    let [by_b] = world.run(20 * SECOND, [&b]).await;
    assert!(by_b.contains(&Some(newest)));
    shows(&b, 1, world.killed_at()).await;
    switch_on(&b, BEE, &map).await;
    shows(&b, 2, world.killed_at()).await;
    let [by_b] = world.run(3 * MINUTE, [&b]).await;

    assert!(by_b.iter().all(|n| *n == Some(newest + 1)), "{by_b:?}");
    b.shutdown().await;
}

#[tokio::test]
async fn switching_a_character_on_is_like_starting_up_whatever_was_heard_before() {
    // With and without the reader noticing that no character was on.
    for off in [SECOND, Duration::ZERO] {
        let gated = Gated::new().await;
        let world = &gated.world;
        let (a, b, map) = a_reads_for_b(&gated).await;
        world.run(SECOND, [&a, &b]).await;
        a.shutdown().await;
        connected(&b, 0).await;
        let latest_at = Some(world.killed_at());
        assert_eq!(
            feed(&b).await,
            KillFeedState::FromAnotherMember { latest_at }
        );

        switch_off(&b, BEE, &map).await;
        world.run(off, [&b]).await;
        switch_on(&b, BEE, &map).await;
        let on_at = world.now();
        let next = world.publish(2);
        let [by_b] = world.run(120 * SECOND, [&b]).await;

        // What A sent before says nothing about now.
        let waiting = KillFeedState::NoNews {
            since: None,
            reads_at: (on_at + 120 * SECOND).into(),
        };
        assert_eq!(feed(&b).await, waiting);
        assert_eq!(by_b, NOBODY_ASKED);
        let [by_b] = world.run(5 * SECOND, [&b]).await;
        assert_eq!(by_b[..2], [Some(next - 1), Some(next)]);
        shows(&b, 2, world.killed_at()).await;
        b.shutdown().await;
    }
}

#[tokio::test]
async fn it_warns_of_kills_only_while_a_character_is_switched_on() {
    let gated = Gated::new().await;
    let world = &gated.world;
    let a = gated.reader("a", Duration::ZERO, ARR).await;
    let map = create_gated(&a).await;
    let there = FakeCharacter::in_space(J150625);
    gated.sso.set_character(ARR, there);
    a.poll_characters_at(world.now()).await;
    switch_on(&a, ARR, &map).await;
    world.publish(1);
    world.run(20 * SECOND, [&a]).await;
    let warnings = async |count| {
        eventually(&format!("{count} warnings"), || async {
            (a.sink().last::<Kills>()?.warnings.len() == count).then_some(())
        })
        .await;
    };
    warnings(1).await;

    // It still holds the kill, and Arr is still there.
    switch_off(&a, ARR, &map).await;
    warnings(0).await;
    assert_eq!(a.get_kills().systems[0].count, 1);
    switch_on(&a, ARR, &map).await;
    warnings(1).await;
    a.shutdown().await;
}

#[tokio::test]
async fn kills_follow_the_signed_homes_before_the_document_does() {
    const JITA: u32 = 30_000_142;
    let gated = Gated::new().await;
    let world = &gated.world;
    let a = gated.reader("a", Duration::ZERO, ARR).await;
    let map = create_gated(&a).await;
    switch_on(&a, ARR, &map).await;
    world.publish(1);
    world.run(20 * SECOND, [&a]).await;
    shows(&a, 1, world.killed_at()).await;

    // J150625 isn't connected to anything, so it is there only as a home.
    a.sign_homes_fixture(&map, vec![JITA]).await;
    eventually("no kills", || async {
        a.sink().last::<Kills>()?.systems.is_empty().then_some(())
    })
    .await;
    a.sign_homes_fixture(&map, vec![JITA, J150625]).await;
    shows(&a, 1, world.killed_at()).await;
    a.shutdown().await;
}
