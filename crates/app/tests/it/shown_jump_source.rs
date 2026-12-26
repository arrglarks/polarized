//! What the Characters menu says a character's jumps come from. S, N and
//! rule numbers are those of #541. When its log counts as current is tested
//! with the jump source by itself.

use std::fs;

use crate::common::Recorder;
use crate::common::timeline::Timeline;
use polarized_app::Shell;
use polarized_app::topic::{Characters, EsiReason, JumpSource};
use polarized_eve_logs::fake::FakeLog;

const ARR: u64 = 2112625428;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

const LOG: Option<JumpSource> = Some(JumpSource::Log);

fn esi(reason: EsiReason) -> Option<JumpSource> {
    Some(JumpSource::Esi { reason })
}

/// What Arr's row says. The last push says the same as the topic.
fn shown(shell: &Shell<Recorder>) -> Option<JumpSource> {
    let now = shell.get_characters();
    assert_eq!(shell.sink().last::<Characters>(), Some(now.clone()));
    now.characters[0].jump_source
}

/// Arr online in J123555 by ESI, at 5 s, with what `log` has started for a
/// log.
async fn arr_online(time: &Timeline, log: impl FnOnce(&Timeline)) -> Shell<Recorder> {
    let shell = time.open().await;
    log(time);
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    assert_eq!(shown(&shell), None, "not known to be online yet");
    time.run_to(&shell, 5).await;
    shell
}

/// Arr's log says that it is where ESI says.
fn matching(time: &Timeline) {
    time.start_log(ARR);
    time.log(ARR, "J123555");
}

/// S109: ESI is behind from the jump on.
#[tokio::test]
async fn the_logs_are_named_for_a_log_that_matches_esi_or_has_recorded_a_jump() {
    let time = Timeline::new().await;
    let shell = arr_online(&time, matching).await;
    assert_eq!(shown(&shell), LOG);

    let pushes = shell.sink().all::<Characters>().len();
    time.log(ARR, "J105443");
    time.run_to(&shell, 20).await;
    assert_eq!(shown(&shell), LOG);
    let now = shell.sink().all::<Characters>().len();
    assert_eq!(now, pushes, "pushed only when it changes");
    shell.shutdown().await;
}

/// S108 (N2): only online characters have a row text.
#[tokio::test]
async fn nothing_is_said_of_a_character_that_is_offline_or_has_no_working_login() {
    let time = Timeline::new().await;
    // Every request for the character needs a new token.
    time.sso.set_access_token_lifetime(30);
    let shell = arr_online(&time, matching).await;
    time.sso.update_character(ARR, |arr| arr.online = false);
    // Its online status is asked for every 60 s.
    time.run_to(&shell, 70).await;
    assert_eq!(shown(&shell), None);
    time.sso.update_character(ARR, |arr| arr.online = true);
    time.run_to(&shell, 140).await;
    assert_eq!(shown(&shell), LOG);

    time.sso.revoke(ARR);
    time.run_to(&shell, 150).await;
    assert_eq!(shown(&shell), None);
    shell.shutdown().await;
}

/// N2, F4.
#[tokio::test]
async fn nothing_is_said_while_the_logs_are_not_read() {
    let time = Timeline::new().await;
    let shell = arr_online(&time, matching).await;
    shell.set_log_reading(false).await.unwrap();
    assert_eq!(shown(&shell), None, "at once");
    time.run_to(&shell, 10).await;
    assert_eq!(shown(&shell), None);

    shell.set_log_reading(true).await.unwrap();
    shell.sink().clear();
    time.run_to(&shell, 11).await;
    assert_eq!(shown(&shell), LOG);
    let pushed = shell.sink().all::<Characters>();
    assert_eq!(pushed.len(), 1, "no other reason in between: {pushed:?}");
    shell.shutdown().await;
}

/// N2: until a folder is found, there is nothing to say about a log.
#[tokio::test]
async fn nothing_is_said_without_a_folder() {
    let time = Timeline::new().await;
    fs::remove_dir_all(time.eve_logs()).unwrap();
    let shell = arr_online(&time, |_| ()).await;
    assert_eq!(shown(&shell), None);

    time.start_log(ARR);
    time.log(ARR, "J123555");
    time.run_to(&shell, 65).await;
    assert_eq!(shown(&shell), LOG);
    shell.shutdown().await;
}

/// S108 (N3): a folder is there, but no log of Arr's.
#[tokio::test]
async fn without_a_log_the_reason_is_that_there_is_none() {
    let time = Timeline::new().await;
    let shell = arr_online(&time, |_| ()).await;
    assert_eq!(shown(&shell), esi(EsiReason::NoLog));
    shell.shutdown().await;
}

/// S108 (N3, C6): time alone changes it.
#[tokio::test]
async fn a_log_that_cannot_be_read_is_the_reason_after_10_s() {
    let time = Timeline::new().await;
    let shell = arr_online(&time, matching).await;
    time.files.lock(&time.log_path(ARR));
    time.log(ARR, "J105443");
    time.run_to(&shell, 14).await;
    assert_eq!(shown(&shell), LOG);
    time.run_to(&shell, 15).await;
    assert_eq!(shown(&shell), esi(EsiReason::Unreadable));
    shell.shutdown().await;
}

/// N2 to N4: a chosen folder that is gone can't be read, for a character
/// without a log in it too.
#[tokio::test]
async fn a_chosen_folder_that_is_gone_is_the_reason_too() {
    let time = Timeline::new().await;
    let shell = arr_online(&time, |_| ()).await;
    let chosen = time.eve_logs_in("Games");
    time.picker.pick(&chosen);
    assert!(shell.choose_log_folder().await.unwrap());
    time.run_to(&shell, 9).await;
    assert_eq!(shown(&shell), esi(EsiReason::NoLog));

    fs::remove_dir_all(&chosen).unwrap();
    time.run_to(&shell, 25).await;
    assert_eq!(shown(&shell), esi(EsiReason::Unreadable));
    shell.shutdown().await;
}

/// S111 (N3): the client may be in a language that isn't supported.
#[tokio::test]
async fn a_log_without_an_arrival_is_the_reason_only_once_esi_has_seen_a_jump() {
    let time = Timeline::new().await;
    let shell = arr_online(&time, |_| ()).await;
    let log = FakeLog::start(&time.eve_logs(), ARR, "Arr Glarks", time.now());
    let arrival = |system| {
        let text = format!("Canale cambiato in Locale : {system}");
        log.line(time.now(), "Sistema di EVE", &text);
    };
    arrival("J123555");
    time.run_to(&shell, 60).await;
    assert_eq!(shown(&shell), esi(EsiReason::NoLog));

    arrival("J105443");
    time.sso
        .update_character(ARR, |arr| arr.solar_system_id = J105443);
    time.run_to(&shell, 70).await;
    assert_eq!(shown(&shell), esi(EsiReason::NotUnderstood));
    shell.shutdown().await;
}
