//! Polling characters' location, online status and ship from a fake ESI.
//!
//! Each poll is given the time it runs at, so tests step through minutes
//! without waiting. The fake's cache headers are relative to its real clock,
//! and the poller only uses their difference (`Expires - Date`).

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_esi::fake::{EsiRequest, FakeCharacter, FakeSso, MemoryKeychain};
use polarized_esi::{
    COMPATIBILITY_DATE, CharacterStatus, Characters, Jump, LocationAnswer, Poller, Presence,
    ShipAnswer, USER_AGENT,
};

const ARR: u64 = 2112625428;
const BEE: u64 = 90000001;
const JITA: u32 = 30000142;
const J1: u32 = 31000001;
const J2: u32 = 31000002;
const THERA: u32 = 31000005;
const AMARR: u32 = 30002187;
/// Amarr VIII (Oris) - Emperor Family Academy.
const AMARR_STATION: u64 = 60008494;
/// A station in Thera.
const THERA_STATION: u64 = 60015148;
/// An Upwell structure in J2.
const CITADEL: u64 = 1_035_466_617_946;
const HERON: u32 = 605;
const CAPSULE: u32 = 670;
const GOLDEN_CAPSULE: u32 = 33328;

struct Setup {
    sso: FakeSso,
    characters: Characters,
    poller: Poller,
    start: SystemTime,
}

impl Setup {
    /// A fake SSO and ESI with `in_game` logged in.
    async fn new(in_game: &[(u64, FakeCharacter)]) -> Self {
        let sso = FakeSso::start().await;
        let characters = Characters::new(
            sso.config(),
            Arc::new(MemoryKeychain::default()),
            Arc::new(sso.browser()),
            vec![],
        );
        for (id, character) in in_game {
            sso.set_character(*id, character.clone());
            sso.will_log_in(*id, &format!("Character {id}"));
            characters.login().await.unwrap();
        }
        let poller = Poller::new(sso.esi_config());
        Self {
            sso,
            characters,
            poller,
            start: SystemTime::now(),
        }
    }

    /// Polls as if `secs` seconds had passed since the setup.
    async fn poll_at(&self, secs: u64) -> Vec<Jump> {
        self.poller
            .poll(&self.characters, self.start + Duration::from_secs(secs))
            .await
            .jumps
    }

    /// Polls as [`poll_at`](Self::poll_at) does, for the location answers.
    async fn answers_at(&self, secs: u64) -> Vec<LocationAnswer> {
        self.poller
            .poll(&self.characters, self.start + Duration::from_secs(secs))
            .await
            .answers
    }

    /// Arr in `solar_system_id`, as answered to a question asked at `secs`,
    /// in space and in a ship not yet known.
    fn answer(&self, secs: u64, solar_system_id: u32) -> LocationAnswer {
        LocationAnswer {
            character_id: ARR,
            asked_at: self.start + Duration::from_secs(secs),
            solar_system_id,
            docked: false,
            ship: None,
        }
    }

    /// A ship of type `type_id`, asked for at `secs`.
    fn ship(&self, secs: u64, type_id: u32) -> Option<ShipAnswer> {
        Some(ShipAnswer {
            asked_at: self.start + Duration::from_secs(secs),
            type_id,
        })
    }

    /// `from` to `to` by Arr, seen at `secs`, flagged as a respawn or not.
    fn jump(&self, secs: u64, from: u32, to: u32, respawned: bool) -> Jump {
        Jump {
            character_id: ARR,
            from,
            to,
            respawned,
            seen_at: self.start + Duration::from_secs(secs),
        }
    }

    /// Arr's log named `system` at `secs`.
    fn logged_at(&self, secs: u64, system: u32) {
        let at = self.start + Duration::from_secs(secs);
        self.poller.ask_soon(ARR, Some(system), at);
    }

    /// Polls at every second from `from` to `to`, and returns when Arr's
    /// routes were asked.
    async fn asked_between(&self, from: u64, to: u64) -> Vec<(u64, String)> {
        self.requested();
        let mut asked = Vec::new();
        for secs in from..=to {
            self.poll_at(secs).await;
            let arrs = self.requested().into_iter().filter(|(id, _)| *id == ARR);
            asked.extend(arrs.map(|(_, route)| (secs, route)));
        }
        asked
    }

    /// The routes requested since the last call, as `(character, route)`.
    fn requested(&self) -> Vec<(u64, String)> {
        let requests = self.sso.esi_requests();
        self.sso.clear_esi_requests();
        requests
            .into_iter()
            .map(|r| (r.character_id, r.route))
            .collect()
    }

    fn status(&self, id: u64) -> CharacterStatus {
        self.characters
            .list()
            .into_iter()
            .find(|c| c.id == id)
            .unwrap()
            .status
    }

    /// ESI has failed since `since`, and is asked again at `retry_at`.
    fn failing(&self, since: u64, retry_at: u64) -> CharacterStatus {
        CharacterStatus::EsiError {
            since: self.millis_at(since),
            retry_at: self.millis_at(retry_at),
        }
    }

    fn millis_at(&self, secs: u64) -> i64 {
        (self.start + Duration::from_secs(secs))
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64
    }
}

fn routes(id: u64, names: &[&str]) -> Vec<(u64, String)> {
    names.iter().map(|n| (id, n.to_string())).collect()
}

#[tokio::test]
async fn every_request_is_unversioned_with_the_pinned_compatibility_date_and_our_user_agent() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;

    setup.poll_at(0).await;

    let requests: Vec<EsiRequest> = setup.sso.esi_requests();
    assert!(!requests.is_empty());
    for r in &requests {
        assert!(r.path.starts_with(&format!("/characters/{ARR}/")), "{r:?}");
        assert_eq!(r.header("x-compatibility-date"), Some(COMPATIBILITY_DATE));
        assert_eq!(r.header("user-agent"), Some(USER_AGENT));
        assert!(r.header("authorization").unwrap().starts_with("Bearer "));
    }
}

#[tokio::test]
async fn an_offline_character_is_only_asked_whether_it_is_online() {
    let character = FakeCharacter {
        online: false,
        ..FakeCharacter::in_space(JITA)
    };
    let setup = Setup::new(&[(ARR, character)]).await;

    setup.poll_at(0).await;

    assert_eq!(setup.requested(), routes(ARR, &["online"]));
    assert_eq!(setup.status(ARR), CharacterStatus::Offline);
    assert_eq!(
        setup.poller.presence(ARR),
        Some(Presence {
            online: false,
            solar_system_id: None,
            docked: false,
            ship_type_id: None,
            ship_name: None,
        })
    );
}

#[tokio::test]
async fn nothing_is_asked_again_before_its_cache_expires() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;

    setup.poll_at(0).await;
    assert_eq!(
        setup.requested(),
        routes(ARR, &["online", "location", "ship"])
    );

    setup.poll_at(4).await;
    assert_eq!(setup.requested(), vec![], "location is cached for 5 s");

    setup.poll_at(5).await;
    assert_eq!(setup.requested(), routes(ARR, &["location"]));

    setup.poll_at(30).await;
    assert_eq!(setup.requested(), routes(ARR, &["location", "ship"]));

    setup.poll_at(60).await;
    assert_eq!(
        setup.requested(),
        routes(ARR, &["online", "location", "ship"]),
        "online is cached for 60 s"
    );
}

#[tokio::test]
async fn an_unchanged_answer_is_asked_for_with_its_etag() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    setup.sso.clear_esi_requests();

    let polled = setup
        .poller
        .poll(&setup.characters, setup.start + Duration::from_secs(5))
        .await;

    let request = setup.sso.esi_requests().pop().unwrap();
    assert_eq!(request.route, "location");
    assert!(request.header("if-none-match").is_some());
    assert!(!polled.changed);
    assert_eq!(
        setup.poller.presence(ARR).unwrap().solar_system_id,
        Some(JITA)
    );
}

#[tokio::test]
async fn a_change_of_system_is_reported_as_a_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    assert_eq!(setup.poll_at(0).await, vec![], "no jump on first sight");

    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    let jumps = setup.poll_at(5).await;

    assert_eq!(jumps, vec![setup.jump(5, JITA, J1, false)]);
    assert_eq!(setup.poll_at(10).await, vec![]);
}

#[tokio::test]
async fn a_change_of_system_after_a_gap_in_polling_is_not_a_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;

    // Nothing polled for a minute (such as the machine sleeping): the old
    // system may be several jumps back.
    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    assert_eq!(setup.poll_at(60).await, vec![]);

    // The new system is the starting point for the next jump.
    setup.sso.update_character(ARR, |p| p.solar_system_id = J2);
    assert_eq!(setup.poll_at(65).await, vec![setup.jump(65, J1, J2, false)]);
}

#[tokio::test]
async fn a_change_of_system_after_a_429_pause_is_not_a_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    setup.sso.fail_next(ARR, 429, Some(30));
    setup.poll_at(5).await;
    assert!(matches!(
        setup.status(ARR),
        CharacterStatus::EsiError { .. }
    ));

    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    assert_eq!(setup.poll_at(35).await, vec![]);
    assert_eq!(setup.status(ARR), CharacterStatus::Ok);
}

#[tokio::test]
async fn a_change_of_system_after_a_420_pause_is_not_a_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    setup.sso.fail_next(ARR, 420, Some(40));
    setup.poll_at(5).await;

    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    assert_eq!(setup.poll_at(45).await, vec![]);
}

#[tokio::test]
async fn a_change_of_system_while_offline_is_not_a_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    setup.sso.update_character(ARR, |p| p.online = false);
    setup.poll_at(60).await;
    assert_eq!(setup.status(ARR), CharacterStatus::Offline);

    setup.sso.update_character(ARR, |p| {
        p.online = true;
        p.solar_system_id = J1;
    });
    assert_eq!(setup.poll_at(120).await, vec![]);
    assert_eq!(
        setup.poller.presence(ARR).unwrap().solar_system_id,
        Some(J1)
    );
}

#[tokio::test]
async fn a_docked_character_is_asked_where_it_is_less_often() {
    let docked = FakeCharacter {
        station_id: Some(60003760),
        ..FakeCharacter::in_space(JITA)
    };
    let setup = Setup::new(&[(ARR, docked)]).await;
    setup.poll_at(0).await;
    setup.requested();
    assert!(setup.poller.presence(ARR).unwrap().docked);

    setup.poll_at(10).await;
    assert_eq!(setup.requested(), vec![]);
    setup.poll_at(15).await;
    assert_eq!(setup.requested(), routes(ARR, &["location"]));
}

#[tokio::test]
async fn a_character_going_offline_is_shown_offline_and_only_asked_whether_it_is_online() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    assert_eq!(setup.status(ARR), CharacterStatus::Ok);

    setup.sso.update_character(ARR, |p| p.online = false);
    setup.poll_at(60).await;
    assert_eq!(setup.status(ARR), CharacterStatus::Offline);
    setup.requested();

    setup.poll_at(65).await;
    setup.poll_at(90).await;
    assert_eq!(setup.requested(), vec![]);
    setup.poll_at(120).await;
    assert_eq!(setup.requested(), routes(ARR, &["online"]));

    setup.sso.update_character(ARR, |p| p.online = true);
    setup.poll_at(180).await;
    assert_eq!(setup.status(ARR), CharacterStatus::Ok);
}

#[tokio::test]
async fn a_429_pauses_only_that_character_until_retry_after() {
    let setup = Setup::new(&[
        (ARR, FakeCharacter::in_space(JITA)),
        (BEE, FakeCharacter::in_space(JITA)),
    ])
    .await;
    setup.sso.fail_next(ARR, 429, Some(30));

    setup.poll_at(0).await;

    assert_eq!(setup.status(ARR), setup.failing(0, 30));
    assert_eq!(setup.status(BEE), CharacterStatus::Ok);
    let asked = setup.requested();
    assert_eq!(asked[0], (ARR, "online".to_string()));
    assert_eq!(&asked[1..], routes(BEE, &["online", "location", "ship"]));

    setup.poll_at(29).await;
    assert!(setup.requested().iter().all(|(id, _)| *id == BEE));

    setup.poll_at(30).await;
    assert!(setup.requested().contains(&(ARR, "online".to_string())));
    assert_eq!(setup.status(ARR), CharacterStatus::Ok);
}

#[tokio::test]
async fn a_420_pauses_every_character_until_retry_after() {
    let setup = Setup::new(&[
        (ARR, FakeCharacter::in_space(JITA)),
        (BEE, FakeCharacter::in_space(JITA)),
    ])
    .await;
    setup.sso.fail_next(ARR, 420, Some(40));

    setup.poll_at(0).await;

    let paused = setup.failing(0, 40);
    assert_eq!(setup.status(ARR), paused);
    assert_eq!(setup.status(BEE), paused);
    assert_eq!(setup.requested(), routes(ARR, &["online"]));

    setup.poll_at(39).await;
    assert_eq!(setup.requested(), vec![]);

    setup.poll_at(40).await;
    assert_eq!(setup.requested().len(), 6);
    assert_eq!(setup.status(ARR), CharacterStatus::Ok);
    assert_eq!(setup.status(BEE), CharacterStatus::Ok);
}

#[tokio::test]
async fn polling_stops_until_the_error_window_resets_when_few_errors_are_left() {
    let setup = Setup::new(&[
        (ARR, FakeCharacter::in_space(JITA)),
        (BEE, FakeCharacter::in_space(JITA)),
    ])
    .await;
    setup.sso.set_error_limit(5, 20);

    setup.poll_at(0).await;
    assert_eq!(setup.requested(), routes(ARR, &["online"]));

    setup.sso.set_error_limit(100, 60);
    setup.poll_at(19).await;
    assert_eq!(setup.requested(), vec![]);
    setup.poll_at(20).await;
    assert!(!setup.requested().is_empty());
}

#[tokio::test]
async fn a_server_error_is_shown_and_retried_later() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.sso.fail_next(ARR, 503, None);

    setup.poll_at(0).await;

    assert_eq!(setup.status(ARR), setup.failing(0, 60));
}

/// The retry moves with every try, and the start of the outage stays.
#[tokio::test]
async fn an_outage_is_dated_from_its_first_failure_until_esi_answers_again() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;

    setup.sso.set_routes_down(&["location", "online", "ship"]);
    for secs in 5..=400 {
        setup.poll_at(secs).await;
        let CharacterStatus::EsiError { since, retry_at } = setup.status(ARR) else {
            panic!("{:?} at {secs}", setup.status(ARR));
        };
        assert_eq!(since, setup.millis_at(5), "at {secs}");
        assert!(retry_at > setup.millis_at(secs), "at {secs}");
    }

    setup.sso.set_routes_down(&[]);
    setup.poll_at(470).await;
    assert_eq!(setup.status(ARR), CharacterStatus::Ok);

    // The next outage is another one.
    setup.sso.set_routes_down(&["location", "online", "ship"]);
    setup.poll_at(475).await;
    assert_eq!(setup.status(ARR), setup.failing(475, 477));
}

/// EVE SSO is another server: that it still refreshes the login doesn't end
/// an outage of ESI.
#[tokio::test]
async fn a_login_refreshed_during_an_outage_does_not_restart_it() {
    let setup = Setup::new(&[]).await;
    // Every use refreshes.
    setup.sso.set_access_token_lifetime(1);
    setup.sso.set_character(ARR, FakeCharacter::in_space(JITA));
    setup.sso.will_log_in(ARR, "Arr Glarks");
    setup.characters.login().await.unwrap();

    setup.sso.set_routes_down(&["online"]);
    for minute in 0..=6 {
        setup.poll_at(60 * minute).await;
        let failing = setup.failing(0, 60 * (minute + 1));
        assert_eq!(setup.status(ARR), failing);
    }
}

/// A single route that fails is no outage: ESI is reached in between.
#[tokio::test]
async fn a_route_that_keeps_failing_alone_counts_from_its_last_failure() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.sso.set_routes_down(&["online"]);
    setup.poll_at(0).await;
    setup.sso.set_routes_down(&["ship"]);

    setup.asked_between(60, 119).await;
    assert_eq!(setup.status(ARR), setup.failing(60, 120));
    setup.asked_between(120, 400).await;
    assert_eq!(setup.status(ARR), setup.failing(360, 420));
}

/// Logging in again reaches EVE's servers, so an outage from before it is
/// over.
#[tokio::test]
async fn a_new_login_ends_an_outage() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.sso.set_routes_down(&["online"]);
    setup.poll_at(0).await;
    assert_eq!(setup.status(ARR), setup.failing(0, 60));

    setup.sso.will_log_in(ARR, "Arr Glarks");
    setup.characters.login().await.unwrap();
    setup.poll_at(60).await;
    assert_eq!(setup.status(ARR), setup.failing(60, 120));
}

/// Podded or self-destructed: awake in a capsule in a station.
fn wake_in_clone(p: &mut FakeCharacter) {
    p.solar_system_id = AMARR;
    p.station_id = Some(AMARR_STATION);
    p.ship_type_id = CAPSULE;
    p.ship_name = "Capsule".into();
}

#[tokio::test]
async fn waking_up_docked_in_a_capsule_in_another_system_is_a_respawn() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;

    setup.sso.update_character(ARR, wake_in_clone);

    assert_eq!(setup.poll_at(5).await, vec![setup.jump(5, J1, AMARR, true)]);
}

#[tokio::test]
async fn waking_up_docked_in_a_golden_capsule_is_a_respawn() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;

    setup.sso.update_character(ARR, |p| {
        wake_in_clone(p);
        p.ship_type_id = GOLDEN_CAPSULE;
    });

    assert_eq!(setup.poll_at(5).await, vec![setup.jump(5, J1, AMARR, true)]);
}

/// Jumped into J2 in a capsule, and docked there before ESI noticed.
fn dock_in_j_space(p: &mut FakeCharacter) {
    p.solar_system_id = J2;
    p.station_id = Some(CITADEL);
    p.ship_type_id = CAPSULE;
    p.ship_name = "Capsule".into();
}

/// S97: nobody wakes up in a clone in J-space, except in Thera (E1).
#[tokio::test]
async fn a_capsule_that_arrives_docked_in_j_space_jumped_there() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;

    setup.sso.update_character(ARR, dock_in_j_space);

    assert_eq!(setup.poll_at(5).await, vec![setup.jump(5, J1, J2, false)]);
}

/// S98: Thera is the one J-space system where a clone can wake up (E1).
#[tokio::test]
async fn waking_up_docked_in_a_capsule_in_thera_is_a_respawn() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;

    setup.sso.update_character(ARR, |p| {
        wake_in_clone(p);
        p.solar_system_id = THERA;
        p.station_id = Some(THERA_STATION);
    });

    assert_eq!(setup.poll_at(5).await, vec![setup.jump(5, J1, THERA, true)]);
}

#[tokio::test]
async fn docking_in_another_system_in_a_ship_is_an_ordinary_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;

    setup.sso.update_character(ARR, |p| {
        p.solar_system_id = AMARR;
        p.station_id = Some(AMARR_STATION);
    });

    assert_eq!(
        setup.poll_at(5).await,
        vec![setup.jump(5, J1, AMARR, false)]
    );
}

#[tokio::test]
async fn jumping_in_space_in_a_capsule_is_an_ordinary_jump() {
    let capsule = FakeCharacter {
        ship_type_id: CAPSULE,
        ..FakeCharacter::in_space(J1)
    };
    let setup = Setup::new(&[(ARR, capsule)]).await;
    setup.poll_at(0).await;

    setup.sso.update_character(ARR, |p| p.solar_system_id = J2);

    assert_eq!(setup.poll_at(5).await, vec![setup.jump(5, J1, J2, false)]);
}

#[tokio::test]
async fn a_docked_change_of_system_asks_for_the_ship_again_at_once() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    setup.requested();

    // The Heron read at 0 is less than SHIP_INTERVAL old.
    setup.sso.update_character(ARR, wake_in_clone);

    assert_eq!(setup.poll_at(5).await, vec![setup.jump(5, J1, AMARR, true)]);
    assert_eq!(setup.requested(), routes(ARR, &["location", "ship"]));
}

#[tokio::test]
async fn a_capsule_read_before_the_change_of_system_does_not_make_a_respawn() {
    let capsule = FakeCharacter {
        ship_type_id: CAPSULE,
        ..FakeCharacter::in_space(J1)
    };
    let setup = Setup::new(&[(ARR, capsule)]).await;
    setup.poll_at(0).await;

    // Boards a Heron, jumps and docks.
    setup.sso.update_character(ARR, |p| {
        p.ship_type_id = HERON;
        p.solar_system_id = AMARR;
        p.station_id = Some(AMARR_STATION);
    });

    assert_eq!(
        setup.poll_at(5).await,
        vec![setup.jump(5, J1, AMARR, false)]
    );
}

#[tokio::test]
async fn a_docked_change_of_system_waits_for_the_ships_cache_to_expire() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    // Location only (late, so no jump could be seen), then the ship alone.
    setup.poll_at(27).await;
    setup.poll_at(30).await;
    setup.requested();

    // The ship read at 30 is still cached at 32, and may be from before.
    setup.sso.update_character(ARR, wake_in_clone);
    assert_eq!(setup.poll_at(32).await, vec![]);
    assert_eq!(setup.requested(), routes(ARR, &["location"]));

    assert_eq!(
        setup.poll_at(35).await,
        vec![setup.jump(32, J1, AMARR, true)]
    );
    assert_eq!(setup.requested(), routes(ARR, &["ship"]));
}

/// In J-space the ship can't make it a respawn (E1), so nothing waits for it.
#[tokio::test]
async fn a_docked_arrival_in_j_space_does_not_wait_for_the_ship() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    setup.poll_at(27).await;
    setup.poll_at(30).await;
    setup.requested();

    // The ship read at 30 is still cached at 32.
    setup.sso.update_character(ARR, dock_in_j_space);
    assert_eq!(setup.poll_at(32).await, vec![setup.jump(32, J1, J2, false)]);
    assert_eq!(setup.requested(), routes(ARR, &["location"]));

    assert_eq!(setup.poll_at(35).await, vec![], "reported once");
}

#[tokio::test]
async fn a_docked_change_of_system_not_settled_on_time_is_not_a_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    setup.poll_at(27).await;
    setup.poll_at(30).await;
    setup.sso.update_character(ARR, wake_in_clone);
    assert_eq!(setup.poll_at(32).await, vec![]);

    // The ship can't be asked, and by the time it can, the pilot has
    // boarded a new hull: that ship says nothing about the change.
    setup.sso.fail_next(ARR, 500, Some(30));
    assert_eq!(setup.poll_at(35).await, vec![]);
    setup.sso.update_character(ARR, |p| p.ship_type_id = HERON);

    assert_eq!(setup.poll_at(65).await, vec![]);
}

/// Every location answer is reported, one that says nothing new included,
/// with when it was asked. The ship's answer reports it again.
#[tokio::test]
async fn each_location_answer_is_reported_with_when_it_was_asked() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;

    let first = setup.answer(0, J1);
    let with_ship = LocationAnswer {
        ship: setup.ship(0, HERON),
        ..first
    };
    assert_eq!(setup.answers_at(0).await, vec![first, with_ship]);

    assert_eq!(setup.answers_at(4).await, vec![], "nothing was asked");

    let unchanged = LocationAnswer {
        asked_at: setup.start + Duration::from_secs(5),
        ..with_ship
    };
    assert_eq!(setup.answers_at(5).await, vec![unchanged]);
}

/// The ship on hand may be from before the change of system, so the answer
/// comes without one, and again once the ship has been asked.
#[tokio::test]
async fn a_docked_arrival_is_reported_again_with_the_ship_asked_after_it() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    setup.poll_at(27).await;
    setup.poll_at(30).await;

    // The ship read at 30 is still cached at 32.
    setup.sso.update_character(ARR, wake_in_clone);
    let arrival = LocationAnswer {
        docked: true,
        ..setup.answer(32, AMARR)
    };
    assert_eq!(setup.answers_at(32).await, vec![arrival]);

    let with_ship = LocationAnswer {
        ship: setup.ship(35, CAPSULE),
        ..arrival
    };
    assert_eq!(setup.answers_at(35).await, vec![with_ship]);
}

#[tokio::test]
async fn a_ship_asked_before_a_change_of_system_is_not_reported_with_it() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;

    setup.sso.update_character(ARR, |p| p.solar_system_id = J2);
    assert_eq!(setup.answers_at(5).await, vec![setup.answer(5, J2)]);
    assert_eq!(setup.answers_at(10).await, vec![setup.answer(10, J2)]);

    // A gap in polling doesn't make the old ship any newer.
    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    let arrival = setup.answer(60, J1);
    let with_ship = LocationAnswer {
        ship: setup.ship(60, HERON),
        ..arrival
    };
    assert_eq!(setup.answers_at(60).await, vec![arrival, with_ship]);
}

/// A later request that fails doesn't take back what ESI has already said.
#[tokio::test]
async fn a_location_answer_is_reported_even_if_the_ship_cannot_be_asked() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.sso.fail_next_ship(ARR, 503);

    assert_eq!(setup.answers_at(0).await, vec![setup.answer(0, J1)]);
    assert!(matches!(
        setup.status(ARR),
        CharacterStatus::EsiError { .. }
    ));
}

/// The jump is known once the location is, so a ship request that fails in
/// the same poll doesn't lose it, however it fails.
#[tokio::test]
async fn a_jump_is_reported_even_if_the_ship_cannot_be_asked() {
    for status in [503, 401, 429, 420] {
        for arrive in [
            |p: &mut FakeCharacter| p.solar_system_id = J2,
            dock_in_j_space,
        ] {
            let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
            setup.poll_at(0).await;
            setup.poll_at(25).await;

            // The ship is due again at 30.
            setup.sso.update_character(ARR, arrive);
            setup.sso.fail_next_ship(ARR, status);
            let jumps = setup.poll_at(30).await;
            assert_eq!(
                jumps,
                vec![setup.jump(30, J1, J2, false)],
                "after a {status}"
            );
            assert!(matches!(
                setup.status(ARR),
                CharacterStatus::EsiError { .. }
            ));

            // Reported once, and what follows the pause is still a gap.
            setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
            assert_eq!(setup.poll_at(90).await, vec![], "after a {status}");
        }
    }
}

/// In known space the ship decides whether it was a respawn (E1). When it
/// can't be asked, nothing is reported until it can, if that is on time.
#[tokio::test]
async fn a_docked_arrival_waits_for_a_ship_that_could_not_be_asked() {
    for (ship, respawned) in [(CAPSULE, true), (HERON, false)] {
        let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
        setup.poll_at(0).await;
        setup.poll_at(27).await;
        setup.poll_at(30).await;

        // The ship read at 30 is still cached at 32, and fails at 35.
        setup.sso.update_character(ARR, |p| {
            wake_in_clone(p);
            p.ship_type_id = ship;
        });
        assert_eq!(setup.poll_at(32).await, vec![]);
        setup.sso.fail_next(ARR, 503, Some(3));
        assert_eq!(setup.poll_at(35).await, vec![]);

        assert_eq!(
            setup.poll_at(38).await,
            vec![setup.jump(32, J1, AMARR, respawned)]
        );
        assert_eq!(setup.poll_at(47).await, vec![], "reported once");
    }
}

#[tokio::test]
async fn a_character_that_jumps_on_before_its_ship_is_known_made_both_jumps() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    setup.poll_at(27).await;
    setup.poll_at(30).await;
    setup.sso.update_character(ARR, |p| {
        p.solar_system_id = AMARR;
        p.station_id = Some(AMARR_STATION);
    });
    assert_eq!(setup.poll_at(32).await, vec![]);
    setup.sso.fail_next(ARR, 503, Some(3));
    assert_eq!(setup.poll_at(35).await, vec![]);

    setup.sso.update_character(ARR, |p| {
        p.solar_system_id = J2;
        p.station_id = None;
    });
    assert_eq!(
        setup.poll_at(38).await,
        vec![setup.jump(32, J1, AMARR, false)]
    );
    assert_eq!(
        setup.poll_at(47).await,
        vec![setup.jump(47, AMARR, J2, false)]
    );
}

/// A ship request that fails in the very poll of a docked arrival doesn't
/// have it reported as a jump unchecked, nor judged by a ship read much later.
#[tokio::test]
async fn a_docked_arrival_whose_ship_cannot_be_asked_on_time_is_not_a_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;

    setup.sso.update_character(ARR, wake_in_clone);
    setup.sso.fail_next_ship(ARR, 503);
    assert_eq!(setup.poll_at(5).await, vec![]);

    setup.sso.update_character(ARR, |p| p.ship_type_id = HERON);
    assert_eq!(setup.poll_at(65).await, vec![]);
}

/// Docked in Amarr, in `ship`.
fn dock_in_amarr(ship: u32) -> impl Fn(&mut FakeCharacter) {
    move |p| {
        wake_in_clone(p);
        p.ship_type_id = ship;
    }
}

/// A failure without a `Retry-After` would pause Arr for a minute. The ship
/// that settles a docked arrival is asked again before that, while the
/// answer still counts.
#[tokio::test]
async fn a_docked_arrival_is_settled_by_asking_again_for_a_ship_that_failed_once() {
    for (ship, respawned) in [(CAPSULE, true), (HERON, false)] {
        let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
        setup.poll_at(0).await;

        setup.sso.update_character(ARR, dock_in_amarr(ship));
        setup.sso.fail_next_ship(ARR, 503);
        assert_eq!(setup.poll_at(5).await, vec![]);
        setup.requested();

        assert_eq!(setup.poll_at(6).await, vec![]);
        assert_eq!(setup.requested(), vec![], "not at once");
        assert_eq!(
            setup.poll_at(8).await,
            vec![setup.jump(5, J1, AMARR, respawned)]
        );
        assert_eq!(setup.requested(), routes(ARR, &["ship"]));
        assert_eq!(setup.status(ARR), CharacterStatus::Ok);
        assert_eq!(setup.poll_at(20).await, vec![], "reported once");
    }
}

/// ESI has to be given up on early enough to ask again within the 5 s in
/// which the ship still tells a jump from a respawn.
#[tokio::test]
async fn a_docked_arrival_is_settled_by_asking_again_for_a_ship_that_timed_out() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    setup.poll_at(27).await;
    setup.poll_at(30).await;
    // The ship read at 30 is still cached at 32, so at 35 only the ship is
    // asked.
    setup.sso.update_character(ARR, dock_in_amarr(HERON));
    assert_eq!(setup.poll_at(32).await, vec![]);

    setup.sso.hang(ARR);
    let polled = tokio::time::timeout(Duration::from_secs(5), setup.poll_at(35)).await;
    assert_eq!(polled, Ok(vec![]), "gave up in time");
    setup.sso.answer_again(ARR);

    assert_eq!(
        setup.poll_at(38).await,
        vec![setup.jump(32, J1, AMARR, false)]
    );
}

/// The one early retry is all there is: then the ship waits a minute, as
/// after any failure, and the arrival is dropped.
#[tokio::test]
async fn a_ship_that_keeps_failing_is_not_asked_again_and_again() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    setup.sso.update_character(ARR, dock_in_amarr(HERON));
    setup.sso.fail_next_ship(ARR, 503);
    setup.sso.fail_next_ship(ARR, 503);
    setup.requested();

    let mut ships = Vec::new();
    for secs in 5..68 {
        assert_eq!(setup.poll_at(secs).await, vec![]);
        let asked = setup.requested().into_iter();
        ships.extend(asked.filter(|(_, route)| route == "ship").map(|_| secs));
    }
    assert_eq!(ships, [5, 8]);
    assert_eq!(setup.status(ARR), setup.failing(5, 68));
    assert_eq!(setup.poll_at(68).await, vec![]);
    assert_eq!(setup.status(ARR), CharacterStatus::Ok);
}

/// ESI said how long to wait, or the pause is for a used-up limit: the ship
/// isn't asked before it ends, even though the arrival is dropped then.
#[tokio::test]
async fn the_ship_is_not_asked_again_early_during_a_pause_esi_asked_for() {
    for (status, retry_after, until) in [
        (503, Some(30), 65),
        (429, Some(30), 65),
        (429, None, 95),
        (420, Some(30), 65),
        // Until the error window resets.
        (420, None, 95),
    ] {
        let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
        setup.poll_at(0).await;
        setup.poll_at(27).await;
        setup.poll_at(30).await;
        setup.sso.update_character(ARR, dock_in_amarr(HERON));
        assert_eq!(setup.poll_at(32).await, vec![]);
        setup.sso.fail_next(ARR, status, retry_after);
        assert_eq!(setup.poll_at(35).await, vec![]);
        setup.requested();

        for secs in 36..until {
            assert_eq!(setup.poll_at(secs).await, vec![]);
        }
        assert_eq!(setup.requested(), vec![], "after a {status}");
        assert_eq!(setup.poll_at(until).await, vec![]);
        assert!(!setup.requested().is_empty(), "after a {status}");
    }
}

/// Few errors are left, or another character has used them up: that pause is
/// everyone's, and outlasts the early retry.
#[tokio::test]
async fn the_ship_is_not_asked_again_early_while_everyone_is_paused() {
    for few_left in [true, false] {
        let setup = Setup::new(&[
            (ARR, FakeCharacter::in_space(J1)),
            (BEE, FakeCharacter::in_space(J1)),
        ])
        .await;
        setup.poll_at(0).await;
        setup.poll_at(27).await;
        setup.poll_at(30).await;
        setup.sso.update_character(ARR, dock_in_amarr(HERON));
        assert_eq!(setup.poll_at(32).await, vec![]);

        setup.sso.fail_next(ARR, 503, None);
        if few_left {
            setup.sso.set_error_limit(5, 20);
        }
        assert_eq!(setup.poll_at(35).await, vec![]);
        // Before Arr's ship would be asked again.
        setup.sso.fail_next(BEE, 420, Some(20));
        assert_eq!(setup.poll_at(37).await, vec![]);
        setup.requested();

        for secs in 38..55 {
            assert_eq!(setup.poll_at(secs).await, vec![]);
        }
        assert_eq!(setup.requested(), vec![]);
    }
}

/// Docked in Jita, in a Heron.
fn docked_in_jita() -> FakeCharacter {
    FakeCharacter {
        station_id: Some(60003760),
        ..FakeCharacter::in_space(JITA)
    }
}

/// The location and ship asked for at each of `times`.
fn location_and_ship_at(times: &[u64]) -> Vec<(u64, String)> {
    let both = |&secs| [(secs, "location".into()), (secs, "ship".into())];
    times.iter().flat_map(both).collect()
}

/// S95: a docked character is otherwise asked where it is every 15 s, and
/// what it flies every 30 s.
#[tokio::test]
async fn after_a_logged_change_a_docked_character_is_asked_as_soon_as_the_caches_allow() {
    let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
    setup.poll_at(0).await;

    // What was asked at 0 is cached until 5.
    setup.logged_at(2, J1);
    assert_eq!(
        setup.asked_between(2, 14).await,
        location_and_ship_at(&[5, 10])
    );

    // The pace ends once ESI names J1.
    setup.sso.update_character(ARR, |p| {
        p.solar_system_id = J1;
        p.station_id = Some(CITADEL);
    });
    assert_eq!(
        setup.asked_between(15, 44).await,
        [location_and_ship_at(&[15]), vec![(30, "location".into())],].concat()
    );
}

/// S95: ESI's answer that a character is offline can be 60 s old.
#[tokio::test]
async fn after_a_logged_change_a_character_shown_offline_is_asked_too() {
    let offline = FakeCharacter {
        online: false,
        ..FakeCharacter::in_space(JITA)
    };
    let setup = Setup::new(&[(ARR, offline)]).await;
    setup.poll_at(0).await;

    setup.logged_at(3, J1);
    assert_eq!(
        setup.asked_between(3, 12).await,
        location_and_ship_at(&[3, 8])
    );
    assert_eq!(setup.status(ARR), CharacterStatus::Offline);
    assert!(!setup.poller.presence(ARR).unwrap().online);

    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    assert_eq!(
        setup.asked_between(13, 59).await,
        location_and_ship_at(&[13])
    );
}

/// E2: ESI never names J1, as when it is down or the log is wrong.
#[tokio::test]
async fn the_faster_pace_after_a_logged_change_ends_after_30_seconds() {
    let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
    setup.poll_at(0).await;

    setup.logged_at(7, J1);
    let fast = location_and_ship_at(&[7, 12, 17, 22, 27, 32]);
    assert_eq!(setup.asked_between(7, 46).await, fast);
    assert!(setup.poller.presence(ARR).unwrap().docked);
    assert_eq!(
        setup.asked_between(47, 59).await,
        vec![(47, "location".into())],
        "15 s after the last time"
    );
}

/// Each logged change gets its own 30 s, and naming the old system again
/// doesn't make them longer.
#[tokio::test]
async fn the_next_logged_change_starts_the_faster_pace_afresh() {
    let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
    setup.poll_at(0).await;

    setup.logged_at(5, J1);
    setup.asked_between(5, 24).await;
    setup.logged_at(25, J2);
    setup.asked_between(25, 44).await;
    setup.logged_at(45, J2);

    assert_eq!(
        setup.asked_between(45, 59).await,
        location_and_ship_at(&[45, 50])
    );
}

/// ESI last saw Arr in Jita, before the log had it leave and come back. That
/// answer doesn't confirm the way back.
#[tokio::test]
async fn an_answer_from_before_a_logged_change_does_not_end_the_faster_pace() {
    let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
    setup.poll_at(0).await;

    setup.logged_at(6, J1);
    setup.logged_at(7, JITA);

    // Nor would the answer of a poll that began earlier, so it doesn't ask.
    assert_eq!(setup.asked_between(6, 6).await, vec![]);
    assert_eq!(setup.asked_between(7, 14).await, location_and_ship_at(&[7]));
}

/// The ship tells whether a held jump was a respawn (H3), so the pace holds
/// until it has been asked after ESI named the system, as well as after the
/// change.
#[tokio::test]
async fn the_faster_pace_holds_until_the_ship_was_asked_after_the_location() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J2))]).await;
    setup.poll_at(0).await;
    setup.poll_at(27).await;
    setup.poll_at(30).await;

    // The location is cached until 32, the ship until 35.
    setup.logged_at(31, J1);
    assert_eq!(
        setup.asked_between(31, 36).await,
        vec![(32, "location".into()), (35, "ship".into())]
    );

    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    assert_eq!(
        setup.asked_between(37, 46).await,
        vec![
            (37, "location".into()),
            (40, "ship".into()),
            (42, "location".into())
        ]
    );
}

/// Asking a docked character sooner than usual leaves no gap in polling.
#[tokio::test]
async fn a_docked_character_asked_sooner_has_its_jump_reported() {
    let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
    setup.poll_at(0).await;

    setup.sso.update_character(ARR, |p| {
        p.solar_system_id = J1;
        p.station_id = None;
    });
    setup.logged_at(12, J1);

    assert_eq!(
        setup.poll_at(12).await,
        vec![setup.jump(12, JITA, J1, false)]
    );
}

/// R1: a poll can hang for as long as its request takes to time out. Telling
/// the poller about a change then doesn't wait, and isn't lost, even if the
/// hanging request turns out to name the system: it was asked before.
#[tokio::test]
async fn a_change_logged_while_a_poll_is_under_way_gets_the_faster_pace() {
    for (esi_names_it, then_asked) in [
        (true, vec![(16, "ship"), (20, "location")]),
        (
            false,
            vec![
                (16, "ship"),
                (20, "location"),
                (21, "ship"),
                (25, "location"),
                (26, "ship"),
            ],
        ),
    ] {
        let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
        setup.poll_at(0).await;

        setup.sso.hang(ARR);
        let logging = async {
            setup.sso.wait_until_hanging(ARR).await;
            setup.logged_at(16, J1);
            if esi_names_it {
                setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
            }
            setup.sso.answer_again(ARR);
        };
        tokio::join!(setup.poll_at(15), logging);

        // The ship was last asked at 0, the location at 15.
        let asked = setup.asked_between(16, 26).await;
        let asked: Vec<_> = asked.iter().map(|(at, r)| (*at, r.as_str())).collect();
        assert_eq!(asked, then_asked);
    }
}

/// The poll under way finds what the log said before, and that must not end
/// the pace for what it says now.
#[tokio::test]
async fn a_poll_that_confirms_one_logged_change_leaves_the_next_one_alone() {
    let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
    setup.poll_at(0).await;

    setup.logged_at(5, J1);
    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    setup.sso.hang(ARR);
    let logging = async {
        setup.sso.wait_until_hanging(ARR).await;
        setup.logged_at(6, J2);
        setup.sso.answer_again(ARR);
    };
    tokio::join!(setup.poll_at(5), logging);

    assert_eq!(
        setup.asked_between(6, 14).await,
        location_and_ship_at(&[10])
    );
}

/// S96: neither the change that ran into the pause nor one logged during it
/// is asked about before it ends. A 420 pauses everyone.
#[tokio::test]
async fn after_a_logged_change_nothing_is_asked_before_a_pause_ends() {
    for (fails, status) in [(ARR, 429), (ARR, 420), (BEE, 420), (ARR, 503)] {
        for online in [true, false] {
            let arr = FakeCharacter {
                online,
                ..docked_in_jita()
            };
            let bee = FakeCharacter::in_space(JITA);
            let setup = Setup::new(&[(ARR, arr), (BEE, bee)]).await;
            setup.poll_at(0).await;

            setup.logged_at(4, J1);
            setup.sso.fail_next(fails, status, Some(15));
            setup.poll_at(5).await;
            setup.logged_at(8, J2);

            let paused = setup.asked_between(6, 19).await;
            assert_eq!(paused, vec![], "{status} for {fails}");
            let resumed = setup.asked_between(20, 24).await;
            assert_eq!(resumed, location_and_ship_at(&[20]), "{status} for {fails}");
        }
    }
}

/// S96: few errors are left, though every answer is good.
#[tokio::test]
async fn after_a_logged_change_nothing_is_asked_while_few_errors_are_left() {
    let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
    setup.poll_at(0).await;

    setup.logged_at(5, J1);
    setup.sso.set_error_limit(5, 12);
    assert_eq!(
        setup.asked_between(5, 16).await,
        vec![(5, "location".into())]
    );
    setup.sso.set_error_limit(100, 60);
    assert_eq!(
        setup.asked_between(17, 21).await,
        location_and_ship_at(&[17])
    );
}

/// The times at which `route` was asked for, from what
/// [`Setup::asked_between`] returns.
fn times_of(route: &str, asked: &[(u64, String)]) -> Vec<u64> {
    let asked = asked.iter().filter(|(_, asked)| asked == route);
    asked.map(|(at, _)| *at).collect()
}

/// The times at which a location was asked for.
fn locations(asked: Vec<(u64, String)>) -> Vec<u64> {
    times_of("location", &asked)
}

/// A failure without a `Retry-After` used to pause Arr for a minute, and
/// what followed was a gap. A retry on time by the gap rule leaves none.
#[tokio::test]
async fn a_jump_is_reported_after_one_failed_location_request() {
    for (before, due) in [(FakeCharacter::in_space(JITA), 5), (docked_in_jita(), 15)] {
        let setup = Setup::new(&[(ARR, before)]).await;
        setup.poll_at(0).await;

        setup.sso.fail_next_location(ARR, 503);
        assert_eq!(setup.poll_at(due).await, vec![]);
        assert!(matches!(
            setup.status(ARR),
            CharacterStatus::EsiError { .. }
        ));
        setup.sso.update_character(ARR, |p| {
            p.solar_system_id = J1;
            p.station_id = None;
        });

        setup.requested();
        assert_eq!(setup.poll_at(due + 1).await, vec![]);
        assert_eq!(setup.requested(), vec![], "not at once");
        assert_eq!(
            setup.poll_at(due + 2).await,
            vec![setup.jump(due + 2, JITA, J1, false)]
        );
        assert_eq!(setup.status(ARR), CharacterStatus::Ok);
    }
}

/// ESI has to be given up on early enough for the retry to be on time.
#[tokio::test]
async fn a_jump_is_reported_after_a_location_request_that_timed_out() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;

    setup.sso.hang(ARR);
    let polled = tokio::time::timeout(Duration::from_secs(5), setup.poll_at(5)).await;
    assert_eq!(polled, Ok(vec![]), "gave up in time");
    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    setup.sso.answer_again(ARR);

    assert_eq!(setup.poll_at(8).await, vec![setup.jump(8, JITA, J1, false)]);
}

/// The retries don't change what a gap is: 10 s after an answer in space the
/// next one is late.
#[tokio::test]
async fn a_change_of_system_after_several_failed_location_requests_is_not_a_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;

    setup.sso.fail_next_location(ARR, 503);
    setup.sso.fail_next_location(ARR, 503);
    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    for secs in 5..=20 {
        assert_eq!(setup.poll_at(secs).await, vec![]);
    }
    assert_eq!(
        setup.poller.presence(ARR).unwrap().solar_system_id,
        Some(J1)
    );
}

#[tokio::test]
async fn the_pauses_grow_to_a_minute_while_the_location_keeps_failing() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;

    setup.sso.set_routes_down(&["location"]);
    assert_eq!(
        locations(setup.asked_between(5, 160).await),
        [5, 7, 15, 35, 95, 155]
    );

    // An answer makes the next failure a first one again.
    setup.sso.set_routes_down(&[]);
    assert_eq!(locations(setup.asked_between(161, 220).await), [215, 220]);
    setup.sso.set_routes_down(&["location"]);
    assert_eq!(locations(setup.asked_between(221, 234).await), [225, 227]);
}

/// ESI said how long to wait, or it is no fault that might soon be over.
#[tokio::test]
async fn a_location_refused_or_to_be_asked_later_is_not_asked_again_early() {
    for (status, retry_after, until) in [
        (503, Some(30), 35),
        (429, Some(30), 35),
        (429, None, 65),
        (420, Some(30), 35),
        (404, None, 65),
    ] {
        let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
        setup.poll_at(0).await;
        setup.sso.fail_next(ARR, status, retry_after);
        setup.poll_at(5).await;

        let paused = setup.asked_between(6, until - 1).await;
        assert_eq!(paused, vec![], "after a {status}");
        let resumed = setup.asked_between(until, until).await;
        assert_eq!(locations(resumed), [until], "after a {status}");
    }
}

/// What fails waits by itself: Arr is still asked where it is, so a jump in
/// that minute isn't lost.
#[tokio::test]
async fn a_jump_is_reported_while_a_ship_or_online_request_that_failed_waits() {
    for (route, due) in [("ship", 30), ("online", 60)] {
        let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
        setup.asked_between(0, due - 1).await;

        setup.sso.set_routes_down(&[route]);
        assert_eq!(setup.poll_at(due).await, vec![]);
        let waits = setup.failing(due, due + 60);
        assert_eq!(setup.status(ARR), waits);
        setup.sso.set_routes_down(&[]);

        let asked = setup.asked_between(due + 1, due + 19).await;
        assert!(times_of(route, &asked).is_empty(), "{route} waits");
        assert_eq!(locations(asked), [due + 5, due + 10, due + 15]);
        assert_eq!(setup.status(ARR), waits);

        setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
        let jumps = setup.poll_at(due + 20).await;
        assert_eq!(jumps, vec![setup.jump(due + 20, JITA, J1, false)]);
        let presence = setup.poller.presence(ARR).unwrap();
        assert_eq!(
            (presence.solar_system_id, presence.online),
            (Some(J1), true)
        );

        let asked = setup.asked_between(due + 21, due + 60).await;
        assert_eq!(times_of(route, &asked), [due + 60]);
        assert_eq!(setup.status(ARR), CharacterStatus::Ok);
    }
}

/// The same if ESI hangs: it is given up on early enough for the next
/// location to be on time, at the first try and at the next.
#[tokio::test]
async fn a_jump_is_reported_after_a_ship_request_that_timed_out() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    let mut system = JITA;
    for due in [30, 90] {
        // The location is cached until 2 s after the ship is due.
        setup.poll_at(due - 8).await;
        setup.poll_at(due - 3).await;
        setup.sso.hang(ARR);
        let polled = tokio::time::timeout(Duration::from_secs(7), setup.poll_at(due)).await;
        assert_eq!(polled, Ok(vec![]), "gave up in time");
        setup.sso.answer_again(ARR);
        assert_eq!(setup.status(ARR), setup.failing(due, due + 60));

        let next = if system == JITA { J1 } else { J2 };
        setup
            .sso
            .update_character(ARR, |p| p.solar_system_id = next);
        let jumps = setup.poll_at(due + 7).await;
        assert_eq!(jumps, vec![setup.jump(due + 7, system, next, false)]);
        system = next;
    }
}

/// Characters are asked about one after another, so several requests that
/// hang must not add up to a gap for all of them.
#[tokio::test]
async fn ship_requests_that_hang_for_every_character_leave_the_locations_on_time() {
    let fleet: Vec<_> = [ARR, BEE, BEE + 1, BEE + 2, BEE + 3]
        .map(|id| (id, FakeCharacter::in_space(JITA)))
        .into();
    let setup = Setup::new(&fleet).await;
    setup.poll_at(0).await;
    setup.poll_at(27).await;

    fleet.iter().for_each(|(id, _)| setup.sso.hang(*id));
    let polled = tokio::time::timeout(Duration::from_secs(7), setup.poll_at(30)).await;
    assert_eq!(polled, Ok(vec![]), "gave up in time");
    for (id, _) in &fleet {
        setup.sso.update_character(*id, |p| p.solar_system_id = J1);
        setup.sso.answer_again(*id);
    }

    assert_eq!(setup.poll_at(37).await.len(), fleet.len());
    // The ship of the one that was given up on waits.
    let ok = |id: &u64| setup.status(*id) == CharacterStatus::Ok;
    assert_eq!(fleet.iter().filter(|(id, _)| ok(id)).count(), 4);
}

/// Without its online status Arr counts as online for as long as it was last
/// known to be.
#[tokio::test]
async fn jumps_are_reported_however_long_the_online_status_keeps_failing() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    setup.sso.set_routes_down(&["online"]);

    let mut from = JITA;
    for minute in 1..=10 {
        let asked = setup.asked_between(60 * minute, 60 * minute + 54).await;
        assert_eq!(times_of("online", &asked), [60 * minute]);
        let every_5_s: Vec<_> = (0..11).map(|n| 60 * minute + 5 * n).collect();
        assert_eq!(locations(asked), every_5_s);

        let to = if from == J1 { J2 } else { J1 };
        setup.sso.update_character(ARR, |p| p.solar_system_id = to);
        let at = 60 * minute + 55;
        assert_eq!(
            setup.poll_at(at).await,
            vec![setup.jump(at, from, to, false)]
        );
        assert!(setup.poller.presence(ARR).unwrap().online);
        assert_eq!(
            setup.status(ARR),
            setup.failing(60 * minute, 60 * minute + 60)
        );
        from = to;
    }
}

/// Arr logs off while its online status can't be read. Once it can, Arr is
/// offline as ever: where it is asked for only after the next login, and a
/// change of system in between is a gap.
#[tokio::test]
async fn a_character_found_offline_after_its_online_status_failed_has_no_jump_made_up() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    setup.sso.set_routes_down(&["online"]);
    setup.asked_between(1, 199).await;
    setup.sso.update_character(ARR, |p| p.online = false);
    setup.asked_between(200, 239).await;

    setup.sso.set_routes_down(&[]);
    let asked = setup.asked_between(240, 299).await;
    assert_eq!(asked, vec![(240, "online".into())]);
    assert_eq!(setup.status(ARR), CharacterStatus::Offline);
    assert!(!setup.poller.presence(ARR).unwrap().online);

    setup.sso.update_character(ARR, |p| {
        p.online = true;
        p.solar_system_id = J1;
    });
    for secs in 300..=320 {
        assert_eq!(setup.poll_at(secs).await, vec![]);
    }
    assert_eq!(setup.status(ARR), CharacterStatus::Ok);
}

/// Arr logs off and on again, and none of it shows in its online status.
/// It is where it was, and only what it does next is a jump.
#[tokio::test]
async fn a_login_unseen_while_the_online_status_failed_makes_no_jump() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    setup.sso.set_routes_down(&["online"]);
    for secs in 1..240 {
        setup
            .sso
            .update_character(ARR, |p| p.online = !(100..200).contains(&secs));
        assert_eq!(setup.poll_at(secs).await, vec![]);
    }

    setup.sso.set_routes_down(&[]);
    for secs in 240..260 {
        assert_eq!(setup.poll_at(secs).await, vec![]);
    }
    assert_eq!(setup.status(ARR), CharacterStatus::Ok);
    setup.sso.update_character(ARR, |p| p.solar_system_id = J1);
    assert_eq!(
        setup.poll_at(260).await,
        vec![setup.jump(260, JITA, J1, false)]
    );
}

#[tokio::test]
async fn a_character_not_known_to_be_online_is_not_asked_where_it_is() {
    for polled_before in [true, false] {
        let offline = FakeCharacter {
            online: false,
            ..FakeCharacter::in_space(JITA)
        };
        let setup = Setup::new(&[(ARR, offline)]).await;
        if polled_before {
            setup.poll_at(0).await;
        }
        setup.sso.set_routes_down(&["online"]);

        let asked = setup.asked_between(60, 179).await;
        let online = |secs| (secs, "online".to_string());
        assert_eq!(asked, [online(60), online(120)]);
        assert_eq!(setup.status(ARR), setup.failing(60, 180));
        assert_eq!(setup.poller.presence(ARR).is_some(), polled_before);
    }
}

/// What ESI asks for, or refuses, covers all of Arr's requests, whichever it
/// answered.
#[tokio::test]
async fn a_ship_or_online_request_refused_or_to_be_made_later_pauses_the_location() {
    for (status, retry_after, until) in [
        (503, Some(20), 20),
        (429, Some(20), 20),
        (429, None, 60),
        (420, Some(20), 20),
        (403, None, 60),
    ] {
        // Only the ship is due at 30, and the online status is asked first
        // at 60.
        for (due, before) in [(30, &[0, 27][..]), (60, &[0, 30, 55])] {
            let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
            for &secs in before {
                setup.poll_at(secs).await;
            }
            setup.sso.fail_next(ARR, status, retry_after);
            let failed = setup.asked_between(due, due).await;
            assert_eq!(failed.len(), 1, "{failed:?}");
            assert_eq!(locations(failed), Vec::<u64>::new());

            let paused = setup.asked_between(due + 1, due + until - 1).await;
            assert_eq!(paused, vec![], "after a {status} at {due}");
            let resumed = setup.asked_between(due + until, due + until).await;
            assert_eq!(locations(resumed), [due + until]);
        }
    }
}

/// A docked arrival can't wait for a minute to be over that began before it,
/// and has its early retry all the same.
#[tokio::test]
async fn a_docked_arrival_is_settled_while_the_ship_waits_after_a_failure() {
    for fails_again in [false, true] {
        for (ship, respawned) in [(CAPSULE, true), (HERON, false)] {
            let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
            setup.asked_between(0, 29).await;
            setup.sso.fail_next_ship(ARR, 503);
            setup.asked_between(30, 39).await;

            setup.sso.update_character(ARR, dock_in_amarr(ship));
            let jump = setup.jump(40, J1, AMARR, respawned);
            if fails_again {
                setup.sso.fail_next_ship(ARR, 503);
                assert_eq!(setup.poll_at(40).await, vec![]);
                assert_eq!(setup.poll_at(43).await, vec![jump]);
            } else {
                assert_eq!(setup.poll_at(40).await, vec![jump]);
            }
            assert_eq!(setup.status(ARR), CharacterStatus::Ok);
        }
    }
}

/// At the faster pace the location is due again before the ship is retried.
/// It waits, or it would show Arr's next jump before this one is settled.
#[tokio::test]
async fn jumps_are_reported_in_order_when_the_ship_of_a_docked_arrival_failed() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    setup.poll_at(27).await;
    setup.poll_at(30).await;
    // The location is cached until 37, the ship until 35.
    setup.logged_at(31, J2);
    setup.sso.update_character(ARR, dock_in_amarr(HERON));
    assert_eq!(setup.poll_at(32).await, vec![]);
    setup.sso.fail_next_ship(ARR, 503);
    assert_eq!(setup.poll_at(35).await, vec![]);

    setup.sso.update_character(ARR, |p| {
        p.solar_system_id = J2;
        p.station_id = None;
    });
    assert_eq!(setup.poll_at(37).await, vec![]);
    assert_eq!(
        setup.poll_at(38).await,
        vec![
            setup.jump(32, J1, AMARR, false),
            setup.jump(38, AMARR, J2, false)
        ]
    );
}

/// The ship settles a held jump (H3), so after a logged change it is retried
/// early, without holding up the location, and asked in the last 10 s.
#[tokio::test]
async fn after_a_logged_change_a_ship_that_fails_is_retried_early_and_alone() {
    let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
    setup.poll_at(0).await;
    setup.logged_at(5, J1);
    setup.sso.set_routes_down(&["ship"]);

    let asked = setup.asked_between(5, 34).await;
    assert_eq!(times_of("ship", &asked), [5, 7, 15, 25, 27]);
    assert_eq!(locations(asked), [5, 10, 15, 20, 25, 30]);
}

/// A failed token refresh concerns every request, also while the ship waits
/// alone.
#[tokio::test]
async fn nothing_is_asked_without_an_access_token_while_the_ship_waits() {
    let setup = Setup::new(&[]).await;
    // Every use refreshes.
    setup.sso.set_access_token_lifetime(1);
    let arr = FakeCharacter::in_space(JITA);
    setup.sso.set_character(ARR, arr);
    setup.sso.will_log_in(ARR, "Arr Glarks");
    setup.characters.login().await.unwrap();
    setup.sso.fail_next_ship(ARR, 503);
    setup.poll_at(0).await;

    setup.sso.set_down(true);
    setup.poll_at(5).await;
    let failing = setup.status(ARR);
    assert!(
        matches!(failing, CharacterStatus::EsiError { .. }),
        "{failing:?}"
    );
    // By then the refresh would work again, but isn't tried yet.
    setup.sso.set_down(false);
    assert_eq!(setup.asked_between(6, 50).await, vec![]);
    assert_eq!(setup.status(ARR), failing);
    assert_eq!(locations(setup.asked_between(100, 100).await), [100]);
}

/// ESI counts 100 errors a minute for all characters together. With 30
/// online, four tries each in the first minute would use them up.
#[tokio::test]
async fn an_outage_with_many_characters_online_does_not_use_up_the_error_limit() {
    let fleet: Vec<_> = (0..30)
        .map(|n| (BEE + n, FakeCharacter::in_space(JITA)))
        .collect();
    // At 5 the location is due, at 60 everything is.
    for (logged, down_from) in [(false, 5), (true, 5), (false, 60), (true, 60)] {
        let setup = Setup::new(&fleet).await;
        setup.poll_at(0).await;
        setup.poll_at(down_from - 5).await;
        setup.requested();

        setup.sso.set_routes_down(&["location", "online", "ship"]);
        if logged {
            for (id, _) in &fleet {
                let at = setup.start + Duration::from_secs(down_from);
                setup.poller.ask_soon(*id, Some(J1), at);
            }
        }
        for minute in 0..3 {
            for secs in 0..60 {
                setup.poll_at(down_from + 60 * minute + secs).await;
            }
            let failed = setup.requested().len();
            // 20 until it counts as an outage, then one for each character,
            // and one more for each logged change.
            let most = if logged && minute == 0 { 80 } else { 50 };
            assert!(failed <= most, "{failed} in minute {minute}");
        }
    }
}

/// ESI is silent about a held jump if no location asked for in the last 10 s
/// of its 30 is answered (after H7), so a pause must not cover them, whether
/// it began before the change or after, and whatever failed.
#[tokio::test]
async fn failures_leave_a_location_to_be_asked_in_the_last_10_seconds_of_the_faster_pace() {
    let routes: [&[&str]; 4] = [
        &["location", "online", "ship"],
        &["location"],
        &["online"],
        &["ship"],
    ];
    for down in routes {
        for logged in (1..=100).step_by(2) {
            let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
            setup.poll_at(0).await;
            setup.sso.set_routes_down(down);
            setup.asked_between(1, logged - 1).await;
            setup.logged_at(logged, J1);

            let asked = locations(setup.asked_between(logged, logged + 29).await);
            assert!(
                asked.iter().any(|&at| at >= logged + 20),
                "{down:?} down, logged at {logged}: {asked:?}"
            );
        }
    }
}

/// S96: a pause that ESI asked for covers those 10 s too.
#[tokio::test]
async fn a_pause_esi_asked_for_outlasts_the_faster_pace() {
    for (status, retry_after) in [
        (503, Some(60)),
        (429, Some(60)),
        (429, None),
        (420, Some(60)),
    ] {
        let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
        setup.poll_at(0).await;
        setup.logged_at(5, J1);
        setup.sso.fail_next(ARR, status, retry_after);
        setup.poll_at(5).await;

        let paused = setup.asked_between(6, 64).await;
        assert_eq!(paused, vec![], "after a {status}");
    }
}

/// One more failure in those last 10 s doesn't leave ESI silent either.
#[tokio::test]
async fn a_location_that_fails_late_in_the_faster_pace_is_asked_again_in_time() {
    let setup = Setup::new(&[(ARR, docked_in_jita())]).await;
    setup.poll_at(0).await;
    setup.sso.set_routes_down(&["location", "online", "ship"]);
    // Asked at 15, 17, 25 and 45, so the next would be at 105.
    setup.asked_between(1, 49).await;
    setup.logged_at(50, J1);
    assert_eq!(locations(setup.asked_between(50, 70).await), [70]);

    setup.sso.set_routes_down(&[]);
    assert_eq!(locations(setup.asked_between(71, 75).await), [72]);
}

/// Characters are asked about one after another, so all that hang together
/// must not take up the last 10 s of one's faster pace: here a second try for
/// each, which has more time than the first.
#[tokio::test]
async fn hanging_requests_are_given_up_on_sooner_while_a_logged_change_is_asked_about() {
    let fleet = [ARR, BEE, BEE + 1].map(|id| (id, FakeCharacter::in_space(JITA)));
    let setup = Setup::new(&fleet).await;
    setup.poll_at(0).await;
    setup.logged_at(5, J1);
    setup.sso.set_routes_down(&["location"]);
    setup.poll_at(5).await;

    fleet.iter().for_each(|(id, _)| setup.sso.hang(*id));
    let second = tokio::time::timeout(Duration::from_secs(12), setup.poll_at(7)).await;
    assert_eq!(second, Ok(vec![]), "gave up in time");
}

/// ESI answering slowly is not ESI failing: once it has been seen to be
/// slow, it gets the time it needs at the first try.
#[tokio::test]
async fn an_esi_that_answers_slowly_is_not_given_up_on_every_time() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(JITA))]).await;
    setup.poll_at(0).await;
    let slowly = async |secs| {
        setup.sso.hang(ARR);
        let answering = async {
            setup.sso.wait_until_hanging(ARR).await;
            tokio::time::sleep(Duration::from_millis(2500)).await;
            setup.sso.answer_again(ARR);
        };
        tokio::join!(setup.poll_at(secs), answering);
    };

    slowly(5).await;
    assert!(matches!(
        setup.status(ARR),
        CharacterStatus::EsiError { .. }
    ));
    for secs in [7, 12, 17] {
        slowly(secs).await;
        assert_eq!(setup.status(ARR), CharacterStatus::Ok, "at {secs}");
    }
}
