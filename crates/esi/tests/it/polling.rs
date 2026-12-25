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

    assert_eq!(
        setup.status(ARR),
        CharacterStatus::EsiError {
            retry_at: setup.millis_at(30)
        }
    );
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

    let paused = CharacterStatus::EsiError {
        retry_at: setup.millis_at(40),
    };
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

    assert_eq!(
        setup.status(ARR),
        CharacterStatus::EsiError {
            retry_at: setup.millis_at(60)
        }
    );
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

/// The one early retry is all there is: then Arr waits a minute, as after
/// any failure, and the arrival is dropped.
#[tokio::test]
async fn a_ship_that_keeps_failing_is_not_asked_again_and_again() {
    let setup = Setup::new(&[(ARR, FakeCharacter::in_space(J1))]).await;
    setup.poll_at(0).await;
    setup.sso.update_character(ARR, dock_in_amarr(HERON));
    setup.sso.fail_next_ship(ARR, 503);
    setup.sso.fail_next_ship(ARR, 503);
    setup.requested();

    for secs in 5..68 {
        assert_eq!(setup.poll_at(secs).await, vec![]);
    }
    assert_eq!(
        setup.requested(),
        routes(ARR, &["location", "ship", "ship"])
    );
    assert_eq!(
        setup.status(ARR),
        CharacterStatus::EsiError {
            retry_at: setup.millis_at(68)
        }
    );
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
