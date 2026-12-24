//! Recent kills on the active map (spec #382 §2–3, §7, §11): what the
//! installation reads from zKillboard's feed, and the `kills` topic made of
//! it. Whole shells against a fake zKillboard, whose request log is what
//! the installation asked for.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use common::{Recorder, eventually, offline_login};
use polarized_app::topic::{
    ActiveMapView, ConnectionPick, Isk, KillFeedState, KillLine, KillmailId, Kills, LeadsTo,
    RemovalChoice, ScanGroup, SignatureGroup, SystemKills, UiMapId, UtcMillis,
};
use polarized_app::{OpenOptions, Shell};
use polarized_eve_scout::fake::{FakeEntry, FakeEveScout};
use polarized_zkillboard::fake::{FIRST_NUMBER, FakeKill, FakeZkillboard};

/// J150625, a C4.
const J150625: u32 = 31_001_827;
/// J105443, a C1.
const J105443: u32 = 31_000_007;
const JITA: u32 = 30_000_142;
const AMARR: u32 = 30_002_187;
const DODIXIE: u32 = 30_002_659;
const THERA: u32 = 31_000_005;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

/// The time now, in whole seconds as zKillboard gives times.
fn now() -> SystemTime {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

/// One installation, offline, that reads a fake zKillboard.
struct Setup {
    zkillboard: FakeZkillboard,
    eve_scout: FakeEveScout,
    shell: Shell<Recorder>,
    /// The time the next read is made at.
    at: SystemTime,
    dir: tempfile::TempDir,
}

impl Setup {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let zkillboard = FakeZkillboard::start().await;
        let eve_scout = FakeEveScout::start().await;
        let options = OpenOptions {
            zkillboard: Some(zkillboard.config()),
            eve_scout: eve_scout.config(),
            // Long enough that what a test does at once is combined.
            combine_window: Duration::from_millis(300),
            ..OpenOptions::default()
        };
        let login = offline_login();
        let shell = Shell::open_with(dir.path(), Recorder::default(), login, options)
            .await
            .unwrap();
        Self {
            zkillboard,
            eve_scout,
            shell,
            at: now(),
            dir,
        }
    }

    /// A map named `name` with `home`, the active one.
    async fn map(&self, name: &str, home: u32) -> UiMapId {
        let map = self.shell.create_map(name.into()).await.unwrap();
        self.shell.add_home(map.clone(), home).await.unwrap();
        map
    }

    /// Publishes a kill in `system` this long ago, uploaded just now.
    fn publish(&self, id: u64, system: u32, ago: Duration) -> UtcMillis {
        let mut kill = FakeKill::new(id, system, self.at);
        kill.killed_at = self.at - ago;
        self.zkillboard.publish(kill.clone());
        UtcMillis::from(kill.killed_at)
    }

    /// Reads, a second at a time, until the file after `newest` turned out
    /// not to be there yet.
    async fn read_past(&mut self, newest: u64) {
        for _ in 0..120 {
            self.shell.read_kills_at(self.at).await;
            self.at += Duration::from_secs(1);
            if self.asked_for().last() == Some(&(newest + 1)) {
                return;
            }
        }
        panic!("gave up reading: {:?}", self.asked_for());
    }

    /// The numbers asked for so far, in order.
    fn asked_for(&self) -> Vec<u64> {
        let requests = self.zkillboard.requests();
        requests.iter().filter_map(|r| r.number()).collect()
    }

    /// Waits until the last push of the `kills` topic shows exactly
    /// `expected`: each system with its number of kills and the latest one's
    /// time.
    async fn shows(&self, expected: &[(u32, u32, UtcMillis)]) {
        let brief = |kills: Kills| -> Vec<(u32, u32, UtcMillis)> {
            let systems = kills.systems.iter();
            systems
                .map(|s| (s.system_id, s.count, s.latest_at))
                .collect()
        };
        eventually(&format!("{expected:?}"), || async {
            let pushed = self.shell.sink().last::<Kills>()?;
            (brief(pushed) == expected).then_some(())
        })
        .await;
        assert_eq!(brief(self.shell.get_kills()), expected);
    }

    /// Reads what was published, up to `newest`, and gives the kills listed
    /// for `system`, the only one on the map.
    async fn listed(&mut self, system: u32, newest: u64) -> SystemKills {
        self.read_past(newest).await;
        let mut kills = self.shell.get_kills();
        assert_eq!(kills.systems.len(), 1, "{kills:?}");
        let found = kills.systems.remove(0);
        assert_eq!(found.system_id, system);
        found
    }
}

/// The ID of the connection between `a` and `b` with no founding signature.
fn bare(a: u32, b: u32) -> String {
    format!("{}:{}", a.min(b), a.max(b))
}

/// Every file under `dir` but the lock, with what it holds.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.append(&mut files(&path));
        } else {
            found.insert(path.clone(), std::fs::read(path).unwrap());
        }
    }
    found
}

#[tokio::test]
async fn a_system_on_the_map_shows_its_number_of_kills_and_when_the_latest_was() {
    let mut setup = Setup::new().await;
    let map = setup.map("Home", J150625).await;
    // The latest one is published first, and an old one arrives late.
    let latest = setup.publish(1, J150625, 5 * MINUTE);
    setup.publish(2, J150625, 170 * MINUTE);
    setup.publish(3, JITA, MINUTE);

    setup.read_past(FIRST_NUMBER + 3).await;

    setup.shows(&[(J150625, 2, latest)]).await;
    assert_eq!(setup.shell.get_kills().map_id, Some(map));
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn every_system_the_map_view_draws_shows_its_kills() {
    let mut setup = Setup::new().await;
    let map = setup.map("Home", J150625).await;
    let shell = &setup.shell;
    shell.pin_system(map.clone(), JITA).await.unwrap();
    shell.pin_system(map.clone(), DODIXIE).await.unwrap();
    // Amarr's only connection has collapsed.
    shell.connect(map.clone(), J150625, AMARR).await.unwrap();
    let collapsed = bare(J150625, AMARR);
    shell.mark_collapsed(map.clone(), collapsed).await.unwrap();
    // Thera is on the map only through EVE-Scout.
    let entry = FakeEntry::new(1, J150625, setup.at);
    setup.eve_scout.list(&[entry], setup.at);
    shell.poll_eve_scout_at(setup.at).await;

    let [home, pin, collapsed, imported] = [J150625, JITA, AMARR, THERA]
        .map(|system| (system, 1, setup.publish(u64::from(system), system, MINUTE)));
    // Not on the map.
    setup.publish(1, J105443, MINUTE);
    setup.read_past(FIRST_NUMBER + 5).await;

    setup.shows(&[pin, collapsed, imported, home]).await;
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn a_system_that_comes_onto_the_map_or_back_shows_the_kills_from_before() {
    let mut setup = Setup::new().await;
    let map = setup.map("Home", J150625).await;
    let at_j105443 = setup.publish(1, J105443, HOUR);
    let at_amarr = setup.publish(2, AMARR, 20 * MINUTE);
    setup.read_past(FIRST_NUMBER + 2).await;
    setup.shows(&[]).await;
    let shell = &setup.shell;

    // Added.
    shell.connect(map.clone(), J150625, AMARR).await.unwrap();
    setup.shows(&[(AMARR, 1, at_amarr)]).await;

    // An unknown system shows none until it is identified.
    let sig = || "ABC-123".to_owned();
    let (group, wormhole) = (ScanGroup::Signature, SignatureGroup::Wormhole);
    shell
        .add_signature(map.clone(), J150625, sig(), group, wormhole, None)
        .await
        .unwrap();
    setup.shows(&[(AMARR, 1, at_amarr)]).await;
    let named = shell
        .lead_to(map.clone(), J150625, sig(), J105443, ConnectionPick::Decide)
        .await
        .unwrap();
    assert_eq!(named, LeadsTo::Done);
    let both = [(AMARR, 1, at_amarr), (J105443, 1, at_j105443)];
    setup.shows(&both).await;

    // Removed, and back.
    let connection = bare(J150625, AMARR);
    shell
        .preview_connection_removal(map.clone(), connection, None)
        .await
        .unwrap();
    let choice = RemovalChoice::Remove;
    shell.confirm_removal(map.clone(), choice).await.unwrap();
    setup.shows(&[(J105443, 1, at_j105443)]).await;
    shell.connect(map.clone(), J150625, AMARR).await.unwrap();
    setup.shows(&both).await;
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn a_kill_is_shown_for_three_hours_from_its_own_time_however_late_it_came() {
    let mut setup = Setup::new().await;
    setup.map("Home", J150625).await;
    let start = setup.at;
    let late = setup.publish(1, J150625, 2 * HOUR);
    setup.read_past(FIRST_NUMBER + 1).await;
    setup.shows(&[(J150625, 1, late)]).await;

    setup.shell.age_kills_at(start + HOUR);
    assert_eq!(setup.shell.get_kills().systems.len(), 1);
    setup.shell.sink().clear();
    setup
        .shell
        .age_kills_at(start + HOUR + Duration::from_secs(1));

    // Time alone pushes the topic, as something left it.
    let pushed = eventually("the push", || async { setup.shell.sink().last::<Kills>() }).await;
    assert_eq!(pushed.systems, []);
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn one_read_serves_every_map_and_those_created_later() {
    let mut setup = Setup::new().await;
    let first = setup.map("First", J150625).await;
    setup.map("Second", J150625).await;
    let killed_at = setup.publish(1, J150625, HOUR);
    setup.read_past(FIRST_NUMBER + 1).await;
    setup.shows(&[(J150625, 1, killed_at)]).await;
    setup.shell.set_active_map(first.clone()).await.unwrap();
    setup.shows(&[(J150625, 1, killed_at)]).await;
    assert_eq!(setup.shell.get_kills().map_id, Some(first));

    setup.map("Third", J150625).await;
    setup.shows(&[(J150625, 1, killed_at)]).await;

    let asked_for = setup.asked_for();
    let reads = asked_for.iter().filter(|n| **n == FIRST_NUMBER + 1).count();
    assert_eq!(
        reads,
        1 + 1,
        "looking for the 3-hour mark, then reading: {asked_for:?}"
    );
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn with_no_maps_nothing_is_read() {
    let mut setup = Setup::new().await;
    for _ in 0..10 {
        setup.shell.read_kills_at(setup.at).await;
        setup.at += Duration::from_secs(1);
    }
    assert_eq!(setup.zkillboard.requests(), []);
    let nothing = Kills {
        map_id: None,
        feed: KillFeedState::NoMap.into(),
        systems: Vec::new(),
        warnings: vec![],
    };
    assert_eq!(setup.shell.get_kills(), nothing);

    let map = setup.map("Home", J150625).await;
    setup.shell.read_kills_at(setup.at).await;
    let asked = setup.zkillboard.requests().len();
    assert_eq!(asked, 1);

    setup.shell.leave_map(map).await.unwrap();
    setup.at += MINUTE;
    setup.shell.read_kills_at(setup.at).await;
    assert_eq!(setup.zkillboard.requests().len(), asked);
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn kills_change_nothing_on_disk_and_never_push_the_map_view() {
    let mut setup = Setup::new().await;
    setup.map("Home", J150625).await;
    // The view with the home on it.
    let shell = &setup.shell;
    eventually("the view", || async {
        let view = shell.sink().last::<ActiveMapView>()?.map?;
        (view.systems.len() == 1).then_some(())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let before = files(setup.dir.path());
    setup.shell.sink().clear();

    let killed_at = setup.publish(1, J150625, MINUTE);
    setup.read_past(FIRST_NUMBER + 1).await;
    setup.shows(&[(J150625, 1, killed_at)]).await;
    tokio::time::sleep(Duration::from_millis(400)).await;

    assert_eq!(files(setup.dir.path()), before);
    assert_eq!(setup.shell.sink().all::<ActiveMapView>(), []);
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn the_topic_is_pushed_only_when_it_changes_and_a_burst_is_combined() {
    let mut setup = Setup::new().await;
    let map = setup.map("Home", J150625).await;
    // The latest kill of all, elsewhere, which the Network menu shows.
    let latest_at = Some(setup.publish(1, JITA, Duration::ZERO));
    setup.read_past(FIRST_NUMBER + 1).await;
    eventually("the map's first pushes", || async {
        let kills = setup.shell.sink().last::<Kills>()?;
        let reading = KillFeedState::Reading { latest_at }.into();
        (kills.map_id == Some(map.clone()) && kills.feed == reading).then_some(())
    })
    .await;
    setup.shell.sink().clear();

    // Older kills elsewhere aren't news.
    for id in 2..=5 {
        setup.publish(id, JITA, MINUTE);
    }
    setup.at += Duration::from_secs(10);
    setup.read_past(FIRST_NUMBER + 5).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(setup.shell.sink().all::<Kills>(), []);

    // The first is pushed at once, and the rest go together.
    for id in 11..=20 {
        setup.publish(id, J150625, MINUTE);
    }
    setup.at += Duration::from_secs(10);
    setup.read_past(FIRST_NUMBER + 15).await;
    let pushes = eventually("all ten", || async {
        let pushes = setup.shell.sink().all::<Kills>();
        (pushes.last()?.systems[0].count == 10).then_some(pushes)
    })
    .await;
    assert!(pushes.len() < 10, "{pushes:?}");
    assert_eq!(pushes[0].systems.len(), 1);
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn a_systems_newest_ten_kills_are_listed_the_latest_first() {
    let mut setup = Setup::new().await;
    setup.map("Home", J150625).await;
    // Published in another order than they happened: 14 kills, 10 minutes
    // apart, the odd ones first.
    for id in (1..=14).step_by(2).chain((2..=14).step_by(2)) {
        setup.publish(id, J150625, id as u32 * 10 * MINUTE);
    }

    let found = setup.listed(J150625, FIRST_NUMBER + 14).await;

    assert_eq!(found.count, 14);
    let ids: Vec<u64> = found.newest.iter().map(|k| k.killmail_id.0).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn a_listed_kill_says_what_died_what_it_was_worth_and_when() {
    let mut setup = Setup::new().await;
    setup.map("Home", J150625).await;
    let (at, minutes) = (setup.at, |n: u32| n * MINUTE);
    // It arrived two hours late.
    let mut rifter = FakeKill::new(130_000_001, J150625, at);
    rifter.killed_at = at - minutes(120);
    rifter.total_value = Some(406_987.95);
    let mut astrahus = FakeKill::new(130_000_002, J150625, at);
    astrahus.killed_at = at - minutes(30);
    astrahus.ship_type = 35832;
    // More than 32 bits hold.
    astrahus.total_value = Some(5_250_000_000.0);
    let mut tractor = FakeKill::new(130_000_003, J150625, at);
    tractor.killed_at = at - minutes(20);
    tractor.ship_type = 33475;
    tractor.npc = Some(true);
    tractor.total_value = None;
    // Tritanium, which nothing names as something that can die.
    let mut unknown = FakeKill::new(130_000_004, J150625, at);
    unknown.killed_at = at - minutes(10);
    unknown.ship_type = 34;
    for kill in [&rifter, &astrahus, &tractor, &unknown] {
        setup.zkillboard.publish(kill.clone());
    }

    let found = setup.listed(J150625, FIRST_NUMBER + 4).await;

    let line = |id, name: Option<&str>, npc_only, isk: Option<u64>, ago| KillLine {
        killmail_id: KillmailId(id),
        type_name: name.map(str::to_owned),
        npc_only,
        isk: isk.map(Isk),
        killed_at: UtcMillis::from(at - ago),
    };
    let expected = [
        line(130_000_004, None, false, Some(406_988), minutes(10)),
        line(
            130_000_003,
            Some("Mobile Tractor Unit"),
            true,
            None,
            minutes(20),
        ),
        line(
            130_000_002,
            Some("Astrahus"),
            false,
            Some(5_250_000_000),
            minutes(30),
        ),
        line(
            130_000_001,
            Some("Rifter"),
            false,
            Some(406_988),
            minutes(120),
        ),
    ];
    assert_eq!(found.newest, expected);
    setup.shell.shutdown().await;
}

#[tokio::test]
async fn a_kill_that_gets_too_old_leaves_the_list_too() {
    let mut setup = Setup::new().await;
    setup.map("Home", J150625).await;
    let start = setup.at;
    setup.publish(1, J150625, 2 * HOUR);
    setup.publish(2, J150625, HOUR);
    let found = setup.listed(J150625, FIRST_NUMBER + 2).await;
    assert_eq!(found.newest.len(), 2);

    setup.shell.age_kills_at(start + HOUR + MINUTE);

    let kills = setup.shell.get_kills();
    let ids: Vec<u64> = (kills.systems[0].newest.iter())
        .map(|k| k.killmail_id.0)
        .collect();
    assert_eq!(ids, [2]);
    setup.shell.shutdown().await;
}
