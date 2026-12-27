//! A gated map, whose homes only its owner and managers edit (ADR 0018).

use super::*;
use crate::common::{log_in_with_gate, switch_on};
use polarized_app::topic::{ActiveMapPeers, PolicyIds};

const BEE: u64 = 2_112_000_001;
const CORP: u32 = 109_299_958;

#[tokio::test]
async fn a_member_sees_the_owners_homes_and_live_whether_it_may_edit() {
    let world = World::new().await;
    for character in [ARR, BEE] {
        world.sso.set_affiliation(character, CORP, None);
    }
    let (a, b) = (world.open("a").await, world.open("b").await);
    log_in_with_gate(&a, &world.sso, ARR, "Arr Glarks").await;
    let policy = PolicyIds {
        corp_ids: vec![CORP],
        alliance_ids: vec![],
    };
    let map = a.create_gated_map("Night Ops".into(), policy).await;
    let map = map.unwrap();
    switch_on(&a, ARR, &map).await;
    log_in_with_gate(&b, &world.sso, BEE, "Bee Joiner").await;
    b.join_map(invite(&a, &map).await).await.unwrap();
    b.confirm_shared_characters().await.unwrap();
    switch_on(&b, BEE, &map).await;
    a.add_home(map.clone(), PERIMETER).await.unwrap();

    let shows = async |may_edit: bool, homes: &[&str]| {
        let what = format!("{homes:?}, which B may edit: {may_edit}");
        pushed(&b, &what, |d| {
            let listed = d.list.iter().map(|line| line.system_name.as_str());
            d.may_edit_map_wide == may_edit && listed.eq(homes.iter().copied())
        })
        .await;
    };
    shows(false, &["Perimeter"]).await;
    assert!(a.get_destinations().may_edit_map_wide);

    let bee = eventually("A to offer Bee Joiner as a manager", || async {
        let peers = a.sink().last::<ActiveMapPeers>()?;
        peers.ownership?.candidates.pop()
    })
    .await;
    a.add_manager(map.clone(), bee.key.clone()).await.unwrap();
    shows(true, &["Perimeter"]).await;
    a.remove_manager(map.clone(), bee.key).await.unwrap();
    shows(false, &["Perimeter"]).await;

    a.add_home(map, JITA).await.unwrap();
    shows(false, &["Jita", "Perimeter"]).await;
    a.shutdown().await;
    b.shutdown().await;
}
