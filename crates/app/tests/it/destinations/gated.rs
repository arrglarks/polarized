//! A gated map, whose homes only its owner and managers edit (ADR 0018).

use super::*;
use crate::common::{log_in_with_gate, switch_on};
use polarized_app::topic::{ActiveMapPeers, PolicyIds};

const BEE: u64 = 2_112_000_001;
const CORP: u32 = 109_299_958;

/// A gated map that `a` owns and `b` has joined, with the home Perimeter.
pub struct Gated {
    pub a: Shell<Recorder>,
    pub b: Shell<Recorder>,
    pub map: UiMapId,
}

impl Gated {
    pub async fn new(world: &World) -> Self {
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
        Self { a, b, map }
    }

    /// `a` makes `b` a manager. Returns `b`'s key, to
    /// [remove](Shell::remove_manager) it by.
    pub async fn make_b_a_manager(&self) -> String {
        let bee = eventually("A to offer Bee Joiner as a manager", || async {
            let peers = self.a.sink().last::<ActiveMapPeers>()?;
            peers.ownership?.candidates.pop()
        })
        .await;
        let made = self.a.add_manager(self.map.clone(), bee.key.clone());
        made.await.unwrap();
        bee.key
    }

    pub async fn shutdown(self) {
        self.a.shutdown().await;
        self.b.shutdown().await;
    }
}

#[tokio::test]
async fn a_member_sees_the_owners_homes_and_live_whether_it_may_edit() {
    let world = World::new().await;
    let gated = Gated::new(&world).await;
    let Gated { a, b, map } = &gated;

    let shows = async |may_edit: bool, homes: &[&str]| {
        let what = format!("{homes:?}, which B may edit: {may_edit}");
        pushed(b, &what, |d| {
            let listed = d.list.iter().map(|line| line.system_name.as_str());
            d.may_edit_map_wide == may_edit && listed.eq(homes.iter().copied())
        })
        .await;
    };
    shows(false, &["Perimeter"]).await;
    assert!(a.get_destinations().may_edit_map_wide);

    let bee = gated.make_b_a_manager().await;
    shows(true, &["Perimeter"]).await;
    a.remove_manager(map.clone(), bee).await.unwrap();
    shows(false, &["Perimeter"]).await;

    a.add_home(map.clone(), JITA).await.unwrap();
    shows(false, &["Jita", "Perimeter"]).await;
    gated.shutdown().await;
}
