//! ESI's public routes against the fake: characters' corporations and
//! alliances, and names for corporations and alliances.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use polarized_esi::fake::{
    AFFILIATION_CACHE, FakeCategory, FakeCharacter, FakeSso, MemoryKeychain,
};
use polarized_esi::{
    Affiliation, COMPATIBILITY_DATE, CharacterStatus, Characters, Entity, EntityKind, Poller,
    PublicEsiError, USER_AGENT,
};

const ARR: u64 = 2112625428;
const BEE: u64 = 90000001;
const CORP: u32 = 98000001;
const OTHER_CORP: u32 = 98000002;
const ALLIANCE: u32 = 99000001;

async fn setup() -> (FakeSso, Poller) {
    let sso = FakeSso::start().await;
    let poller = Poller::new(sso.esi_config());
    (sso, poller)
}

#[tokio::test]
async fn affiliations_come_from_one_public_post_with_the_user_agent_and_compatibility_date() {
    let (sso, poller) = setup().await;
    sso.set_affiliation(ARR, CORP, Some(ALLIANCE));
    sso.set_affiliation(BEE, OTHER_CORP, None);
    let now = SystemTime::now();

    let found = poller.affiliations(&[ARR, BEE], now).await.unwrap();

    assert_eq!(
        found.found,
        vec![
            Affiliation {
                character_id: ARR,
                corporation_id: CORP,
                alliance_id: Some(ALLIANCE),
            },
            Affiliation {
                character_id: BEE,
                corporation_id: OTHER_CORP,
                alliance_id: None,
            },
        ]
    );
    assert!(found.invalid.is_empty());
    let expires = found.expires.expect("ESI sent Expires");
    let cache = expires.duration_since(now).unwrap();
    assert!(cache.abs_diff(Duration::from_secs(AFFILIATION_CACHE)) <= Duration::from_secs(1));
    let requests = sso.public_requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/characters/affiliation");
    assert_eq!(requests[0].ids(), vec![ARR, BEE]);
    assert_eq!(requests[0].header("user-agent"), Some(USER_AGENT));
    assert_eq!(
        requests[0].header("x-compatibility-date"),
        Some(COMPATIBILITY_DATE)
    );
    assert_eq!(requests[0].header("authorization"), None);
}

#[tokio::test]
async fn on_a_400_each_id_is_looked_up_on_its_own() {
    let (sso, poller) = setup().await;
    sso.set_affiliation(ARR, CORP, Some(ALLIANCE));
    // BEE is unknown to ESI, so a batch holding it is a 400.

    let found = poller
        .affiliations(&[ARR, BEE], SystemTime::now())
        .await
        .unwrap();

    assert_eq!(
        found.found,
        vec![Affiliation {
            character_id: ARR,
            corporation_id: CORP,
            alliance_id: Some(ALLIANCE),
        }]
    );
    assert_eq!(found.invalid, vec![BEE]);
    let batches: Vec<Vec<u64>> = sso.public_requests().iter().map(|r| r.ids()).collect();
    assert_eq!(batches, vec![vec![ARR, BEE], vec![ARR], vec![BEE]]);
}

#[tokio::test]
async fn more_than_1000_ids_go_in_requests_of_1000() {
    let (sso, poller) = setup().await;
    let ids: Vec<u64> = (1..=1500).collect();
    for id in &ids {
        sso.set_affiliation(*id, CORP, None);
    }

    let found = poller.affiliations(&ids, SystemTime::now()).await.unwrap();

    assert_eq!(found.found.len(), 1500);
    let sizes: Vec<usize> = sso
        .public_requests()
        .iter()
        .map(|r| r.ids().len())
        .collect();
    assert_eq!(sizes, vec![1000, 500]);
}

#[tokio::test]
async fn an_unreachable_esi_is_an_error() {
    let (sso, poller) = setup().await;
    sso.set_affiliation(ARR, CORP, None);
    sso.set_public_down(true);

    let result = poller.affiliations(&[ARR], SystemTime::now()).await;

    assert!(matches!(result, Err(PublicEsiError::Unreachable { .. })));
}

#[tokio::test]
async fn a_420_pauses_public_lookups_until_the_error_window_resets() {
    let (sso, poller) = setup().await;
    sso.set_affiliation(ARR, CORP, None);
    sso.fail_next_public(420);
    let now = SystemTime::now();

    let first = poller.affiliations(&[ARR], now).await;
    let during = poller
        .affiliations(&[ARR], now + Duration::from_secs(30))
        .await;
    let after = poller
        .affiliations(&[ARR], now + Duration::from_secs(61))
        .await;

    assert!(matches!(first, Err(PublicEsiError::Unreachable { .. })));
    assert!(matches!(during, Err(PublicEsiError::Unreachable { .. })));
    assert_eq!(after.unwrap().found.len(), 1);
    assert_eq!(
        sso.public_requests().len(),
        2,
        "nothing is asked while paused"
    );
}

#[tokio::test]
async fn few_errors_left_pauses_public_lookups() {
    let (sso, poller) = setup().await;
    sso.set_affiliation(ARR, CORP, None);
    sso.set_error_limit(5, 20);
    let now = SystemTime::now();

    poller.affiliations(&[ARR], now).await.unwrap();
    let during = poller
        .affiliations(&[ARR], now + Duration::from_secs(10))
        .await;

    assert!(matches!(during, Err(PublicEsiError::Unreachable { .. })));
    assert_eq!(sso.public_requests().len(), 1);
}

#[tokio::test]
async fn names_come_from_universe_names() {
    let (sso, poller) = setup().await;
    sso.set_name(CORP.into(), FakeCategory::Corporation, "Hole Dwellers");
    sso.set_name(ALLIANCE.into(), FakeCategory::Alliance, "Deep Space");

    let names = poller.names(&[CORP, ALLIANCE]).await.unwrap();

    assert_eq!(
        names,
        vec![
            Entity {
                id: CORP,
                kind: EntityKind::Corporation,
                name: "Hole Dwellers".into(),
            },
            Entity {
                id: ALLIANCE,
                kind: EntityKind::Alliance,
                name: "Deep Space".into(),
            },
        ]
    );
    assert_eq!(sso.public_requests()[0].path, "/universe/names");
}

#[tokio::test]
async fn characters_are_named_too() {
    let (sso, poller) = setup().await;
    let arr = u32::try_from(ARR).unwrap();
    sso.set_name(ARR, FakeCategory::Character, "Arr Glarks");

    let names = poller.names(&[arr]).await.unwrap();

    assert_eq!(
        names,
        vec![Entity {
            id: arr,
            kind: EntityKind::Character,
            name: "Arr Glarks".into(),
        }]
    );
}

#[tokio::test]
async fn an_exact_name_resolves_to_a_corporation_alliance_or_character() {
    let (sso, poller) = setup().await;
    sso.set_name(CORP.into(), FakeCategory::Corporation, "Hole Dwellers");
    sso.set_name(ALLIANCE.into(), FakeCategory::Alliance, "Deep Space");
    sso.set_name(ARR, FakeCategory::Character, "Arr Glarks");

    let corp = poller.resolve_name("Hole Dwellers").await.unwrap();
    let alliance = poller.resolve_name("Deep Space").await.unwrap();
    let character = poller.resolve_name("Arr Glarks").await.unwrap();
    let unknown = poller.resolve_name("Hole Dweller").await.unwrap();

    assert_eq!(
        corp,
        vec![Entity {
            id: CORP,
            kind: EntityKind::Corporation,
            name: "Hole Dwellers".into(),
        }]
    );
    assert_eq!(
        alliance,
        vec![Entity {
            id: ALLIANCE,
            kind: EntityKind::Alliance,
            name: "Deep Space".into(),
        }]
    );
    assert_eq!(
        character,
        vec![Entity {
            id: u32::try_from(ARR).unwrap(),
            kind: EntityKind::Character,
            name: "Arr Glarks".into(),
        }]
    );
    assert!(unknown.is_empty());
    assert_eq!(sso.public_requests()[0].path, "/universe/ids");
}

// The control routes another process (the end-to-end tests) steers the
// fake's public routes with.

/// Posts `form` to the fake's control route `path`, and returns its status
/// and body.
async fn steer(sso: &FakeSso, path: &str, form: &[(&str, &str)]) -> (u16, serde_json::Value) {
    let response = reqwest::Client::new()
        .post(sso.url().join(path).unwrap())
        .form(form)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap())
}

#[tokio::test]
async fn the_affiliation_route_moves_a_character_to_a_corporation_and_alliance() {
    let (sso, poller) = setup().await;
    let arr = ARR.to_string();
    let corp = CORP.to_string();
    let alliance = ALLIANCE.to_string();
    let bee = BEE.to_string();
    let other_corp = OTHER_CORP.to_string();

    let with_alliance = [
        ("id", arr.as_str()),
        ("corporation", corp.as_str()),
        ("alliance", alliance.as_str()),
    ];
    assert_eq!(steer(&sso, "fake/affiliation", &with_alliance).await.0, 200);
    let without = [("id", bee.as_str()), ("corporation", other_corp.as_str())];
    assert_eq!(steer(&sso, "fake/affiliation", &without).await.0, 200);
    let found = poller
        .affiliations(&[ARR, BEE], SystemTime::now())
        .await
        .unwrap();

    assert_eq!(
        found.found,
        vec![
            Affiliation {
                character_id: ARR,
                corporation_id: CORP,
                alliance_id: Some(ALLIANCE),
            },
            Affiliation {
                character_id: BEE,
                corporation_id: OTHER_CORP,
                alliance_id: None,
            },
        ]
    );
}

#[tokio::test]
async fn the_name_route_names_an_id_for_universe_names_and_ids() {
    let (sso, poller) = setup().await;
    let corp = CORP.to_string();
    let alliance = ALLIANCE.to_string();

    for (id, category) in [(&corp, "corporation"), (&alliance, "alliance")] {
        let form = [
            ("id", id.as_str()),
            ("category", category),
            ("name", "Holes"),
        ];
        assert_eq!(steer(&sso, "fake/name", &form).await.0, 200);
    }
    let named = poller.names(&[CORP, ALLIANCE]).await.unwrap();
    let resolved = poller.resolve_name("Holes").await.unwrap();

    let both = vec![
        Entity {
            id: CORP,
            kind: EntityKind::Corporation,
            name: "Holes".into(),
        },
        Entity {
            id: ALLIANCE,
            kind: EntityKind::Alliance,
            name: "Holes".into(),
        },
    ];
    assert_eq!(named, both);
    assert_eq!(resolved, both, "one name, given to two IDs, matches both");
}

#[tokio::test]
async fn the_name_route_names_a_character_too() {
    let (sso, poller) = setup().await;
    let bee = BEE.to_string();

    let form = [
        ("id", bee.as_str()),
        ("category", "character"),
        ("name", "Bee"),
    ];
    assert_eq!(steer(&sso, "fake/name", &form).await.0, 200);
    let named = poller.names(&[BEE as u32]).await.unwrap();

    assert_eq!(
        named,
        vec![Entity {
            id: BEE as u32,
            kind: EntityKind::Character,
            name: "Bee".into(),
        }]
    );
}

#[tokio::test]
async fn the_public_down_route_takes_the_public_routes_down_and_back_up() {
    let (sso, poller) = setup().await;
    sso.set_affiliation(ARR, CORP, None);

    assert_eq!(
        steer(&sso, "fake/public-down", &[("down", "true")]).await.0,
        200
    );
    let down = poller.affiliations(&[ARR], SystemTime::now()).await;
    assert_eq!(
        steer(&sso, "fake/public-down", &[("down", "false")])
            .await
            .0,
        200
    );
    let up = poller.affiliations(&[ARR], SystemTime::now()).await;

    assert!(matches!(down, Err(PublicEsiError::Unreachable { .. })));
    assert_eq!(up.unwrap().found.len(), 1);
}

#[tokio::test]
async fn the_characters_down_route_takes_the_routes_about_a_character_down_and_back_up() {
    let (sso, poller) = setup().await;
    let characters = Characters::new(
        sso.config(),
        Arc::new(MemoryKeychain::default()),
        Arc::new(sso.browser()),
        vec![],
    );
    sso.set_character(ARR, FakeCharacter::in_space(30000142));
    sso.will_log_in(ARR, "Arr Glarks");
    characters.login().await.unwrap();
    let now = SystemTime::now();

    for (down, secs) in [("true", 0), ("false", 60)] {
        let steered = steer(&sso, "fake/characters-down", &[("down", down)]).await;
        assert_eq!(steered.0, 200);
        poller
            .poll(&characters, now + Duration::from_secs(secs))
            .await;
        let failing = matches!(
            characters.list()[0].status,
            CharacterStatus::EsiError { .. }
        );
        assert_eq!(failing, down == "true", "down: {down}");
    }
}

#[tokio::test]
async fn a_control_route_refuses_a_bad_parameter_with_why() {
    let (sso, _poller) = setup().await;
    let corp = CORP.to_string();

    let cases = [
        (
            "fake/affiliation",
            vec![("id", "x"), ("corporation", corp.as_str())],
            "no valid id",
        ),
        (
            "fake/affiliation",
            vec![
                ("id", "1"),
                ("corporation", corp.as_str()),
                ("alliance", "x"),
            ],
            "no valid alliance",
        ),
        (
            "fake/name",
            vec![("id", "1"), ("category", "system"), ("name", "Jita")],
            "no valid category",
        ),
        ("fake/public-down", vec![("down", "maybe")], "no valid down"),
        (
            "fake/characters-down",
            vec![("down", "maybe")],
            "no valid down",
        ),
    ];
    for (path, form, why) in cases {
        let (status, body) = steer(&sso, path, &form).await;
        assert_eq!(status, 400, "{path} {form:?}");
        assert_eq!(body["error"], why, "{path} {form:?}");
    }
}

#[tokio::test]
async fn name_lookups_fail_as_unreachable_when_esi_is_down() {
    let (sso, poller) = setup().await;
    sso.set_public_down(true);

    assert!(matches!(
        poller.names(&[CORP]).await,
        Err(PublicEsiError::Unreachable { .. })
    ));
    assert!(matches!(
        poller.resolve_name("Hole Dwellers").await,
        Err(PublicEsiError::Unreachable { .. })
    ));
}
