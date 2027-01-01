//! Jumps read from the EVE client's Local chat logs land on the map, and the
//! character and the selected system follow. S and rule numbers are those of
//! #541.

use std::pin::pin;
use std::time::Duration;

use crate::common::timeline::Timeline;
use crate::common::{Recorder, switch_on};
use polarized_app::Shell;
use polarized_app::topic::{CharacterStatus, MapView, UiMapId};

const ARR: u64 = 2112625428;
const BEE: u64 = 2112625429;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;
const J214534: u32 = 31000100;
const JITA: u32 = 30000142;
/// Jita IV - Moon 4 - Caldari Navy Assembly Plant.
const JITA_STATION: u64 = 60003760;
const CAPSULE: u32 = 670;

/// What `map` shows, which becomes the active map.
async fn view(shell: &Shell<Recorder>, map: &UiMapId) -> MapView {
    shell.set_active_map(map.clone()).await.unwrap();
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

/// The connections on `map`, as `(low, high)` system pairs.
async fn connections(shell: &Shell<Recorder>, map: &UiMapId) -> Vec<(u32, u32)> {
    let connections = view(shell, map).await.connections;
    connections.iter().map(|c| (c.a, c.b)).collect()
}

/// Where Arr is shown.
fn arr_is_in(shell: &Shell<Recorder>) -> Option<u32> {
    shell.get_presence().characters[0].system_id
}

/// An installation with the map "Home", whose home is J123555, where Arr is
/// by ESI and by its log, at 5 s.
async fn arr_at_home(time: &Timeline) -> (Shell<Recorder>, UiMapId) {
    let shell = time.open().await;
    let home = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(home.clone(), J123555).await.unwrap();
    time.start_log(ARR);
    time.log(ARR, "J123555");
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.run_to(&shell, 5).await;
    assert_eq!(arr_is_in(&shell), Some(J123555));
    (shell, home)
}

/// S77: while ESI doesn't answer, which can take until the request times
/// out.
#[tokio::test]
async fn a_logged_jump_is_mapped_while_an_esi_request_hangs() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;

    time.sso.hang(ARR);
    let mut polling = pin!(shell.poll_characters_at(time.at(10)));
    tokio::select! {
        biased;
        () = time.sso.wait_until_hanging(ARR) => {}
        () = &mut polling => panic!("ESI didn't answer"),
    }
    // The poll goes no further meanwhile, not even to give up on ESI. So a
    // log read that waited for it would never end.
    time.log(ARR, "J105443");
    let reading = shell.read_logs_at(time.at(10));
    let read = tokio::time::timeout(Duration::from_secs(20), reading).await;
    read.expect("nothing waits for ESI");
    assert_eq!(connections(&shell, &home).await, vec![(J105443, J123555)]);
    assert_eq!(arr_is_in(&shell), Some(J105443));
    assert_eq!(view(&shell, &home).await.selected, Some(J105443));

    time.sso.answer_again(ARR);
    polling.await;
    assert_eq!(arr_is_in(&shell), Some(J105443), "ESI still said J123555");
    shell.shutdown().await;
}

/// J5: as with a jump that ESI sees.
#[tokio::test]
async fn a_logged_jump_lands_in_every_map_the_character_is_switched_on_for() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;
    let corp = shell.create_map("Corp".into()).await.unwrap();
    let other = shell.create_map("Other".into()).await.unwrap();
    shell.confirm_shared_characters().await.unwrap();
    switch_on(&shell, ARR, &corp).await;

    time.log(ARR, "J105443");
    time.run_to(&shell, 6).await;

    for map in [&home, &corp] {
        assert_eq!(connections(&shell, map).await, vec![(J105443, J123555)]);
    }
    assert_eq!(connections(&shell, &other).await, vec![]);
    shell.shutdown().await;
}

/// C1 through the shell: ESI follows some seconds later, and nothing is
/// mapped twice or moves back.
#[tokio::test]
async fn esi_seeing_a_logged_jump_later_changes_nothing() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;

    time.log(ARR, "J105443");
    time.run_to(&shell, 6).await;
    // Picked by hand after the jump: another jump would drop it.
    let picked = Some(J123555);
    shell.select_system(home.clone(), picked).await.unwrap();
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = J105443);
    time.run_to(&shell, 20).await;

    assert_eq!(connections(&shell, &home).await, vec![(J105443, J123555)]);
    assert_eq!(arr_is_in(&shell), Some(J105443));
    assert_eq!(view(&shell, &home).await.selected, picked);
    shell.shutdown().await;
}

/// S33: ESI's answer that a character is offline can be 60 s old.
#[tokio::test]
async fn a_character_esi_shows_offline_has_its_logged_jump_mapped() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    let home = shell.create_map("Home".into()).await.unwrap();
    // While ESI says that Arr is offline, it anchors no chain.
    shell.add_home(home.clone(), J123555).await.unwrap();
    time.start_log(ARR);
    time.log(ARR, "J123555");
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.sso.update_character(ARR, |arr| arr.online = false);
    time.run_to(&shell, 5).await;

    time.log(ARR, "J105443");
    time.run_to(&shell, 6).await;

    assert_eq!(connections(&shell, &home).await, vec![(J105443, J123555)]);
    assert!(!shell.get_presence().characters[0].online);
    shell.shutdown().await;
}

/// J6, M2: Arr has just logged in to EVE and jumped, which ESI doesn't know
/// yet. The selection follows it, over what was picked before, until ESI says
/// anew that it is offline.
#[tokio::test]
async fn the_selection_follows_a_logged_jump_of_a_character_esi_shows_offline() {
    let time = Timeline::new().await;
    let shell = time.open().await;
    let home = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(home.clone(), J123555).await.unwrap();
    time.start_log(ARR);
    time.log(ARR, "J123555");
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.sso.update_character(ARR, |arr| arr.online = false);
    time.run_to(&shell, 5).await;
    let shown = view(&shell, &home).await;
    assert_eq!((shown.selected, shown.followed), (None, None));
    let picked = Some(J123555);
    shell.select_system(home.clone(), picked).await.unwrap();

    time.log(ARR, "J105443");
    time.run_to(&shell, 6).await;
    let shown = view(&shell, &home).await;
    assert_eq!(shown.selected, Some(J105443));
    assert_eq!(shown.followed.unwrap().system, J105443);
    assert!(!shell.get_presence().characters[0].online, "as ESI says");

    // It was asked at 0 s, and has nothing new to say for 60 s.
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = J105443);
    time.run_to(&shell, 59).await;
    assert_eq!(view(&shell, &home).await.selected, Some(J105443));
    time.run_to(&shell, 60).await;
    let shown = view(&shell, &home).await;
    assert_eq!((shown.selected, shown.followed), (None, None));
    shell.shutdown().await;
}

/// J6: the log goes on while the character's login has expired. Renewing it
/// forgets only what ESI said (#61), so the next jump is mapped too.
#[tokio::test]
async fn an_expired_login_and_its_renewal_interrupt_no_logged_jumps() {
    let time = Timeline::new().await;
    // Every request for the character needs a new token.
    time.sso.set_access_token_lifetime(30);
    let (shell, home) = arr_at_home(&time).await;
    time.sso.revoke(ARR);
    time.run_to(&shell, 10).await;
    let status = shell.get_characters().characters[0].status;
    assert_eq!(status, CharacterStatus::TokenExpired);

    time.log(ARR, "J105443");
    time.run_to(&shell, 15).await;
    let first = (J105443, J123555);
    assert_eq!(connections(&shell, &home).await, vec![first]);

    time.log_in(&shell, ARR, "Arr Glarks", J105443).await;
    assert_eq!(shell.get_presence().characters, vec![], "not polled yet");
    time.log(ARR, "J214534");
    time.run_to(&shell, 16).await;
    let second = (J105443, J214534);
    assert_eq!(connections(&shell, &home).await, vec![second, first]);
    assert_eq!(arr_is_in(&shell), Some(J214534));
    shell.shutdown().await;
}

/// J2: Polarized starts while EVE runs. What the log says from before isn't
/// mapped, and the next jump starts where it ends.
#[tokio::test]
async fn jumps_from_before_polarized_started_are_not_mapped() {
    let time = Timeline::new().await;
    time.start_log(ARR);
    time.log(ARR, "J214534");
    time.log(ARR, "J123555");
    let shell = time.open().await;
    let home = shell.create_map("Home".into()).await.unwrap();
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.run_to(&shell, 5).await;
    assert_eq!(connections(&shell, &home).await, vec![]);

    time.log(ARR, "J105443");
    time.run_to(&shell, 6).await;
    assert_eq!(connections(&shell, &home).await, vec![(J105443, J123555)]);
    shell.shutdown().await;
}

/// S25 (J1): the computer slept while Arr jumped twice. On waking ESI
/// answers before the log is read, and is already at its end.
#[tokio::test]
async fn jumps_logged_during_a_sleep_are_mapped_in_order_whoever_answers_first() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;
    time.log(ARR, "J105443");
    time.skip_to(65);
    time.log(ARR, "J214534");
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = J214534);

    time.skip_to(3600);
    shell.poll_characters_at(time.now()).await;
    time.run_to(&shell, 3605).await;

    let (first, second) = ((J105443, J123555), (J105443, J214534));
    assert_eq!(connections(&shell, &home).await, vec![second, first]);
    assert_eq!(arr_is_in(&shell), Some(J214534));
    shell.shutdown().await;
}

/// S35 (H2, J5): held until ESI has seen Arr in Jita too. The selected
/// system followed the change when it was read, not when it settled (M5).
#[tokio::test]
async fn a_held_jump_is_mapped_in_every_map_once_esi_settles_it() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;
    let corp = shell.create_map("Corp".into()).await.unwrap();
    let other = shell.create_map("Other".into()).await.unwrap();
    shell.confirm_shared_characters().await.unwrap();
    switch_on(&shell, ARR, &corp).await;

    time.log(ARR, "Jita");
    time.run_to(&shell, 12).await;
    for map in [&home, &corp] {
        assert_eq!(connections(&shell, map).await, vec![], "ESI is behind");
    }
    let picked = Some(J123555);
    shell.select_system(home.clone(), picked).await.unwrap();

    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = JITA);
    time.run_to(&shell, 18).await;
    for map in [&home, &corp] {
        assert_eq!(connections(&shell, map).await, vec![(JITA, J123555)]);
    }
    assert_eq!(connections(&shell, &other).await, vec![]);
    assert_eq!(view(&shell, &home).await.selected, picked);
    shell.shutdown().await;
}

/// S37: a pod death or a clone jump.
#[tokio::test]
async fn a_held_jump_that_was_a_respawn_is_never_mapped() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;

    time.log(ARR, "Jita");
    time.sso.update_character(ARR, |arr| {
        arr.solar_system_id = JITA;
        arr.station_id = Some(JITA_STATION);
        arr.ship_type_id = CAPSULE;
    });
    time.run_to(&shell, 60).await;

    assert_eq!(connections(&shell, &home).await, vec![]);
    assert_eq!(arr_is_in(&shell), Some(JITA));
    shell.shutdown().await;
}

/// S34 (J6, H4): nothing is learned any more, but time passes.
#[tokio::test]
async fn a_held_jump_of_a_character_with_an_expired_login_is_mapped_after_30_s() {
    let time = Timeline::new().await;
    // Every request for the character needs a new token.
    time.sso.set_access_token_lifetime(30);
    let (shell, home) = arr_at_home(&time).await;
    time.sso.revoke(ARR);
    time.run_to(&shell, 10).await;
    let status = shell.get_characters().characters[0].status;
    assert_eq!(status, CharacterStatus::TokenExpired);

    time.log(ARR, "Jita");
    time.run_to(&shell, 39).await;
    assert_eq!(connections(&shell, &home).await, vec![]);
    time.run_to(&shell, 40).await;
    assert_eq!(connections(&shell, &home).await, vec![(JITA, J123555)]);
    shell.shutdown().await;
}

/// S18 with S40 (R1, H4): time passes for a held jump although its
/// character's log can't be read any more, and for another character's too.
#[tokio::test]
async fn held_jumps_are_mapped_after_30_s_while_a_log_read_never_returns() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;
    time.start_log(BEE);
    time.log(BEE, "J214534");
    time.log_in(&shell, BEE, "Bee Pilot", J214534).await;
    switch_on(&shell, BEE, &home).await;
    time.run_to(&shell, 10).await;

    // From here on nobody polls ESI, so it is silent.
    time.log(ARR, "Jita");
    time.log(BEE, "Jita");
    shell.read_logs_at(time.at(11)).await;
    time.files.hang(&time.log_path(ARR));
    time.log(ARR, "J105443");
    for secs in 12..=40 {
        shell.read_logs_at(time.at(secs)).await;
    }
    assert_eq!(connections(&shell, &home).await, vec![]);
    shell.read_logs_at(time.at(41)).await;
    let mut mapped = connections(&shell, &home).await;
    mapped.sort();
    assert_eq!(mapped, vec![(JITA, J214534), (JITA, J123555)]);

    time.files.answer_again(&time.log_path(ARR));
    shell.shutdown().await;
}

/// S51, S52 (C2, H7): ESI keeps saying that Arr never left. It moves back
/// without anything new to read or a jump, and what is on the map stays.
#[tokio::test]
async fn a_character_goes_back_to_where_esi_says_after_30_s() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;

    time.log(ARR, "J105443");
    time.run_to(&shell, 34).await;
    assert_eq!(arr_is_in(&shell), Some(J105443));
    // Not even an answer from ESI is needed for it.
    shell.read_logs_at(time.at(35)).await;
    assert_eq!(arr_is_in(&shell), Some(J123555));
    let mapped = vec![(J105443, J123555)];
    assert_eq!(connections(&shell, &home).await, mapped);

    // ESI was only slow.
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = J105443);
    time.run_to(&shell, 45).await;
    assert_eq!(arr_is_in(&shell), Some(J105443));
    assert_eq!(connections(&shell, &home).await, mapped);
    shell.shutdown().await;
}

/// S43 (H5): nothing is mapped.
#[tokio::test]
async fn a_held_jump_that_esi_contradicts_is_never_mapped() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;

    time.log(ARR, "Jita");
    time.run_to(&shell, 60).await;
    assert_eq!(arr_is_in(&shell), Some(J123555));
    assert_eq!(connections(&shell, &home).await, vec![]);
    shell.shutdown().await;
}

/// S54 (C3): the log is stuck. The connection and the character appear
/// together.
#[tokio::test]
async fn a_jump_the_log_misses_is_mapped_10_s_after_esi_saw_it() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;

    // ESI is next asked at 10 s.
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = J105443);
    time.run_to(&shell, 19).await;
    assert_eq!(arr_is_in(&shell), Some(J123555));
    assert_eq!(connections(&shell, &home).await, vec![]);

    time.run_to(&shell, 20).await;
    assert_eq!(arr_is_in(&shell), Some(J105443));
    assert_eq!(connections(&shell, &home).await, vec![(J105443, J123555)]);
    shell.shutdown().await;
}

/// S62 (C6): the log is locked for 9 s, and Arr jumps meanwhile.
#[tokio::test]
async fn a_jump_logged_while_the_log_cannot_be_read_is_mapped_afterwards() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;

    time.files.lock(&time.log_path(ARR));
    time.log(ARR, "J105443");
    time.run_to(&shell, 13).await;
    assert_eq!(connections(&shell, &home).await, vec![]);
    time.run_to(&shell, 14).await;
    time.files.unlock(&time.log_path(ARR));
    shell.read_logs_at(time.at(14)).await;
    let first = (J105443, J123555);
    assert_eq!(connections(&shell, &home).await, vec![first]);

    // The log is still the source: ESI hasn't seen any of it.
    time.run_to(&shell, 24).await;
    time.log(ARR, "J214534");
    time.run_to(&shell, 25).await;
    let second = (J105443, J214534);
    assert_eq!(connections(&shell, &home).await, vec![second, first]);
    shell.shutdown().await;
}

/// S63, S64 (C6, C7): locked for 10 s, so ESI's jump counts. Once the log
/// can be read again and names the same system, its jumps count again.
#[tokio::test]
async fn esi_takes_over_while_the_log_cannot_be_read() {
    let time = Timeline::new().await;
    let (shell, home) = arr_at_home(&time).await;

    time.files.lock(&time.log_path(ARR));
    time.log(ARR, "J105443");
    // ESI sees it at 10 s. The log would have until 20 s to name it (C3).
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = J105443);
    time.run_to(&shell, 14).await;
    assert_eq!(connections(&shell, &home).await, vec![]);
    time.run_to(&shell, 15).await;
    let first = (J105443, J123555);
    assert_eq!(connections(&shell, &home).await, vec![first]);

    time.files.unlock(&time.log_path(ARR));
    time.run_to(&shell, 30).await;
    time.log(ARR, "J214534");
    shell.read_logs_at(time.at(30)).await;
    let second = (J105443, J214534);
    assert_eq!(connections(&shell, &home).await, vec![second, first]);
    assert_eq!(arr_is_in(&shell), Some(J214534));
    shell.shutdown().await;
}
