//! Where a character is shown while its jump is held, on each map: here, and
//! by the map's other members (section 6 of #541). S and rule numbers are
//! those of #541.

use std::time::{Duration, SystemTime};

use crate::common::kill_world::KillWorld;
use crate::common::timeline::Timeline;
use crate::common::{
    Recorder, eventually, invite, log_in, offline_login, open_on_network, switch_on,
};
use polarized_app::topic::{
    ActiveMapView, CharacterId, EolStage, Kills, MapView, PolicyIds, Presence, PresenceEntry,
    UiMapId,
};
use polarized_app::{OpenOptions, Shell};
use polarized_esi::fake::FakeCharacter;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112625429;
const CORP: u32 = 109299958;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;
/// The only J-space system a character can respawn in.
const THERA: u32 = 31000005;
const JITA: u32 = 30000142;
const AMARR: u32 = 30002187;
/// Jita IV - Moon 4 - Caldari Navy Assembly Plant.
const JITA_STATION: u64 = 60003760;
/// Thera XII - The Sanctuary Institute of Paleocybernetics.
const THERA_STATION: u64 = 60015148;
const CAPSULE: u32 = 670;

/// What the active map shows.
async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

/// The systems `view` draws, and its connections as `(low, high)` pairs.
fn drawn(view: &MapView) -> (Vec<u32>, Vec<(u32, u32)>) {
    let systems = view.systems.iter().map(|s| s.id).collect();
    let connections = view.connections.iter().map(|c| (c.a, c.b)).collect();
    (systems, connections)
}

/// The system `view` has selected, and the one its followed character is in.
fn followed(view: &MapView) -> (Option<u32>, Option<u32>) {
    (view.selected, view.followed.as_ref().map(|f| f.system))
}

/// Arr on the active map's `presence`.
fn arr(presence: &Presence) -> Option<&PresenceEntry> {
    presence.characters.iter().find(|c| c.character_id.0 == ARR)
}

/// The system Arr is shown in on the active map.
fn arr_is_in(shell: &Shell<Recorder>) -> Option<u32> {
    arr(&shell.get_presence())?.system_id
}

/// Waits until `shell` was pushed that Arr is in `system`.
async fn arr_shows_in(shell: &Shell<Recorder>, system: u32) {
    eventually(&format!("Arr to show in {system}"), || async {
        let pushed = shell.sink().last::<Presence>()?;
        (arr(&pushed)?.system_id == Some(system)).then_some(())
    })
    .await;
}

/// The timeline, and a network with a second member.
struct Setup {
    time: Timeline,
    world: KillWorld,
}

impl Setup {
    async fn new() -> Self {
        Self {
            time: Timeline::new().await,
            world: KillWorld::new().await,
        }
    }

    /// An installation with the map "Home", whose home is J123555, where Arr
    /// is by ESI and by its log, at 5 s.
    async fn arr_at_home(&self) -> (Shell<Recorder>, UiMapId) {
        let time = &self.time;
        let shell = time.open_with(self.world.options()).await;
        let home = shell.create_map("Home".into()).await.unwrap();
        shell.add_home(home.clone(), J123555).await.unwrap();
        time.start_log(ARR);
        time.log(ARR, "J123555");
        time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
        time.run_to(&shell, 5).await;
        arr_shows_in(&shell, J123555).await;
        (shell, home)
    }

    /// Another member of `map`, which `shell` invites, once it sees Arr at
    /// home.
    async fn peer(&self, shell: &Shell<Recorder>, map: &UiMapId) -> Shell<Recorder> {
        let network = &self.world.network;
        let peer = open_on_network(&self.world.dir("peer"), network, offline_login()).await;
        peer.join_map(invite(shell, map).await).await.unwrap();
        arr_shows_in(&peer, J123555).await;
        peer
    }
}

/// S78 (M1). Arr is shown in a system it has left: X12, which is accepted,
/// as a jump that may be a respawn isn't on the map to follow it to.
#[tokio::test]
async fn nothing_moves_while_a_jump_is_held_and_then_all_of_it_arrives_at_once() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    let peer = setup.peer(&shell, &home).await;
    shell.sink().clear();

    time.log(ARR, "Jita");
    // Something else about Arr changes, for the peer to hear.
    time.sso
        .update_character(ARR, |arr| arr.ship_name = "Held up".into());
    time.run_to(&shell, 12).await;

    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), (vec![J123555], vec![]));
    assert_eq!(followed(&shown), (Some(J123555), Some(J123555)));
    assert_eq!(arr_is_in(&shell), Some(J123555));
    eventually("the peer to hear of Arr's ship", || async {
        let ship = arr(&peer.get_presence())?.ship_name.clone()?;
        (ship == "Held up").then_some(())
    })
    .await;
    assert_eq!(arr_is_in(&peer), Some(J123555));

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 18).await;
    arr_shows_in(&shell, JITA).await;
    arr_shows_in(&peer, JITA).await;
    assert_eq!(followed(&view(&shell).await), (Some(JITA), Some(JITA)));

    // Every view that was pushed is all from before, or all from after.
    eventually("a view with the connection", || async {
        let pushed = shell.sink().last::<ActiveMapView>()?.map?;
        (!pushed.connections.is_empty()).then_some(())
    })
    .await;
    for pushed in shell.sink().all::<ActiveMapView>() {
        let pushed = pushed.map.unwrap();
        let expected = if pushed.connections.is_empty() {
            ((vec![J123555], vec![]), (Some(J123555), Some(J123555)))
        } else {
            let both = (vec![JITA, J123555], vec![(JITA, J123555)]);
            (both, (Some(JITA), Some(JITA)))
        };
        assert_eq!((drawn(&pushed), followed(&pushed)), expected);
    }
    shell.shutdown().await;
    peer.shutdown().await;
}

/// S78 (M1): Arr's marker comes with its new system, although `presence` was
/// pushed just before for another reason and would have to wait.
#[tokio::test]
async fn a_character_is_shown_in_its_new_system_as_soon_as_its_jump_settles() {
    let time = Timeline::new().await;
    let options = OpenOptions {
        presence_interval: Duration::from_secs(3600),
        ..OpenOptions::default()
    };
    let shell = time.open_with(options).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(home, J123555).await.unwrap();
    eventually("a push, which begins the interval", || async {
        shell.sink().last::<Presence>()
    })
    .await;
    time.start_log(ARR);
    time.log(ARR, "J123555");
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.run_to(&shell, 5).await;
    time.log(ARR, "Jita");
    time.run_to(&shell, 12).await;
    assert_eq!(shell.sink().all::<Presence>().len(), 1);

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 18).await;
    arr_shows_in(&shell, JITA).await;
    shell.shutdown().await;
}

/// S79 (M1): a pod death or a clone jump.
#[tokio::test]
async fn a_character_leaves_the_map_once_its_held_jump_was_a_respawn() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    let peer = setup.peer(&shell, &home).await;

    time.log(ARR, "Jita");
    time.run_to(&shell, 12).await;
    assert_eq!(arr_is_in(&shell), Some(J123555));

    time.sso.update_character(ARR, |arr| {
        arr.solar_system_id = JITA;
        arr.station_id = Some(JITA_STATION);
        arr.ship_type_id = CAPSULE;
    });
    time.run_to(&shell, 24).await;
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), (vec![J123555], vec![]));
    assert_eq!(followed(&shown), (None, None));
    arr_shows_in(&shell, JITA).await;
    arr_shows_in(&peer, JITA).await;
    shell.shutdown().await;
    peer.shutdown().await;
}

/// S80 (M2).
#[tokio::test]
async fn a_character_moves_at_once_if_its_held_jump_leads_to_a_system_on_the_map() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    shell.pin_system(home, JITA).await.unwrap();

    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;

    let shown = view(&shell).await;
    assert_eq!(shown.connections, vec![], "still held");
    assert_eq!(followed(&shown), (Some(JITA), Some(JITA)));
    arr_shows_in(&shell, JITA).await;
    shell.shutdown().await;
}

/// S81 (M2). Only the map changes: nothing more is read of Arr.
#[tokio::test]
async fn a_character_moves_when_a_peer_puts_the_system_its_held_jump_leads_to_on_the_map() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    let peer = setup.peer(&shell, &home).await;
    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;
    assert_eq!(arr_is_in(&shell), Some(J123555));
    shell.sink().clear();

    peer.pin_system(home, JITA).await.unwrap();

    arr_shows_in(&shell, JITA).await;
    arr_shows_in(&peer, JITA).await;
    let shown = eventually("a view with Jita", || async {
        let pushed = shell.sink().last::<ActiveMapView>()?.map?;
        pushed
            .systems
            .iter()
            .any(|s| s.id == JITA)
            .then_some(pushed)
    })
    .await;
    assert_eq!(shown.connections, vec![], "still held");
    assert_eq!(followed(&shown), (Some(JITA), Some(JITA)));
    shell.shutdown().await;
    peer.shutdown().await;
}

/// M2 on a gated map, whose signed homes change without its document (ADR
/// 0018). A home is only on the map once the document has it too.
#[tokio::test]
async fn a_character_moves_when_the_system_its_held_jump_leads_to_becomes_a_gated_maps_home() {
    let setup = Setup::new().await;
    let time = &setup.time;
    time.sso.set_affiliation(ARR, CORP, None);
    let shell = time.open_with(setup.world.options()).await;
    let policy = PolicyIds {
        corp_ids: vec![CORP],
        alliance_ids: vec![],
    };
    let map = shell.create_gated_map("Ops".into(), policy).await.unwrap();
    shell.add_home(map.clone(), J123555).await.unwrap();
    // The document knows Jita, though nothing shows it.
    shell.pin_system(map.clone(), JITA).await.unwrap();
    shell.unpin_system(map.clone(), JITA).await.unwrap();
    time.start_log(ARR);
    time.log(ARR, "J123555");
    (time.sso).set_character(ARR, FakeCharacter::in_space(J123555));
    log_in(&shell, &time.sso, ARR, "Arr Glarks").await;
    switch_on(&shell, ARR, &map).await;
    time.run_to(&shell, 5).await;
    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;
    arr_shows_in(&shell, J123555).await;

    (shell.sign_homes_fixture(&map, vec![J123555, JITA, AMARR])).await;

    arr_shows_in(&shell, JITA).await;
    assert_eq!(followed(&view(&shell).await), (Some(JITA), Some(JITA)));

    // Another held jump, to a home that the document hasn't got yet.
    time.run_to(&shell, 11).await;
    time.log(ARR, "Amarr");
    time.run_to(&shell, 12).await;
    let shown = view(&shell).await;
    assert!(!shown.systems.iter().any(|s| s.id == AMARR));
    assert_eq!(followed(&shown), (Some(JITA), Some(JITA)));
    shell.shutdown().await;
}

/// S82 (M3, J5).
#[tokio::test]
async fn a_shared_character_has_moved_on_one_map_and_waits_on_the_other() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    let peer = setup.peer(&shell, &home).await;
    let corp = shell.create_map("Corp".into()).await.unwrap();
    shell.pin_system(corp.clone(), JITA).await.unwrap();
    shell.confirm_shared_characters().await.unwrap();
    switch_on(&shell, ARR, &corp).await;
    let both = [&home, &corp];

    time.log(ARR, "Jita");
    time.sso
        .update_character(ARR, |arr| arr.ship_name = "Held up".into());
    time.run_to(&shell, 12).await;
    for (map, system) in both.into_iter().zip([J123555, JITA]) {
        shell.set_active_map(map.clone()).await.unwrap();
        assert_eq!(arr_is_in(&shell), Some(system));
        let shown = view(&shell).await;
        assert_eq!(shown.connections, vec![]);
        assert_eq!(followed(&shown), (Some(system), Some(system)));
    }
    // The other members of each map see what it shows, whichever is active.
    eventually("the peer to hear of Arr's ship", || async {
        let ship = arr(&peer.get_presence())?.ship_name.clone()?;
        (ship == "Held up").then_some(())
    })
    .await;
    assert_eq!(arr_is_in(&peer), Some(J123555));

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 18).await;
    arr_shows_in(&peer, JITA).await;
    for map in both {
        shell.set_active_map(map.clone()).await.unwrap();
        assert_eq!(arr_is_in(&shell), Some(JITA));
        let shown = view(&shell).await;
        assert_eq!(drawn(&shown).1, vec![(JITA, J123555)]);
        assert_eq!(followed(&shown), (Some(JITA), Some(JITA)));
    }
    shell.shutdown().await;
    peer.shutdown().await;
}

/// S83 (M1).
#[tokio::test]
async fn kill_warnings_count_from_the_old_system_while_a_jump_is_held() {
    let setup = Setup::new().await;
    let (time, world) = (&setup.time, &setup.world);
    let (shell, home) = setup.arr_at_home().await;
    shell.connect(home, J123555, J105443).await.unwrap();
    let warned = |jumps: u32| {
        let shell = &shell;
        eventually("the kill warning", move || async move {
            let pushed = shell.sink().last::<Kills>()?;
            let [warning] = pushed.warnings.as_slice() else {
                return None;
            };
            let from = (warning.system_id, warning.character.as_str());
            (from == (J105443, "Arr Glarks") && warning.jumps == jumps).then_some(())
        })
    };

    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;
    let number = world
        .zkillboard
        .publish(world.kill(1, J105443, Duration::ZERO));
    world.read_past(&shell, number).await;
    warned(1).await;

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 12).await;
    warned(2).await;
    shell.shutdown().await;
}

/// S91 (M4): by when a change was read, not by when it settled.
#[tokio::test]
async fn a_settled_jump_takes_the_selection_from_nobody_who_jumped_since() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, _) = setup.arr_at_home().await;
    time.start_log(BEE);
    time.log(BEE, "J123555");
    time.log_in(&shell, BEE, "Bee", J123555).await;
    time.run_to(&shell, 10).await;

    time.log(ARR, "Jita");
    time.run_to(&shell, 11).await;
    let name = view(&shell).await.followed.unwrap().name;
    assert_eq!(name, "Arr Glarks", "from when it is held");

    time.log(BEE, "J105443");
    time.run_to(&shell, 12).await;
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 18).await;

    let shown = view(&shell).await;
    let mapped = drawn(&shown).1;
    assert_eq!(mapped, vec![(JITA, J123555), (J105443, J123555)]);
    assert_eq!(followed(&shown), (Some(J105443), Some(J105443)));
    assert_eq!(shown.followed.unwrap().name, "Bee");
    shell.shutdown().await;
}

/// M5.
#[tokio::test]
async fn a_system_clicked_during_the_hold_stays_selected_and_one_clicked_before_does_not() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    shell.pin_system(home.clone(), J105443).await.unwrap();

    for (from, to, name) in [(J123555, JITA, "Jita"), (JITA, AMARR, "Amarr")] {
        let clicked = Some(J105443);
        shell.select_system(home.clone(), clicked).await.unwrap();
        time.log(ARR, name);
        time.run_to(&shell, time.secs() + 6).await;
        assert_eq!(view(&shell).await.selected, Some(from), "clicked before");

        let clicks = to == AMARR;
        if clicks {
            shell.select_system(home.clone(), clicked).await.unwrap();
        }
        time.sso
            .update_character(ARR, |arr| arr.solar_system_id = to);
        time.run_to(&shell, time.secs() + 6).await;
        let shown = view(&shell).await;
        assert!(shown.systems.iter().any(|s| s.id == to), "settled");
        let selected = if clicks { clicked } else { Some(to) };
        assert_eq!(followed(&shown), (selected, Some(to)));
    }
    shell.shutdown().await;
}

/// J2: a new file moves the character at once, and settles nothing.
#[tokio::test]
async fn a_new_log_moves_a_character_whose_jump_is_held() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    shell.pin_system(home, J105443).await.unwrap();
    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;
    assert_eq!(arr_is_in(&shell), Some(J123555));

    time.start_log(ARR);
    time.log(ARR, "J105443");
    time.run_to(&shell, 10).await;

    assert_eq!(arr_is_in(&shell), Some(J105443));
    let shown = view(&shell).await;
    assert_eq!(followed(&shown), (Some(J105443), Some(J105443)));
    assert_eq!(shown.connections, vec![]);
    shell.shutdown().await;
}

/// Its jump source goes with it, so nothing settles the jump any more.
#[tokio::test]
async fn logging_a_character_out_and_in_again_forgets_its_held_jump() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, _) = setup.arr_at_home().await;
    time.log(ARR, "Jita");
    time.run_to(&shell, 6).await;
    assert_eq!(arr_is_in(&shell), Some(J123555));

    shell.logout_character(CharacterId(ARR)).await.unwrap();
    time.run_to(&shell, 7).await;
    time.log_in(&shell, ARR, "Arr Glarks", JITA).await;
    time.run_to(&shell, 12).await;

    assert_eq!(arr_is_in(&shell), Some(JITA));
    shell.shutdown().await;
}

/// M1 where the character itself would give the new system a card (#607).
/// Another character there does, which moves this one but doesn't settle its
/// jump (D6 of #745).
#[tokio::test]
async fn a_held_jump_to_thera_shows_nothing_there_until_it_settles_or_another_character_does() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    let peer = setup.peer(&shell, &home).await;

    time.log(ARR, "Thera");
    time.run_to(&shell, 6).await;
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), (vec![J123555], vec![]));
    assert_eq!(followed(&shown), (Some(J123555), Some(J123555)));

    time.start_log(BEE);
    time.log(BEE, "Thera");
    time.log_in(&shell, BEE, "Bee", THERA).await;
    time.run_to(&shell, 12).await;
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), (vec![THERA, J123555], vec![]), "Bee's");
    assert_eq!(followed(&shown), (Some(THERA), Some(THERA)));
    assert_eq!(arr_is_in(&shell), Some(THERA));

    time.sso.update_character(ARR, |arr| {
        arr.solar_system_id = THERA;
        arr.station_id = Some(THERA_STATION);
        arr.ship_type_id = CAPSULE;
    });
    time.run_to(&shell, 24).await;
    arr_shows_in(&peer, THERA).await;
    let shown = view(&shell).await;
    assert_eq!(drawn(&shown), (vec![THERA, J123555], vec![]), "a respawn");
    assert_eq!(followed(&shown), (Some(THERA), Some(THERA)));
    shell.shutdown().await;
    peer.shutdown().await;
}

/// D27 of #745: whether the old hole is dead goes by when the jump was, not by
/// when it is settled and written.
#[tokio::test]
async fn a_held_jump_goes_through_a_hole_that_dies_during_the_hold() {
    let setup = Setup::new().await;
    let time = &setup.time;
    let (shell, home) = setup.arr_at_home().await;
    shell.connect(home.clone(), J123555, JITA).await.unwrap();
    let hole = view(&shell).await.connections[0].clone();
    shell
        .report_eol(home, hole.id.clone(), EolStage::Eol4h)
        .await
        .unwrap();
    let reported = view(&shell).await.connections[0].clone();
    let expires_at = reported.estimate.as_ref().unwrap().expires_at.0;
    let since_start = |at: SystemTime| at.duration_since(time.at(0)).unwrap().as_secs();
    let expiry = SystemTime::UNIX_EPOCH + Duration::from_millis(expires_at.try_into().unwrap());

    // Arr jumps a second or two before the hole dies.
    time.skip_to(since_start(expiry) - 5);
    time.run_to(&shell, since_start(expiry) - 1).await;
    time.log(ARR, "Jita");
    time.run_to(&shell, since_start(expiry) + 5).await;
    let held = shell.get_presence();
    assert_eq!(arr(&held).unwrap().system_id, Some(JITA));
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, since_start(expiry) + 40).await;

    assert_eq!(view(&shell).await.connections, vec![reported]);

    // Jumping back is after its death.
    time.log(ARR, "J123555");
    time.run_to(&shell, time.secs() + 5).await;
    let new = view(&shell).await.connections[0].clone();
    assert_eq!(new.id, hole.id);
    assert!(i64::from(new.first_seen.0) > expires_at);
    assert_eq!(new.reported.eol, None);
    shell.shutdown().await;
}
