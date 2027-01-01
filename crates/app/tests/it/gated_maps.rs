//! Creating and joining a gated map (#190): the create command, the policy
//! picker's lookups and the join dialog's preview of a gated invite, against
//! a fake EVE SSO and ESI.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crate::common::{Recorder, invite, open_on_network, sso_login, switch_on};
use polarized_app::topic::{
    CharacterCheck, CharacterId, Characters, CheckVerdict, EntityName, GatePreview, GateRefusal,
    InvitePreview, Notice, PolicyEntity, PolicyIds, PolicyKind, PolicyName, UiMapId,
};
use polarized_app::{ErrorKind, Shell};
use polarized_esi::fake::{FakeCategory, FakeSso, MemoryKeychain};
use polarized_runtime::{AccessPolicy, GateReason, Invite, MemoryNetwork, OffReason, Status};

const ARR: u64 = 2112625428;
const BEE: u64 = 2112000001;
const SCOUT: u64 = 2112000002;

const CORP: u32 = 109299958;
const ALLIANCE: u32 = 434243723;
const OTHER_CORP: u32 = 98388312;
/// An NPC corporation, where new characters start.
const NPC_CORP: u32 = 1000044;

/// A fake EVE knowing three characters, their corps and alliance, and their
/// names.
struct Setup {
    sso: FakeSso,
    network: MemoryNetwork,
}

impl Setup {
    async fn new() -> Self {
        let sso = FakeSso::start().await;
        sso.set_affiliation(ARR, CORP, Some(ALLIANCE));
        sso.set_affiliation(BEE, NPC_CORP, None);
        sso.set_affiliation(SCOUT, OTHER_CORP, None);
        sso.set_name(CORP.into(), FakeCategory::Corporation, "Hard Knocks Inc.");
        sso.set_name(
            ALLIANCE.into(),
            FakeCategory::Alliance,
            "Hard Knocks Citizens",
        );
        sso.set_name(
            OTHER_CORP.into(),
            FakeCategory::Corporation,
            "Pandemic Horde Inc.",
        );
        sso.set_name(
            NPC_CORP.into(),
            FakeCategory::Corporation,
            "School of Applied Knowledge",
        );
        Self {
            sso,
            network: MemoryNetwork::new(),
        }
    }

    /// An installation with `characters` logged in.
    async fn open(&self, dir: &Path, characters: &[(u64, &str)]) -> Shell<Recorder> {
        let login = sso_login(&self.sso, Arc::new(MemoryKeychain::default()));
        let shell = open_on_network(dir, &self.network, login).await;
        for (id, name) in characters {
            self.sso.will_log_in(*id, name);
            shell.login_character().await.unwrap();
        }
        shell
    }
}

const FAST: Duration = Duration::from_millis(10);

fn policy(corp_ids: &[u32], alliance_ids: &[u32]) -> PolicyIds {
    PolicyIds {
        corp_ids: corp_ids.to_vec(),
        alliance_ids: alliance_ids.to_vec(),
    }
}

#[tokio::test]
async fn a_gated_map_carries_its_policy_in_its_invite_and_starts_with_no_character_on() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;

    let map = shell
        .create_gated_map("Night Ops".into(), policy(&[CORP], &[ALLIANCE]))
        .await
        .unwrap();

    let invite: Invite = invite(&shell, &map).await.parse().unwrap();
    assert_eq!(
        invite.policy(),
        Some(&AccessPolicy::new(vec![CORP], vec![ALLIANCE]).unwrap())
    );
    let characters = shell.get_characters().characters;
    let switch = characters[0]
        .switches
        .iter()
        .find(|s| s.map_id == map)
        .unwrap();
    assert!(!switch.on, "a gated map is switched on only after a check");
    assert!(
        shell
            .sink()
            .all::<Notice>()
            .contains(&Notice::GatedMapCreated {
                map_id: map.clone(),
                name: "Night Ops".into(),
            })
    );
    assert_eq!(shell.get_installation().active_map, Some(map));
}

#[tokio::test]
async fn a_gated_map_needs_one_to_sixteen_corps_and_alliances() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[]).await;

    let none = shell
        .create_gated_map("Night Ops".into(), policy(&[], &[]))
        .await
        .unwrap_err();
    let corps: Vec<u32> = (1..=10).collect();
    let alliances: Vec<u32> = (100..=106).collect();
    let seventeen = shell
        .create_gated_map("Night Ops".into(), policy(&corps, &alliances))
        .await
        .unwrap_err();

    assert_eq!(none.kind, ErrorKind::InvalidArgument);
    assert_eq!(seventeen.kind, ErrorKind::InvalidArgument);
    assert!(shell.list_maps().is_empty());
    let sixteen = shell
        .create_gated_map("Night Ops".into(), policy(&corps, &alliances[..6]))
        .await;
    assert!(sixteen.is_ok());
}

#[tokio::test]
async fn a_name_resolves_to_every_corp_and_alliance_eve_matches_it_to() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    // A corp and an alliance can share a name.
    setup
        .sso
        .set_name(98000001, FakeCategory::Alliance, "Pandemic Horde Inc.");
    let shell = setup.open(dir.path(), &[]).await;

    let found = shell
        .resolve_policy_name("pandemic horde inc.".into())
        .await
        .unwrap();

    assert_eq!(
        found,
        vec![
            PolicyEntity {
                id: OTHER_CORP,
                kind: PolicyKind::Corporation,
                name: "Pandemic Horde Inc.".into(),
            },
            PolicyEntity {
                id: 98000001,
                kind: PolicyKind::Alliance,
                name: "Pandemic Horde Inc.".into(),
            },
        ]
    );
}

#[tokio::test]
async fn an_unknown_name_says_eve_needs_the_exact_name() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[]).await;

    let e = shell
        .resolve_policy_name("Pandemic".into())
        .await
        .unwrap_err();

    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    assert_eq!(
        e.message,
        "No corporation or alliance is called “Pandemic”. EVE needs the exact name."
    );
}

#[tokio::test]
async fn a_name_that_cant_be_looked_up_says_to_try_again_in_a_moment() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[]).await;
    setup.sso.set_public_down(true);

    let e = shell
        .resolve_policy_name("Pandemic Horde Inc.".into())
        .await
        .unwrap_err();

    assert_eq!(e.kind, ErrorKind::EsiUnreachable);
    assert_eq!(
        e.message,
        "Can't reach the EVE servers to look that up. Try again in a moment."
    );
}

#[tokio::test]
async fn the_picker_suggests_your_characters_corps_and_alliances_but_not_npc_corps() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup
        .open(
            dir.path(),
            &[(ARR, "Arr Glarks"), (BEE, "Bee"), (SCOUT, "Scout")],
        )
        .await;

    let suggested = shell.policy_suggestions().await.unwrap();

    let entity = |id, kind, name: &str| PolicyEntity {
        id,
        kind,
        name: name.into(),
    };
    assert_eq!(
        suggested,
        vec![
            entity(CORP, PolicyKind::Corporation, "Hard Knocks Inc."),
            entity(ALLIANCE, PolicyKind::Alliance, "Hard Knocks Citizens"),
            entity(OTHER_CORP, PolicyKind::Corporation, "Pandemic Horde Inc."),
        ]
    );
}

#[tokio::test]
async fn no_suggestions_can_be_made_while_esi_is_unreachable() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[(ARR, "Arr Glarks")]).await;
    setup.sso.set_public_down(true);

    let e = shell.policy_suggestions().await.unwrap_err();

    assert_eq!(e.kind, ErrorKind::EsiUnreachable);
}

/// An invite to a map "Night Ops" that A created, gated on `policy` or not.
async fn invite_from_a(setup: &Setup, dir: &Path, policy: Option<PolicyIds>) -> String {
    let a = setup.open(&dir.join("a"), &[]).await;
    let map = match policy {
        Some(policy) => a.create_gated_map("Night Ops".into(), policy).await,
        None => a.create_map("Night Ops".into()).await,
    };
    invite(&a, &map.unwrap()).await
}

fn named(id: u32, name: &str) -> EntityName {
    EntityName {
        id,
        name: Some(name.into()),
    }
}

#[tokio::test]
async fn an_ungated_invite_previews_as_just_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let invite = invite_from_a(&setup, dir.path(), None).await;
    let b = setup
        .open(&dir.path().join("b"), &[(ARR, "Arr Glarks")])
        .await;

    let preview = b.preview_invite(invite).await.unwrap();

    assert_eq!(
        preview,
        InvitePreview {
            name: "Night Ops".into(),
            already_in: false,
            gate: None,
        }
    );
}

#[tokio::test]
async fn a_second_invite_to_a_gated_map_leaves_out_who_can_join_and_asks_for_no_character() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let invite = invite_from_a(&setup, dir.path(), Some(policy(&[CORP], &[]))).await;
    let b = setup
        .open(&dir.path().join("b"), &[(ARR, "Arr Glarks")])
        .await;
    let preview = b.preview_invite(invite.clone()).await.unwrap();
    assert!(!preview.already_in);
    let map = b.join_map(invite.clone()).await.unwrap();
    let asked = b.sink().all::<Notice>();
    assert!(matches!(asked[..], [Notice::GatedMapJoined { .. }]));

    let preview = b.preview_invite(invite.clone()).await.unwrap();
    let expected = InvitePreview {
        name: "Night Ops".into(),
        already_in: true,
        gate: None,
    };
    assert_eq!(preview, expected);
    b.join_map(invite).await.unwrap();
    let mut notices = b.sink().all::<Notice>();
    let told = Notice::AddressesAdded {
        map_id: map,
        name: "Night Ops".into(),
        added: 0,
    };
    assert_eq!(notices.pop(), Some(told));
    assert_eq!(notices, asked);
}

#[tokio::test]
async fn a_gated_invite_previews_its_policy_and_which_of_your_characters_pass() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let invite = invite_from_a(&setup, dir.path(), Some(policy(&[OTHER_CORP], &[ALLIANCE]))).await;
    let b = setup
        .open(
            &dir.path().join("b"),
            &[(ARR, "Arr Glarks"), (BEE, "Bee"), (SCOUT, "Scout")],
        )
        .await;

    let preview = b.preview_invite(invite).await.unwrap();

    assert_eq!(preview.name, "Night Ops");
    assert_eq!(
        preview.gate,
        Some(GatePreview {
            policy: vec![
                PolicyName {
                    id: OTHER_CORP,
                    kind: PolicyKind::Corporation,
                    name: Some("Pandemic Horde Inc.".into()),
                },
                PolicyName {
                    id: ALLIANCE,
                    kind: PolicyKind::Alliance,
                    name: Some("Hard Knocks Citizens".into()),
                },
            ],
            names_unreachable: false,
            characters: vec![
                CharacterCheck {
                    character_id: CharacterId(ARR),
                    name: "Arr Glarks".into(),
                    verdict: CheckVerdict::Passes,
                    corporation: Some(named(CORP, "Hard Knocks Inc.")),
                    alliance: Some(named(ALLIANCE, "Hard Knocks Citizens")),
                },
                CharacterCheck {
                    character_id: CharacterId(BEE),
                    name: "Bee".into(),
                    verdict: CheckVerdict::NotAllowed,
                    corporation: Some(named(NPC_CORP, "School of Applied Knowledge")),
                    alliance: None,
                },
                CharacterCheck {
                    character_id: CharacterId(SCOUT),
                    name: "Scout".into(),
                    verdict: CheckVerdict::Passes,
                    corporation: Some(named(OTHER_CORP, "Pandemic Horde Inc.")),
                    alliance: None,
                },
            ],
        })
    );
}

#[tokio::test]
async fn while_esi_is_unreachable_a_gated_invite_shows_raw_ids_and_no_character_can_be_checked() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let invite = invite_from_a(&setup, dir.path(), Some(policy(&[CORP], &[]))).await;
    let b = setup
        .open(&dir.path().join("b"), &[(ARR, "Arr Glarks")])
        .await;
    setup.sso.set_public_down(true);

    let gate = b.preview_invite(invite).await.unwrap().gate.unwrap();

    assert_eq!(
        gate,
        GatePreview {
            policy: vec![PolicyName {
                id: CORP,
                kind: PolicyKind::Corporation,
                name: None,
            }],
            names_unreachable: true,
            characters: vec![CharacterCheck {
                character_id: CharacterId(ARR),
                name: "Arr Glarks".into(),
                verdict: CheckVerdict::Unverifiable,
                corporation: None,
                alliance: None,
            }],
        }
    );
}

#[tokio::test]
async fn a_character_esi_leaves_out_of_its_answer_previews_as_unverifiable() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let invite = invite_from_a(&setup, dir.path(), Some(policy(&[CORP], &[]))).await;
    let b = setup
        .open(&dir.path().join("b"), &[(ARR, "Arr Glarks"), (BEE, "Bee")])
        .await;
    setup.sso.leave_out_affiliation(BEE);

    let gate = b.preview_invite(invite).await.unwrap().gate.unwrap();

    let verdicts: Vec<_> = gate.characters.iter().map(|c| c.verdict).collect();
    assert_eq!(verdicts, [CheckVerdict::Passes, CheckVerdict::Unverifiable]);
}

#[tokio::test]
async fn text_that_isnt_an_invite_has_no_preview() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let shell = setup.open(dir.path(), &[]).await;

    let e = shell.preview_invite("hello".into()).await.unwrap_err();

    assert_eq!(e.kind, ErrorKind::InvalidArgument);
}

#[tokio::test]
async fn joining_a_gated_map_says_to_switch_on_a_character_that_passes() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let invite = invite_from_a(&setup, dir.path(), Some(policy(&[CORP], &[]))).await;
    let b = setup
        .open(&dir.path().join("b"), &[(ARR, "Arr Glarks")])
        .await;

    let map = b.join_map(invite).await.unwrap();

    assert!(b.sink().all::<Notice>().contains(&Notice::GatedMapJoined {
        map_id: map,
        name: "Night Ops".into(),
    }));
}

// The re-check (#194). The runtime re-checks each gated map's characters
// hourly and reports what it finds on the map's status stream; these tests
// hand the shell those reports directly.

/// Whether `character` is switched on for `map`.
fn is_on(shell: &Shell<Recorder>, character: u64, map: &UiMapId) -> bool {
    on_in(&shell.get_characters(), character, map)
}

/// Whether `characters` shows `character` switched on for `map`.
fn on_in(characters: &Characters, character: u64, map: &UiMapId) -> bool {
    characters
        .characters
        .iter()
        .find(|c| c.character_id == CharacterId(character))
        .and_then(|c| c.switches.iter().find(|s| s.map_id == *map))
        .is_some_and(|s| s.on)
}

/// Waits until `shell` has given `notice`.
async fn wait_for_notice(shell: &Shell<Recorder>, notice: &Notice) {
    for _ in 0..400 {
        if shell.sink().all::<Notice>().contains(notice) {
            return;
        }
        tokio::time::sleep(FAST).await;
    }
    panic!("no notice {notice:?}: {:?}", shell.sink().all::<Notice>());
}

/// A gated map "Night Ops" that ARR and BEE (both in NPC_CORP's policy
/// here) are switched on for.
async fn night_ops_with_two_characters(setup: &Setup, dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = setup
        .open(dir, &[(ARR, "Arr Glarks"), (BEE, "Bee Scout")])
        .await;
    let map = shell
        .create_gated_map("Night Ops".into(), policy(&[CORP, NPC_CORP], &[]))
        .await
        .unwrap();
    for character in [ARR, BEE] {
        switch_on(&shell, character, &map).await;
    }
    (shell, map)
}

/// What the runtime reports once a re-check has switched `character_id` off.
fn switched_off(character_id: u64, last: bool) -> Status {
    Status::CharacterSwitchedOff {
        character_id,
        why: OffReason::NotAllowed,
        last,
    }
}

#[tokio::test]
async fn your_character_that_left_the_allowed_corps_gives_a_notice_once_it_is_switched_off() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map) = night_ops_with_two_characters(&setup, dir.path()).await;

    shell.report_status(&map, switched_off(BEE, false));
    wait_for_notice(
        &shell,
        &Notice::CharacterSwitchedOff {
            map_id: map.clone(),
            map: "Night Ops".into(),
            character: "Bee Scout".into(),
        },
    )
    .await;

    // The last one.
    shell.report_status(&map, switched_off(ARR, true));
    wait_for_notice(
        &shell,
        &Notice::LastCharacterGone {
            map_id: map.clone(),
            map: "Night Ops".into(),
            character: "Arr Glarks".into(),
        },
    )
    .await;
}

#[tokio::test]
async fn your_character_taken_off_the_acl_is_switched_off_with_a_notice() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map) = night_ops_with_two_characters(&setup, dir.path()).await;

    shell.sign_acl_fixture(&map, true, vec![ARR]).await;
    wait_for_notice(
        &shell,
        &Notice::RemovedFromAcl {
            map_id: map.clone(),
            map: "Night Ops".into(),
            character: "Bee Scout".into(),
            last: false,
        },
    )
    .await;
    assert!(!is_on(&shell, BEE, &map));
    assert!(is_on(&shell, ARR, &map), "ARR is still on the ACL");

    // The last one: disconnected, with the local copy kept.
    shell.sign_acl_fixture(&map, true, vec![]).await;
    wait_for_notice(
        &shell,
        &Notice::RemovedFromAcl {
            map_id: map.clone(),
            map: "Night Ops".into(),
            character: "Arr Glarks".into(),
            last: true,
        },
    )
    .await;
    assert!(!is_on(&shell, ARR, &map));
}

#[tokio::test]
async fn your_character_that_couldn_t_be_switched_off_is_a_background_failure() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map) = night_ops_with_two_characters(&setup, dir.path()).await;

    shell.report_status(
        &map,
        Status::CharacterNotSwitchedOff {
            character_id: BEE,
            why: OffReason::NotAllowed,
            error: "the disk is full".into(),
        },
    );

    wait_for_notice(
        &shell,
        &Notice::BackgroundFailure {
            message: format!(
                "character {BEE} couldn't be switched off in Night Ops: the disk is full"
            ),
        },
    )
    .await;
}

#[tokio::test]
async fn a_character_switched_off_in_a_burst_of_statuses_still_shows_as_off() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map) = night_ops_with_two_characters(&setup, dir.path()).await;

    // More than the status stream holds, so the shell misses what came
    // before.
    let burst = || {
        for _ in 0..1_000 {
            shell.report_status(
                &map,
                Status::EsiUnreachableInGrace {
                    characters: vec![ARR],
                },
            );
        }
    };
    // The first has the shell read the map again, and while it can't, it
    // takes nothing else from the stream. So the second comes between the
    // report that BEE was switched off and the shell.
    let held = shell.hold_rereading().await;
    burst();
    let mut statuses = shell.statuses(&map);
    shell.sign_acl_fixture(&map, true, vec![ARR]).await;
    loop {
        let status = statuses.recv().await.unwrap();
        if matches!(status, Status::CharacterSwitchedOff { character_id, .. } if character_id == BEE)
        {
            break;
        }
    }
    assert!(!is_on(&shell, BEE, &map));
    burst();
    drop(held);

    for _ in 0..400 {
        let shown = shell.sink().all::<Characters>().pop();
        if shown.is_some_and(|c| !on_in(&c, BEE, &map)) {
            let missed = shell.sink().all::<Notice>();
            assert!(
                !missed
                    .iter()
                    .any(|n| matches!(n, Notice::RemovedFromAcl { .. })),
                "the report wasn't missed, so this tested nothing"
            );
            return;
        }
        tokio::time::sleep(FAST).await;
    }
    panic!("BEE still shows as switched on");
}

#[tokio::test]
async fn a_peer_dropped_and_esi_unreachable_within_the_grace_period_each_give_a_notice() {
    let dir = tempfile::tempdir().unwrap();
    let setup = Setup::new().await;
    let (shell, map) = night_ops_with_two_characters(&setup, dir.path()).await;
    let peer = MemoryNetwork::address_of("peer");
    let short = format!("{}…", &peer.as_str()[..10]);

    shell.report_status(
        &map,
        Status::PeerDropped {
            peer,
            reason: GateReason::NotAllowed,
        },
    );
    wait_for_notice(
        &shell,
        &Notice::PeerDropped {
            map_id: map.clone(),
            map: "Night Ops".into(),
            peer: short,
            gate: GateRefusal::NotAllowed,
        },
    )
    .await;

    shell.report_status(
        &map,
        Status::EsiUnreachableInGrace {
            characters: vec![ARR],
        },
    );
    wait_for_notice(
        &shell,
        &Notice::EsiUnreachableInGrace {
            map_id: map.clone(),
            map: "Night Ops".into(),
        },
    )
    .await;
}
