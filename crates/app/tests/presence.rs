//! Own characters on the map (#47): the `presence` topic, built from ESI
//! polling, and the selected system following a character's jumps.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use polarized_app::topic::{
    self, CharacterId, FollowedCharacter, Notice, PresenceEntry, UiMapId, UtcMillis,
};
use polarized_app::{Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};

const ARR: u64 = 2112625428;
const BEE: u64 = 2112625429;
const JITA: u32 = 30000142;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

const SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n";

/// A push: when it arrived, its event name and the event.
type Push = (Instant, &'static str, Box<dyn Any + Send>);

/// Records every push, in order, with when it arrived.
#[derive(Default)]
struct Recorder(Mutex<Vec<Push>>);

impl Sink for Recorder {
    fn emit<E: UiEvent>(&self, event: &E) {
        self.0
            .lock()
            .unwrap()
            .push((Instant::now(), E::NAME, Box::new(event.clone())));
    }
}

impl Recorder {
    fn timed<E: UiEvent>(&self) -> Vec<(Instant, E)> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, name, _)| *name == E::NAME)
            .map(|(at, _, value)| (*at, value.downcast_ref::<E>().unwrap().clone()))
            .collect()
    }

    fn all<E: UiEvent>(&self) -> Vec<E> {
        self.timed().into_iter().map(|(_, e)| e).collect()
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

    /// Logs a character in, flying in space in `system`.
    async fn log_in(&self, shell: &Shell<Recorder>, id: u64, name: &str, system: u32) {
        self.sso.set_character(id, FakeCharacter::in_space(system));
        self.sso.will_log_in(id, name);
        shell.login_character().await.unwrap();
    }

    fn jump(&self, id: u64, to: u32) {
        self.sso.update_character(id, |p| p.solar_system_id = to);
    }
}

fn millis(at: SystemTime) -> UtcMillis {
    UtcMillis(at.duration_since(UNIX_EPOCH).unwrap().as_millis() as i64)
}

/// A shell with an active map "Home" whose homes are J123555 and J105443.
async fn with_map(setup: &Setup, dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = setup.open(dir).await;
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.add_home(id.clone(), J105443).await.unwrap();
    (shell, id)
}

#[tokio::test]
async fn an_online_switched_on_character_is_present_with_its_system_and_ship() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    let start = SystemTime::now();

    shell.poll_characters_at(start).await;

    let presence = shell.get_presence();
    assert_eq!(presence.map_id, Some(map_id));
    assert_eq!(
        presence.characters,
        vec![PresenceEntry {
            character_id: CharacterId(ARR),
            name: "Arr Glarks".into(),
            ours: true,
            online: true,
            system_id: Some(J123555),
            system_name: Some("J123555".into()),
            ship_type_name: Some("Heron".into()),
            ship_name: Some("Scout".into()),
            location_hidden: false,
            ship_hidden: false,
            last_heard_at: millis(start),
            stale: false,
        }]
    );
    shell.shutdown().await;
}

async fn selected(shell: &Shell<Recorder>) -> Option<u32> {
    shell
        .get_active_map_view()
        .await
        .unwrap()
        .map
        .unwrap()
        .selected
}

/// Pastes a scan as Ctrl+V does, with the UI's selection, and returns the
/// notice it gave.
async fn paste(shell: &Shell<Recorder>, map_id: &UiMapId, system: Option<u32>) -> Notice {
    shell
        .paste_scan(map_id.clone(), system, SCAN.into())
        .await
        .unwrap();
    shell.sink().last::<Notice>().unwrap()
}

fn accepted_into(notice: &Notice) -> Option<u32> {
    match notice {
        Notice::PasteAccepted { system_id, .. } => Some(*system_id),
        _ => None,
    }
}

#[tokio::test]
async fn after_a_jump_the_character_and_the_selection_are_in_the_new_system() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;
    assert_eq!(selected(&shell).await, Some(J123555));

    setup.jump(ARR, J105443);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;

    assert_eq!(shell.get_presence().characters[0].system_id, Some(J105443));
    let selection = selected(&shell).await;
    assert_eq!(selection, Some(J105443));
    let notice = paste(&shell, &map_id, selection).await;
    assert_eq!(accepted_into(&notice), Some(J105443), "{notice:?}");
    shell.shutdown().await;
}

#[tokio::test]
async fn a_system_picked_by_hand_stays_selected_until_the_next_jump() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;
    setup.jump(ARR, J105443);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;

    shell
        .select_system(map_id.clone(), Some(J123555))
        .await
        .unwrap();
    shell
        .poll_characters_at(start + Duration::from_secs(10))
        .await;
    assert_eq!(selected(&shell).await, Some(J123555));
    let notice = paste(&shell, &map_id, Some(J123555)).await;
    assert_eq!(accepted_into(&notice), Some(J123555));

    // Out to k-space: the jump is mapped, and takes the selection back.
    setup.jump(ARR, JITA);
    shell
        .poll_characters_at(start + Duration::from_secs(15))
        .await;
    assert_eq!(selected(&shell).await, Some(JITA));
    shell.shutdown().await;
}

#[tokio::test]
async fn a_cleared_selection_takes_no_pastes_until_the_next_jump() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;

    shell.select_system(map_id.clone(), None).await.unwrap();

    assert_eq!(selected(&shell).await, None);
    let notice = paste(&shell, &map_id, None).await;
    assert_eq!(
        notice,
        Notice::PasteIgnored {
            reason: "select a system first".into()
        }
    );

    setup.jump(ARR, J105443);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;
    let notice = paste(&shell, &map_id, None).await;
    assert_eq!(accepted_into(&notice), Some(J105443), "{notice:?}");
    shell.shutdown().await;
}

#[tokio::test]
async fn with_no_character_available_a_paste_asks_for_a_system() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    setup.sso.update_character(ARR, |p| p.online = false);
    shell.poll_characters_at(SystemTime::now()).await;

    let notice = paste(&shell, &map_id, None).await;

    assert_eq!(
        notice,
        Notice::PasteIgnored {
            reason: "select a system first".into()
        }
    );
    assert!(!shell.get_presence().characters[0].online);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_character_in_a_system_off_the_map_is_present_but_selects_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", JITA).await;

    shell.poll_characters_at(SystemTime::now()).await;

    assert_eq!(shell.get_presence().characters[0].system_id, Some(JITA));
    assert_eq!(selected(&shell).await, None);
    let notice = paste(&shell, &map_id, None).await;
    assert!(
        matches!(&notice, Notice::PasteIgnored { reason } if reason.contains("isn't on the map")),
        "{notice:?}"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_paste_is_refused_while_the_followed_characters_system_is_off_the_view() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    // Jita stays in the map's document, hidden.
    shell.pin_system(map_id.clone(), JITA).await.unwrap();
    shell.unpin_system(map_id.clone(), JITA).await.unwrap();
    setup.log_in(&shell, ARR, "Arr Glarks", JITA).await;
    shell.poll_characters_at(SystemTime::now()).await;
    assert_eq!(selected(&shell).await, None);

    let notice = paste(&shell, &map_id, None).await;

    assert!(
        matches!(&notice, Notice::PasteIgnored { reason } if reason.contains("isn't on the map")),
        "{notice:?}"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_character_switched_off_is_absent_and_doesnt_move_the_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    shell
        .set_character_switch(CharacterId(ARR), map_id.clone(), false)
        .await
        .unwrap();
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;
    assert_eq!(shell.get_presence().characters, vec![]);
    assert_eq!(selected(&shell).await, None);

    shell
        .select_system(map_id.clone(), Some(J123555))
        .await
        .unwrap();
    setup.jump(ARR, J105443);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;

    assert_eq!(shell.get_presence().characters, vec![]);
    assert_eq!(selected(&shell).await, Some(J123555));
    shell.shutdown().await;
}

#[tokio::test]
async fn with_two_characters_the_selection_follows_the_last_to_jump() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, _) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", JITA).await;
    setup.log_in(&shell, BEE, "Bee", JITA).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;

    setup.jump(BEE, J123555);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;
    assert_eq!(selected(&shell).await, Some(J123555));

    setup.jump(ARR, J105443);
    shell
        .poll_characters_at(start + Duration::from_secs(10))
        .await;
    assert_eq!(selected(&shell).await, Some(J105443));
    let names: Vec<_> = shell
        .get_presence()
        .characters
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(names, ["Arr Glarks", "Bee"]);
    shell.shutdown().await;
}

#[tokio::test]
async fn presence_is_pushed_only_on_change_and_at_most_once_a_second() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, _) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    let start = SystemTime::now();

    // A burst of changes: the first poll, then three ship renames.
    shell.poll_characters_at(start).await;
    for (i, name) in ["One", "Two", "Three"].into_iter().enumerate() {
        setup
            .sso
            .update_character(ARR, |p| p.ship_name = name.into());
        let at = start + Duration::from_secs(30 * (i as u64 + 1));
        shell.poll_characters_at(at).await;
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;

    let pushes = shell.sink().timed::<topic::Presence>();
    assert!(pushes.len() <= 2, "{} pushes", pushes.len());
    for pair in pushes.windows(2) {
        let gap = pair[1].0 - pair[0].0;
        assert!(gap >= Duration::from_millis(950), "pushed {gap:?} apart");
    }
    assert_eq!(pushes.last().unwrap().1, shell.get_presence());
    assert_eq!(
        shell.get_presence().characters[0].ship_name.as_deref(),
        Some("Three")
    );

    // Nothing changes: no pushes.
    let before = pushes.len();
    for s in [91, 92, 95] {
        shell
            .poll_characters_at(start + Duration::from_secs(s))
            .await;
    }
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(shell.sink().all::<topic::Presence>().len(), before);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_character_sitting_still_is_never_pushed_again() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, _) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let before = shell.sink().all::<topic::Presence>().len();

    for s in [30, 61, 125, 200] {
        shell
            .poll_characters_at(start + Duration::from_secs(s))
            .await;
    }
    tokio::time::sleep(Duration::from_millis(1100)).await;

    assert_eq!(shell.sink().all::<topic::Presence>().len(), before);
    let entry = &shell.get_presence().characters[0];
    assert_eq!(entry.last_heard_at, millis(start));
    assert!(!entry.stale);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_own_character_goes_stale_when_polling_it_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, _) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;
    assert!(!shell.get_presence().characters[0].stale);

    setup.sso.fail_next(ARR, 503, None);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;
    assert!(shell.get_presence().characters[0].stale);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert!(shell.sink().last::<topic::Presence>().unwrap().characters[0].stale);

    // Polled again after the retry: fresh again.
    shell
        .poll_characters_at(start + Duration::from_secs(65))
        .await;
    assert!(!shell.get_presence().characters[0].stale);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_own_character_that_is_offline_is_stale() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, _) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    setup.sso.update_character(ARR, |p| p.online = false);

    shell.poll_characters_at(SystemTime::now()).await;

    assert!(shell.get_presence().characters[0].stale);
    shell.shutdown().await;
}

async fn followed(shell: &Shell<Recorder>) -> Option<FollowedCharacter> {
    shell
        .get_active_map_view()
        .await
        .unwrap()
        .map
        .unwrap()
        .followed
}

fn arr_in(system: u32) -> Option<FollowedCharacter> {
    Some(FollowedCharacter {
        system,
        name: "Arr Glarks".into(),
    })
}

#[tokio::test]
async fn the_view_names_the_followed_character_and_its_system() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, _) = with_map(&setup, tmp.path()).await;
    assert_eq!(followed(&shell).await, None, "no character yet");
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    setup.log_in(&shell, BEE, "Bee", JITA).await;
    let start = SystemTime::now();

    shell.poll_characters_at(start).await;
    assert_eq!(followed(&shell).await, arr_in(J123555));

    // Bee, in Jita (not shown), jumps onto the map: the last to jump.
    setup.jump(BEE, J105443);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;
    assert_eq!(
        followed(&shell).await,
        Some(FollowedCharacter {
            system: J105443,
            name: "Bee".into()
        })
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_system_picked_by_hand_leaves_the_followed_character_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    shell.poll_characters_at(SystemTime::now()).await;

    shell
        .select_system(map_id.clone(), Some(J105443))
        .await
        .unwrap();

    assert_eq!(selected(&shell).await, Some(J105443));
    assert_eq!(followed(&shell).await, arr_in(J123555));
    shell.shutdown().await;
}

#[tokio::test]
async fn a_followed_character_in_a_system_not_shown_is_not_in_the_view() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, _) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", JITA).await;

    shell.poll_characters_at(SystemTime::now()).await;

    assert_eq!(followed(&shell).await, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_followed_character_going_offline_hands_over_to_the_next() {
    let tmp = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map_id) = with_map(&setup, tmp.path()).await;
    setup.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    setup.log_in(&shell, BEE, "Bee", JITA).await;
    let start = SystemTime::now();
    shell.poll_characters_at(start).await;
    setup.jump(BEE, J105443);
    shell
        .poll_characters_at(start + Duration::from_secs(5))
        .await;

    setup.sso.update_character(BEE, |p| p.online = false);
    // Whether a character is online is polled once a minute.
    shell
        .poll_characters_at(start + Duration::from_secs(65))
        .await;
    assert_eq!(followed(&shell).await, arr_in(J123555));

    shell
        .set_character_switch(CharacterId(ARR), map_id, false)
        .await
        .unwrap();
    assert_eq!(followed(&shell).await, None, "no one left to follow");
    shell.shutdown().await;
}
