//! Auto-mapping (#46): a logged-in character's jumps, polled from a fake
//! ESI, land in every map it is switched on for, and the per-map switches on
//! the `characters` topic.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use polarized_app::topic::{self, CharacterId, MapId, MapSwitch, Notice};
use polarized_app::{ErrorKind, Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{FakePilot, FakeSso, MemoryKeychain};

const ARR: u64 = 2112625428;
const JITA: u32 = 30000142;
/// A gate neighbour of Jita.
const PERIMETER: u32 = 30000144;
const J123555: u32 = 31000709;

/// Records every push, in order.
#[derive(Default)]
struct Recorder(Mutex<Vec<(&'static str, Box<dyn Any + Send>)>>);

impl Sink for Recorder {
    fn emit<E: UiEvent>(&self, event: &E) {
        self.0
            .lock()
            .unwrap()
            .push((E::NAME, Box::new(event.clone())));
    }
}

impl Recorder {
    fn all<E: UiEvent>(&self) -> Vec<E> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| *name == E::NAME)
            .map(|(_, value)| value.downcast_ref::<E>().unwrap().clone())
            .collect()
    }

    fn last<E: UiEvent>(&self) -> Option<E> {
        self.all::<E>().pop()
    }
}

struct Setup {
    sso: FakeSso,
    keychain: Arc<MemoryKeychain>,
}

impl Setup {
    async fn new() -> Self {
        Self {
            sso: FakeSso::start().await,
            keychain: Arc::new(MemoryKeychain::default()),
        }
    }

    async fn open(&self, dir: &Path) -> Shell<Recorder> {
        let login = Login {
            config: self.sso.config(),
            esi: self.sso.esi_config(),
            keychain: self.keychain.clone(),
            browser: Arc::new(self.sso.browser()),
        };
        Shell::open(dir, Recorder::default(), login).await.unwrap()
    }

    /// Logs Arr in, flying in space in `system`.
    async fn log_in_arr(&self, shell: &Shell<Recorder>, system: u32) {
        self.sso.set_pilot(ARR, FakePilot::in_space(system));
        self.sso.will_log_in(ARR, "Arr Glarks");
        shell.login_character().await.unwrap();
    }
}

/// The connections on `map_id`, as `(low, high)` system pairs.
async fn connections(shell: &Shell<Recorder>, map_id: &MapId) -> Vec<(u32, u32)> {
    shell.set_active_map(map_id.clone()).await.unwrap();
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    view.connections.iter().map(|c| (c.a, c.b)).collect()
}

fn switches(shell: &Shell<Recorder>, id: u64) -> Vec<MapSwitch> {
    shell
        .get_characters()
        .characters
        .into_iter()
        .find(|c| c.character_id == CharacterId(id))
        .unwrap()
        .switches
}

fn linked_warnings(shell: &Shell<Recorder>) -> usize {
    shell
        .sink()
        .all::<Notice>()
        .iter()
        .filter(|n| matches!(n, Notice::MapsLinked { .. }))
        .count()
}

#[tokio::test]
async fn a_jump_into_a_wormhole_lands_in_every_map_the_character_is_switched_on_for() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let corp = shell.create_map("Corp".into()).await.unwrap();
    let other = shell.create_map("Other".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    shell
        .set_character_switch(CharacterId(ARR), other.clone(), false)
        .await
        .unwrap();
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;

    setup.sso.update_pilot(ARR, |p| p.solar_system_id = J123555);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;

    assert_eq!(connections(&shell, &home).await, vec![(JITA, J123555)]);
    assert_eq!(connections(&shell, &corp).await, vec![(JITA, J123555)]);
    assert_eq!(connections(&shell, &other).await, vec![]);

    // Back through the same hole: still one connection.
    setup.sso.update_pilot(ARR, |p| p.solar_system_id = JITA);
    shell
        .poll_characters_at(start + Duration::from_secs(10))
        .await;
    assert_eq!(connections(&shell, &home).await, vec![(JITA, J123555)]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_gate_jump_adds_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;

    setup
        .sso
        .update_pilot(ARR, |p| p.solar_system_id = PERIMETER);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;

    assert_eq!(connections(&shell, &home).await, vec![]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_switch_turned_off_stops_auto_mapping_and_stays_off_after_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    assert_eq!(
        switches(&shell, ARR),
        vec![MapSwitch {
            map_id: home.clone(),
            on: true
        }],
        "on by default in a map created here"
    );

    shell
        .set_character_switch(CharacterId(ARR), home.clone(), false)
        .await
        .unwrap();
    let off = vec![MapSwitch {
        map_id: home.clone(),
        on: false,
    }];
    let pushed = shell.sink().last::<topic::Characters>().unwrap();
    assert_eq!(pushed.characters[0].switches, off);
    shell.shutdown().await;
    drop(shell);

    let shell = setup.open(tmp.path()).await;
    assert_eq!(switches(&shell, ARR), off);
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;
    setup.sso.update_pilot(ARR, |p| p.solar_system_id = J123555);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;
    assert_eq!(connections(&shell, &home).await, vec![]);
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_a_character_on_in_a_second_map_warns_once_and_only_once() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    shell
        .set_character_switch(CharacterId(ARR), home.clone(), false)
        .await
        .unwrap();
    let corp = shell.create_map("Corp".into()).await.unwrap();
    assert_eq!(linked_warnings(&shell), 0, "on in one map only");

    shell
        .set_character_switch(CharacterId(ARR), home.clone(), true)
        .await
        .unwrap();
    assert_eq!(linked_warnings(&shell), 1);
    let Some(Notice::MapsLinked { character, maps }) = shell.sink().last::<Notice>() else {
        panic!("no warning");
    };
    assert_eq!(character, "Arr Glarks");
    assert_eq!(maps, vec!["Corp".to_string(), "Home".to_string()]);

    shell
        .set_character_switch(CharacterId(ARR), corp.clone(), false)
        .await
        .unwrap();
    shell
        .set_character_switch(CharacterId(ARR), corp.clone(), true)
        .await
        .unwrap();
    assert_eq!(linked_warnings(&shell), 1);
    shell.shutdown().await;
    drop(shell);

    let shell = setup.open(tmp.path()).await;
    shell
        .set_character_switch(CharacterId(ARR), corp.clone(), false)
        .await
        .unwrap();
    shell
        .set_character_switch(CharacterId(ARR), corp, true)
        .await
        .unwrap();
    assert_eq!(linked_warnings(&shell), 0, "not again after a restart");
    shell.shutdown().await;
}

#[tokio::test]
async fn a_second_map_created_with_a_character_on_in_the_first_warns() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;
    assert_eq!(linked_warnings(&shell), 0);

    shell.create_map("Corp".into()).await.unwrap();

    assert_eq!(linked_warnings(&shell), 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn switching_an_unknown_character_or_map_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    setup.log_in_arr(&shell, JITA).await;

    let err = shell
        .set_character_switch(CharacterId(9), home, false)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnknownCharacter);
    let err = shell
        .set_character_switch(CharacterId(ARR), MapId::from("00".repeat(16)), false)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::UnknownMap);
    shell.shutdown().await;
}

#[tokio::test]
async fn going_offline_shows_on_the_characters_topic() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(tmp.path()).await;
    setup.log_in_arr(&shell, JITA).await;
    setup.sso.update_pilot(ARR, |p| p.online = false);

    shell.poll_characters_at(SystemTime::now()).await;

    let pushed = shell.sink().last::<topic::Characters>().unwrap();
    assert_eq!(pushed.characters[0].status, topic::CharacterStatus::Offline);
    shell.shutdown().await;
}
