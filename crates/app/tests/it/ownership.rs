//! A gated map's owner makes members managers and removes them, hands
//! ownership over, and is asked before leaving (ADR 0018, #406). The Network
//! menu names members by their characters on the roster. Two installations
//! share an in-memory network, with a fake EVE SSO and ESI.

use std::sync::Arc;

use crate::common::{
    Recorder, eventually, invite, log_in_with_gate, open_on_network, sso_login, switch_on,
};
use polarized_app::topic::{
    ActiveMapPeers, ActiveMapView, LeaveOutcome, Maps, OwnershipControls, PolicyIds, RoleMember,
    UiMapId,
};
use polarized_app::{ErrorKind, Shell};
use polarized_esi::fake::{FakeSso, MemoryKeychain};
use polarized_runtime::MemoryNetwork;

const ARR: u64 = 2112625428;
const BEE: u64 = 2112000001;

const CORP: u32 = 109299958;

struct Setup {
    sso: FakeSso,
    network: MemoryNetwork,
}

impl Setup {
    async fn new() -> Self {
        let sso = FakeSso::start().await;
        sso.set_affiliation(ARR, CORP, None);
        sso.set_affiliation(BEE, CORP, None);
        Self {
            sso,
            network: MemoryNetwork::new(),
        }
    }

    async fn open(&self, dir: &tempfile::TempDir) -> Shell<Recorder> {
        let login = sso_login(&self.sso, Arc::new(MemoryKeychain::default()));
        open_on_network(dir.path(), &self.network, login).await
    }

    /// A creates the gated map "Night Ops" with Arr Glarks switched on.
    async fn owner(&self, dir: &tempfile::TempDir) -> (Shell<Recorder>, UiMapId) {
        let a = self.open(dir).await;
        log_in_with_gate(&a, &self.sso, ARR, "Arr Glarks").await;
        let map = a
            .create_gated_map(
                "Night Ops".into(),
                PolicyIds {
                    corp_ids: vec![CORP],
                    alliance_ids: vec![],
                },
            )
            .await
            .unwrap();
        switch_on(&a, ARR, &map).await;
        (a, map)
    }

    /// B joins A's map with Bee Joiner switched on, and waits until A can
    /// pick it as a manager.
    async fn member(
        &self,
        dir: &tempfile::TempDir,
        a: &Shell<Recorder>,
        map: &UiMapId,
    ) -> Shell<Recorder> {
        let b = self.open(dir).await;
        log_in_with_gate(&b, &self.sso, BEE, "Bee Joiner").await;
        b.join_map(invite(a, map).await).await.unwrap();
        b.confirm_shared_characters().await.unwrap();
        switch_on(&b, BEE, map).await;
        eventually("A to offer Bee Joiner as a manager", || async {
            controls(a)
                .is_some_and(|c| c.candidates.iter().any(|m| m.characters == ["Bee Joiner"]))
                .then_some(())
        })
        .await;
        b
    }
}

/// The ownership controls of the `active_map_peers` topic as last pushed.
fn controls(shell: &Shell<Recorder>) -> Option<OwnershipControls> {
    shell.sink().last::<ActiveMapPeers>()?.ownership
}

/// The one candidate named `name` in `shell`'s controls.
fn candidate(shell: &Shell<Recorder>, name: &str) -> RoleMember {
    controls(shell)
        .unwrap()
        .candidates
        .into_iter()
        .find(|m| m.characters == [name])
        .unwrap()
}

fn names(members: &[RoleMember]) -> Vec<&str> {
    members
        .iter()
        .flat_map(|m| m.characters.iter().map(String::as_str))
        .collect()
}

#[tokio::test]
async fn the_owner_makes_a_member_picked_by_its_characters_a_manager_and_removes_it() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    let owner = controls(&a).unwrap();
    assert!(owner.is_owner && !owner.frozen);
    assert!(owner.managers.is_empty());
    let bee = candidate(&a, "Bee Joiner");

    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();

    let owner = controls(&a).unwrap();
    assert_eq!(names(&owner.managers), ["Bee Joiner"]);
    assert!(owner.candidates.is_empty(), "a manager isn't offered again");
    eventually("B to learn of the managers", || async {
        b.get_active_map_peers()
            .ownership
            .is_some_and(|c| !c.is_owner && !c.frozen)
            .then_some(())
    })
    .await;
    let member = b.get_active_map_peers().ownership.unwrap();
    assert!(
        member.managers.is_empty() && member.candidates.is_empty(),
        "only the owner picks"
    );
    // The ACL section lists the managers for everyone but the owner, whose
    // controls already list them.
    let acl = |shell: &Shell<Recorder>| shell.get_active_map_peers().gate.unwrap().acl.unwrap();
    assert_eq!(acl(&a).managers, None);
    eventually("B's ACL section to list the manager", || async {
        acl(&b)
            .managers
            .is_some_and(|m| m.len() == 1 && m[0].you)
            .then_some(())
    })
    .await;
    let refused = b.add_manager(map.clone(), bee.key.clone()).await;
    assert!(refused.is_err(), "only the owner adds managers");

    a.remove_manager(map.clone(), bee.key.clone())
        .await
        .unwrap();

    let owner = controls(&a).unwrap();
    assert!(owner.managers.is_empty());
    assert_eq!(names(&owner.candidates), ["Bee Joiner"]);
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn the_owner_hands_over_to_a_manager_who_makes_the_previous_owner_a_manager() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    let bee = candidate(&a, "Bee Joiner");
    let not_yet = a.hand_over_ownership(map.clone(), bee.key.clone()).await;
    assert!(not_yet.is_err(), "only to a manager");
    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();

    a.hand_over_ownership(map.clone(), bee.key.clone())
        .await
        .unwrap();

    assert!(!controls(&a).unwrap().is_owner);
    eventually("B to own the map and offer to keep A on", || async {
        controls(&b)
            .is_some_and(|c| c.is_owner && c.previous_owner.is_some())
            .then_some(())
    })
    .await;
    let previous = controls(&b).unwrap().previous_owner.unwrap();
    assert_eq!(previous.characters, ["Arr Glarks"]);
    assert!(a.add_manager(map.clone(), bee.key.clone()).await.is_err());

    b.add_manager(map.clone(), previous.key.clone())
        .await
        .unwrap();

    let owner = controls(&b).unwrap();
    assert_eq!(owner.previous_owner, None);
    assert_eq!(names(&owner.managers), ["Arr Glarks"]);
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn the_new_owner_can_decline_to_keep_the_previous_owner_on() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    let bee = candidate(&a, "Bee Joiner");
    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();
    a.hand_over_ownership(map.clone(), bee.key.clone())
        .await
        .unwrap();
    eventually("B to offer to keep A on", || async {
        controls(&b)
            .is_some_and(|c| c.previous_owner.is_some())
            .then_some(())
    })
    .await;

    b.decline_previous_owner(map.clone()).await.unwrap();

    let owner = controls(&b).unwrap();
    assert_eq!(owner.previous_owner, None);
    assert!(
        owner.managers.is_empty(),
        "B made itself owner, so it is no longer a manager: {owner:?}"
    );
    assert_eq!(names(&owner.candidates), ["Arr Glarks"]);
    a.shutdown().await;
    b.shutdown().await;
}

#[tokio::test]
async fn a_forked_ownership_chain_freezes_owner_actions_on_every_peer() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    let bee = candidate(&a, "Bee Joiner");
    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();

    a.fork_ownership(&map, &bee.key).await;

    for shell in [&a, &b] {
        eventually("the fork to show", || async {
            controls(shell)
                .is_some_and(|c| c.frozen && !c.is_owner)
                .then_some(())
        })
        .await;
    }
    assert!(b.add_manager(map.clone(), bee.key.clone()).await.is_err());
    assert_eq!(
        a.leave_map(map.clone()).await.unwrap(),
        LeaveOutcome::Left,
        "nobody can change the managers any more, so leaving loses nothing"
    );
    b.shutdown().await;
}

#[tokio::test]
async fn the_owner_is_asked_before_leaving_and_can_leave_anyway() {
    let setup = Setup::new().await;
    let a_dir = tempfile::tempdir().unwrap();
    let (a, map) = setup.owner(&a_dir).await;
    let open = a.create_map("Open".into()).await.unwrap();

    let asked = a.leave_map(map.clone()).await.unwrap();

    assert_eq!(
        asked,
        LeaveOutcome::NeedsOwnerConfirmation {
            map: "Night Ops".into()
        }
    );
    assert_eq!(a.get_maps().maps.len(), 2, "nothing left yet");
    a.leave_map_anyway(map.clone()).await.unwrap();
    assert_eq!(a.get_maps().maps.len(), 1);
    assert_eq!(a.leave_map(open).await.unwrap(), LeaveOutcome::Left);
    assert!(a.get_maps().maps.is_empty());
    a.shutdown().await;
}

#[tokio::test]
async fn a_member_that_is_not_the_owner_leaves_without_being_asked() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;

    assert_eq!(b.leave_map(map.clone()).await.unwrap(), LeaveOutcome::Left);
    a.shutdown().await;
}

/// Waits until the view last pushed to `shell`'s UI says whether this member
/// may edit homes, and has `homes`.
async fn wait_for_view(shell: &Shell<Recorder>, may_edit: bool, homes: &[u32]) {
    eventually(&format!("{may_edit} and {homes:?} in the view"), || async {
        let view = shell.sink().last::<ActiveMapView>()?.map?;
        (view.may_edit_homes == may_edit && view.homes == homes).then_some(())
    })
    .await;
}

#[tokio::test]
async fn the_view_says_live_whether_this_member_may_edit_the_homes() {
    const JITA: u32 = 30000142;
    const AMARR: u32 = 30002187;
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    wait_for_view(&a, true, &[]).await;
    wait_for_view(&b, false, &[]).await;
    a.add_home(map.clone(), JITA).await.unwrap();
    wait_for_view(&b, false, &[JITA]).await;
    let refused = b.add_home(map.clone(), AMARR).await.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(
        refused.message,
        "only the map's owner or a manager can change its homes"
    );

    let bee = candidate(&a, "Bee Joiner");
    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();
    wait_for_view(&b, true, &[JITA]).await;
    b.add_home(map.clone(), AMARR).await.unwrap();
    wait_for_view(&a, true, &[JITA, AMARR]).await;

    a.remove_manager(map.clone(), bee.key).await.unwrap();
    wait_for_view(&b, false, &[JITA, AMARR]).await;

    // In a map without an owner key any member may.
    let open = b.create_map("Open".into()).await.unwrap();
    wait_for_view(&b, true, &[]).await;
    b.add_home(open, JITA).await.unwrap();
    wait_for_view(&b, true, &[JITA]).await;
    a.shutdown().await;
    b.shutdown().await;
}

/// Waits until the `maps` topic last pushed to `shell`'s UI calls `map`
/// `name` and says whether this member may rename it.
async fn wait_for_entry(shell: &Shell<Recorder>, map: &UiMapId, name: &str, may_rename: bool) {
    eventually(&format!("{name} with may_rename {may_rename}"), || async {
        let maps = shell.sink().last::<Maps>()?.maps;
        let entry = maps.into_iter().find(|m| m.map_id == *map)?;
        (entry.name == name && entry.may_rename == may_rename).then_some(())
    })
    .await;
}

#[tokio::test]
async fn the_maps_topic_says_live_whether_this_member_may_rename_the_map() {
    let setup = Setup::new().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, map) = setup.owner(&a_dir).await;
    let b = setup.member(&b_dir, &a, &map).await;
    wait_for_entry(&a, &map, "Night Ops", true).await;
    wait_for_entry(&b, &map, "Night Ops", false).await;
    let refused = b.rename_map(map.clone(), "Day Ops".into()).await;
    let refused = refused.unwrap_err();
    assert_eq!(refused.kind, ErrorKind::InvalidArgument);
    assert_eq!(
        refused.message,
        "only the map's owner or a manager can rename it"
    );
    assert_eq!(b.get_maps().maps[0].name, "Night Ops");

    let bee = candidate(&a, "Bee Joiner");
    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();
    wait_for_entry(&b, &map, "Night Ops", true).await;
    b.rename_map(map.clone(), "Day Ops".into()).await.unwrap();
    wait_for_entry(&a, &map, "Day Ops", true).await;

    a.remove_manager(map.clone(), bee.key).await.unwrap();
    wait_for_entry(&b, &map, "Day Ops", false).await;

    // In a map without an owner key any member may.
    let open = b.create_map("Open".into()).await.unwrap();
    wait_for_entry(&b, &open, "Open", true).await;
    a.shutdown().await;
    b.shutdown().await;
}
