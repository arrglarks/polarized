//! Kill warnings (spec #382 §8–9): kills near this installation's online
//! characters on the active map, in the `kills` topic. Whole shells against
//! a fake zKillboard and a fake EVE, in a time of the test's own. The rules
//! for alerting are tested one by one in `kill_warnings.rs`; here only
//! dismissing shows them.

mod common;

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use common::{Recorder, eventually, sso_login};
use polarized_app::topic::{
    CharacterId, Installation, Isk, KillLine, KillWarning, KillmailId, Kills, KillsChoice,
    RemovalChoice, UiMapId,
};
use polarized_app::{ErrorKind, OpenOptions, Shell};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};
use polarized_zkillboard::fake::{FIRST_NUMBER, FakeKill, FakeZkillboard};

const ARR: u64 = 2112625428;
const BEE: u64 = 2112625429;

/// A C4, the home, then a chain of a C1, Amarr and Hek. Jita is a second
/// home that nothing leads to.
const J150625: u32 = 31_001_827;
const J105443: u32 = 31_000_007;
const AMARR: u32 = 30_002_187;
const HEK: u32 = 30_002_053;
/// A C2 that isn't on the map.
const J123555: u32 = 31_000_709;
const JITA: u32 = 30_000_142;
/// A stargate away from Jita, and not on the map.
const PERIMETER: u32 = 30_000_144;

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);

/// One installation, offline, that reads a fake zKillboard.
struct Setup {
    zkillboard: FakeZkillboard,
    sso: FakeSso,
    keychain: Arc<MemoryKeychain>,
    dir: tempfile::TempDir,
    now: Cell<SystemTime>,
    published: Cell<u64>,
}

impl Setup {
    async fn new() -> Self {
        let since_epoch = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        Self {
            zkillboard: FakeZkillboard::start().await,
            sso: FakeSso::start().await,
            keychain: Arc::new(MemoryKeychain::default()),
            dir: tempfile::tempdir().unwrap(),
            // In whole seconds, as zKillboard gives times.
            now: Cell::new(
                SystemTime::UNIX_EPOCH + Duration::from_secs(since_epoch.unwrap().as_secs()),
            ),
            published: Cell::new(0),
        }
    }

    async fn open(&self) -> Shell<Recorder> {
        let options = OpenOptions {
            zkillboard: Some(self.zkillboard.config()),
            combine_window: Duration::from_millis(1),
            ..OpenOptions::default()
        };
        let login = sso_login(&self.sso, self.keychain.clone());
        Shell::open_with(self.dir.path(), Recorder::default(), login, options)
            .await
            .unwrap()
    }

    /// An installation whose map is the chain, with Arr in J150625.
    async fn with_arr(&self) -> (Shell<Recorder>, UiMapId) {
        let shell = self.open().await;
        let map = chain(&shell, "Chain").await;
        self.log_in(&shell, ARR, "Arr", J150625).await;
        (shell, map)
    }

    /// Logs a character in, online in space in `system`.
    async fn log_in(&self, shell: &Shell<Recorder>, id: u64, name: &str, system: u32) {
        self.sso.set_character(id, FakeCharacter::in_space(system));
        self.sso.will_log_in(id, name);
        shell.login_character().await.unwrap();
        shell.poll_characters_at(self.now.get()).await;
    }

    /// Something about character `id` changes in the game, and is noticed
    /// within a minute.
    async fn change(
        &self,
        shell: &Shell<Recorder>,
        id: u64,
        change: impl FnOnce(&mut FakeCharacter),
    ) {
        self.sso.update_character(id, change);
        self.pass(shell, MINUTE);
        shell.poll_characters_at(self.now.get()).await;
    }

    async fn fly(&self, shell: &Shell<Recorder>, id: u64, system: u32) {
        self.change(shell, id, |c| c.solar_system_id = system).await;
    }

    /// `time` passes.
    fn pass(&self, shell: &Shell<Recorder>, time: Duration) {
        self.pass_to(shell, self.now.get() + time);
    }

    /// Time passes until it is `at`.
    fn pass_to(&self, shell: &Shell<Recorder>, at: SystemTime) {
        self.now.set(at);
        shell.age_kills_at(at);
    }

    /// Players killed a Rifter in `system` this long ago, and it is read
    /// now. Gives its ID.
    async fn kill(&self, shell: &Shell<Recorder>, system: u32, ago: Duration) -> u64 {
        self.kill_with(shell, system, ago, |_| {}).await
    }

    async fn kill_with(
        &self,
        shell: &Shell<Recorder>,
        system: u32,
        ago: Duration,
        change: impl FnOnce(&mut FakeKill),
    ) -> u64 {
        let id = self.published.get() + 1;
        self.published.set(id);
        let mut kill = FakeKill::new(id, system, self.now.get());
        kill.killed_at = self.now.get() - ago;
        change(&mut kill);
        let number = self.zkillboard.publish(kill);
        assert_eq!(number, FIRST_NUMBER + id);
        for _ in 0..120 {
            shell.read_kills_at(self.now.get()).await;
            let requests = self.zkillboard.requests();
            if requests.last().and_then(|r| r.number()) == Some(number + 1) {
                return id;
            }
            self.now.set(self.now.get() + SECOND);
        }
        panic!("gave up reading kill {id}");
    }
}

/// `shell` creates a map with the chain on it, the active one.
async fn chain(shell: &Shell<Recorder>, name: &str) -> UiMapId {
    let map = shell.create_map(name.into()).await.unwrap();
    for home in [J150625, JITA] {
        shell.add_home(map.clone(), home).await.unwrap();
    }
    for (a, b) in [(J150625, J105443), (J105443, AMARR), (AMARR, HEK)] {
        shell.connect(map.clone(), a, b).await.unwrap();
    }
    map
}

/// Waits until `shell`'s notices are exactly `expected`, in order: each
/// one's system, its jumps, from whom, and how many kills warn.
#[track_caller]
fn warns<'a>(
    shell: &'a Shell<Recorder>,
    expected: &'a [(u32, u32, &'a str, u32)],
) -> impl Future<Output = ()> + 'a {
    let brief = |kills: &Kills| -> Vec<(u32, u32, String, u32)> {
        let warnings = kills.warnings.iter();
        warnings
            .map(|w| (w.system_id, w.jumps, w.character.clone(), w.count))
            .collect()
    };
    let expected: Vec<_> = expected
        .iter()
        .map(|&(system, jumps, from, count)| (system, jumps, from.to_owned(), count))
        .collect();
    async move {
        eventually(&format!("{expected:?}"), || async {
            // What was pushed last is what a getter says now.
            let now = shell.get_kills();
            let pushed = shell.sink().last::<Kills>();
            (brief(&now) == expected && pushed.is_none_or(|p| brief(&p) == expected)).then_some(())
        })
        .await;
    }
}

const NOTHING: [(u32, u32, &str, u32); 0] = [];

#[tokio::test]
async fn a_kill_near_a_character_warns_and_says_all_the_notice_needs() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_arr().await;
    let id = setup
        .kill_with(&shell, J105443, 4 * MINUTE, |kill| {
            kill.total_value = Some(5_000_000.0);
        })
        .await;

    warns(&shell, &[(J105443, 1, "Arr", 1)]).await;

    let pushed = shell.sink().last::<Kills>().unwrap();
    let listed = &pushed.systems[0].newest[0];
    assert_eq!(
        pushed.warnings,
        [KillWarning {
            system_id: J105443,
            system_name: "J105443".into(),
            class: Some("C1".into()),
            jumps: 1,
            character: "Arr".into(),
            count: 1,
            latest: KillLine {
                killmail_id: KillmailId(id),
                type_name: Some("Rifter".into()),
                npc_only: false,
                isk: Some(Isk(5_000_000)),
                killed_at: listed.killed_at,
            },
        }]
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn only_young_kills_by_players_in_range_warn() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_arr().await;
    shell.set_warning_range(2).await.unwrap();
    let npc = |kill: &mut FakeKill| kill.npc = Some(true);
    setup.kill_with(&shell, J150625, MINUTE, npc).await;
    setup.kill(&shell, J105443, 16 * MINUTE).await;
    // Three jumps away, only by stargate, and not on the map.
    setup.kill(&shell, HEK, MINUTE).await;
    setup.kill(&shell, JITA, MINUTE).await;
    setup.kill(&shell, PERIMETER, MINUTE).await;
    warns(&shell, &NOTHING).await;

    // Late, but young enough. Without zKillboard's mark it isn't NPCs'.
    let unmarked = |kill: &mut FakeKill| kill.npc = None;
    setup.kill_with(&shell, AMARR, 14 * MINUTE, unmarked).await;
    warns(&shell, &[(AMARR, 2, "Arr", 1)]).await;
    let kills = shell.sink().all::<Kills>();
    let ever = kills.iter().flat_map(|k| &k.warnings);
    assert!(ever.into_iter().all(|w| w.system_id == AMARR));
    shell.shutdown().await;
}

#[tokio::test]
async fn a_notice_stays_current_with_the_nearest_character() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_arr().await;
    setup.kill(&shell, AMARR, Duration::ZERO).await;
    warns(&shell, &[(AMARR, 2, "Arr", 1)]).await;

    setup.fly(&shell, ARR, J105443).await;
    warns(&shell, &[(AMARR, 1, "Arr", 1)]).await;
    setup.kill(&shell, AMARR, Duration::ZERO).await;
    warns(&shell, &[(AMARR, 1, "Arr", 2)]).await;

    // Bee is docked, and nearer. Hek is further from Arr than from Bee.
    setup.log_in(&shell, BEE, "Bee", AMARR).await;
    setup
        .change(&shell, BEE, |c| c.station_id = Some(60_008_494))
        .await;
    warns(&shell, &[(AMARR, 0, "Bee", 2)]).await;
    setup.kill(&shell, HEK, MINUTE).await;
    warns(&shell, &[(AMARR, 0, "Bee", 2), (HEK, 1, "Bee", 1)]).await;
    setup.change(&shell, BEE, |c| c.online = false).await;
    warns(&shell, &[(AMARR, 1, "Arr", 2), (HEK, 2, "Arr", 1)]).await;
    // As near as each other, the first by name.
    setup.change(&shell, BEE, |c| c.online = true).await;
    setup.fly(&shell, ARR, AMARR).await;
    warns(&shell, &[(AMARR, 0, "Arr", 2), (HEK, 1, "Arr", 1)]).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn characters_offline_switched_off_or_elsewhere_get_no_warnings() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_arr().await;
    let switch = async |on| {
        let arr = CharacterId(ARR);
        let switched = shell.set_character_switch(arr, map.clone(), on).await;
        switched.unwrap();
    };
    setup.kill(&shell, J150625, Duration::ZERO).await;
    let warning = [(J150625, 0, "Arr", 1)];
    warns(&shell, &warning).await;

    setup.change(&shell, ARR, |c| c.online = false).await;
    warns(&shell, &NOTHING).await;
    setup.change(&shell, ARR, |c| c.online = true).await;
    warns(&shell, &warning).await;

    switch(false).await;
    warns(&shell, &NOTHING).await;
    switch(true).await;
    warns(&shell, &warning).await;

    // Where Arr is isn't on the map, though a kill there is just as near.
    setup.fly(&shell, ARR, PERIMETER).await;
    warns(&shell, &NOTHING).await;
    setup.kill(&shell, PERIMETER, Duration::ZERO).await;
    warns(&shell, &NOTHING).await;

    setup.fly(&shell, ARR, J150625).await;
    warns(&shell, &warning).await;
    shell.logout_character(CharacterId(ARR)).await.unwrap();
    warns(&shell, &NOTHING).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn a_new_or_collapsed_connection_changes_what_is_in_range() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_arr().await;
    setup.kill(&shell, JITA, Duration::ZERO).await;
    warns(&shell, &NOTHING).await;

    shell.connect(map.clone(), J105443, JITA).await.unwrap();
    warns(&shell, &[(JITA, 2, "Arr", 1)]).await;

    let connection = format!("{JITA}:{J105443}");
    shell.mark_collapsed(map, connection).await.unwrap();
    warns(&shell, &NOTHING).await;
    shell.shutdown().await;
}

/// Arr, in J150625 next to a kill there, jumps to `to` through a hole that
/// isn't on the map: the notice stays up all the way.
async fn jump_off_the_map(setup: &Setup, shell: &Shell<Recorder>, to: u32) {
    setup.kill(shell, J150625, Duration::ZERO).await;
    warns(shell, &[(J150625, 0, "Arr", 1)]).await;
    // A jump is only told from two sightings close together.
    shell.poll_characters_at(setup.now.get()).await;
    shell.sink().clear();

    // The jump is mapped as Arr is seen on the other side.
    setup.sso.update_character(ARR, |c| c.solar_system_id = to);
    setup.pass(shell, 5 * SECOND);
    shell.poll_characters_at(setup.now.get()).await;

    warns(shell, &[(J150625, 1, "Arr", 1)]).await;
    let pushed = shell.sink().all::<Kills>();
    assert!(pushed.iter().all(|k| k.warnings.len() == 1), "{pushed:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_jump_through_a_new_hole_keeps_the_notice_up_all_the_way() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_arr().await;
    jump_off_the_map(&setup, &shell, J123555).await;
    shell.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_jump_through_a_removed_hole_keeps_the_notice_up_all_the_way() {
    let setup = Setup::new().await;
    let (shell, map) = setup.with_arr().await;
    // What it led to goes with it.
    let hole = format!("{J105443}:{J150625}");
    shell
        .preview_connection_removal(map.clone(), hole, None)
        .await
        .unwrap();
    shell
        .confirm_removal(map, RemovalChoice::Remove)
        .await
        .unwrap();
    jump_off_the_map(&setup, &shell, J105443).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn only_the_active_map_warns() {
    let setup = Setup::new().await;
    let (shell, first) = setup.with_arr().await;
    setup.kill(&shell, J105443, Duration::ZERO).await;
    setup.kill(&shell, AMARR, Duration::ZERO).await;
    let both = [(J105443, 1, "Arr", 1), (AMARR, 2, "Arr", 1)];
    warns(&shell, &both).await;
    shell.dismiss_kill_warning(AMARR).unwrap();
    warns(&shell, &both[..1]).await;

    // Arr isn't switched on there: that would make it a shared character.
    let second = chain(&shell, "Second").await;
    warns(&shell, &NOTHING).await;
    assert_eq!(shell.get_kills().map_id, Some(second));
    setup.kill(&shell, J105443, Duration::ZERO).await;
    warns(&shell, &NOTHING).await;

    // Back, the dismissed one stays away.
    shell.set_active_map(first).await.unwrap();
    warns(&shell, &[(J105443, 1, "Arr", 2)]).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn a_notice_goes_when_its_newest_kill_is_over_15_minutes_old() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_arr().await;
    let first_ends = setup.now.get() + 5 * MINUTE;
    setup.kill(&shell, J105443, 10 * MINUTE).await;
    let second_ends = setup.now.get() + 15 * MINUTE;
    setup.kill(&shell, J105443, Duration::ZERO).await;
    warns(&shell, &[(J105443, 1, "Arr", 2)]).await;
    setup.pass_to(&shell, first_ends + SECOND);
    warns(&shell, &[(J105443, 1, "Arr", 1)]).await;

    // Nothing is pushed just because the time passes.
    shell.sink().clear();
    for before in (0..=9).rev() {
        setup.pass_to(&shell, second_ends - before * MINUTE);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(shell.sink().all::<Kills>(), []);
    warns(&shell, &[(J105443, 1, "Arr", 1)]).await;
    setup.pass(&shell, SECOND);
    let pushed = eventually("the push", || async { shell.sink().last::<Kills>() }).await;
    assert_eq!(pushed.warnings, []);
    assert_eq!(pushed.systems[0].count, 2, "the kills are still shown");
    shell.shutdown().await;
}

#[tokio::test]
async fn a_dismissed_system_warns_again_only_when_it_would_alert_again() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_arr().await;
    setup.kill(&shell, AMARR, Duration::ZERO).await;
    warns(&shell, &[(AMARR, 2, "Arr", 1)]).await;

    shell.dismiss_kill_warning(AMARR).unwrap();
    warns(&shell, &NOTHING).await;
    setup.kill(&shell, AMARR, Duration::ZERO).await;
    setup.fly(&shell, ARR, J105443).await;
    setup.pass(&shell, MINUTE);
    warns(&shell, &NOTHING).await;

    // Closer than when it alerted, a new kill does.
    setup.kill(&shell, AMARR, Duration::ZERO).await;
    warns(&shell, &[(AMARR, 1, "Arr", 3)]).await;

    // As far as then, one after 15 quiet minutes does.
    shell.dismiss_kill_warning(AMARR).unwrap();
    warns(&shell, &NOTHING).await;
    setup.pass(&shell, 15 * MINUTE);
    setup.kill(&shell, AMARR, Duration::ZERO).await;
    warns(&shell, &[(AMARR, 1, "Arr", 1)]).await;

    let refused = shell.dismiss_kill_warning(1).unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

#[tokio::test]
async fn switched_to_show_or_off_nothing_warns_until_warnings_are_on_again() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_arr().await;
    setup.kill(&shell, J105443, Duration::ZERO).await;
    setup.kill(&shell, AMARR, Duration::ZERO).await;
    warns(&shell, &[(J105443, 1, "Arr", 1), (AMARR, 2, "Arr", 1)]).await;
    shell.dismiss_kill_warning(J105443).unwrap();
    warns(&shell, &[(AMARR, 2, "Arr", 1)]).await;

    for choice in [KillsChoice::Off, KillsChoice::Show] {
        shell.set_kills(choice).await.unwrap();
        warns(&shell, &NOTHING).await;
    }
    // What came meanwhile is a first warning, and the rest as it was.
    setup.kill(&shell, J150625, Duration::ZERO).await;
    warns(&shell, &NOTHING).await;
    shell.set_kills(KillsChoice::ShowAndWarn).await.unwrap();
    warns(&shell, &[(J150625, 0, "Arr", 1), (AMARR, 2, "Arr", 1)]).await;
    shell.shutdown().await;
}

#[tokio::test]
async fn warnings_and_their_range_are_settings_that_survive_a_restart() {
    let setup = Setup::new().await;
    let (shell, _) = setup.with_arr().await;
    let settings = shell.get_installation().kills;
    assert_eq!(settings.choice, KillsChoice::ShowAndWarn);
    assert_eq!(settings.warning_range, 3);
    setup.kill(&shell, J150625, Duration::ZERO).await;
    setup.kill(&shell, J105443, Duration::ZERO).await;
    setup.kill(&shell, HEK, Duration::ZERO).await;
    let own = (J150625, 0, "Arr", 1);
    let near = (J105443, 1, "Arr", 1);
    warns(&shell, &[own, near, (HEK, 3, "Arr", 1)]).await;

    // At once, for kills that are already here too.
    shell.set_warning_range(0).await.unwrap();
    let pushed = shell.sink().last::<Installation>().unwrap();
    assert_eq!(pushed.kills.warning_range, 0);
    warns(&shell, &[own]).await;
    shell.set_warning_range(10).await.unwrap();
    warns(&shell, &[own, near, (HEK, 3, "Arr", 1)]).await;
    let refused = shell.set_warning_range(11).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    shell.set_warning_range(1).await.unwrap();
    warns(&shell, &[own, near]).await;
    shell.shutdown().await;
    drop(shell);

    // A restart may warn of a kill again.
    let shell = setup.open().await;
    assert_eq!(shell.get_installation().kills.warning_range, 1);
    shell.poll_characters_at(setup.now.get()).await;
    setup.kill(&shell, J150625, Duration::ZERO).await;
    warns(&shell, &[(J150625, 0, "Arr", 2), near]).await;

    shell.set_kills(KillsChoice::Show).await.unwrap();
    shell.shutdown().await;
    drop(shell);
    let shell = setup.open().await;
    let settings = shell.get_installation().kills;
    assert_eq!(settings.choice, KillsChoice::Show);
    assert_eq!(settings.warning_range, 1);
    shell.shutdown().await;
}
