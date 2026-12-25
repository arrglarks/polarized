//! ESI is asked about a character soon after its Local chat log names a new
//! system. How the poller does that is tested in `polarized-esi`. S and rule
//! numbers are those of #541.

use crate::common::timeline::Timeline;

const ARR: u64 = 2112625428;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;
const CITADEL: u64 = 1_035_466_617_946;

/// Arr's routes requested since the last call.
fn asked(time: &Timeline) -> Vec<String> {
    let requests = time.sso.esi_requests();
    time.sso.clear_esi_requests();
    requests.into_iter().map(|r| r.route).collect()
}

/// S95: at other times a docked character is asked where it is every 15 s,
/// and one shown offline not at all.
#[tokio::test]
async fn esi_is_asked_soon_after_a_logged_change() {
    for online in [true, false] {
        let time = Timeline::new().await;
        let shell = time.open().await;
        time.start_log(ARR);
        time.log(ARR, "J123555");
        time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
        time.sso.update_character(ARR, |arr| {
            arr.online = online;
            arr.station_id = Some(CITADEL);
        });
        time.run_to(&shell, 6).await;
        asked(&time);
        time.run_to(&shell, 7).await;
        assert_eq!(asked(&time), Vec::<String>::new(), "no change is logged");

        time.log(ARR, "J105443");
        time.run_to(&shell, 8).await;
        assert_eq!(asked(&time), ["location", "ship"]);

        time.sso
            .update_character(ARR, |arr| arr.solar_system_id = J105443);
        time.run_to(&shell, 13).await;
        assert_eq!(asked(&time), ["location", "ship"], "ESI names J105443");
        time.run_to(&shell, 20).await;
        assert_eq!(asked(&time), Vec::<String>::new());
        shell.shutdown().await;
    }
}
