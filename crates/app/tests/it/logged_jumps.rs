//! Jumps read from the EVE client's Local chat logs land on the map, and the
//! character and the selected system follow. S and rule numbers are those of
//! #541.

use std::cell::Cell;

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
    let polled = Cell::new(false);
    let polling = async {
        shell.poll_characters_at(time.at(10)).await;
        polled.set(true);
    };
    let jumping = async {
        time.sso.wait_until_hanging(ARR).await;
        time.log(ARR, "J105443");
        shell.read_logs_at(time.at(10)).await;

        assert_eq!(connections(&shell, &home).await, vec![(J105443, J123555)]);
        assert_eq!(arr_is_in(&shell), Some(J105443));
        assert_eq!(view(&shell, &home).await.selected, Some(J105443));
        assert!(!polled.get(), "nothing waited for ESI");
        time.sso.answer_again(ARR);
    };
    tokio::join!(polling, jumping);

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
    time.run_to(&shell, 11).await;
    let first = (J105443, J123555);
    assert_eq!(connections(&shell, &home).await, vec![first]);

    time.log_in(&shell, ARR, "Arr Glarks", J105443).await;
    assert_eq!(shell.get_presence().characters, vec![], "not polled yet");
    time.log(ARR, "J214534");
    time.run_to(&shell, 12).await;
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
