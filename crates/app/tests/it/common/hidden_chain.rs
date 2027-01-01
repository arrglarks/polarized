//! A map with a chain that nothing anchors, seen by our installation and by a
//! peer's, as time passes (#745).

use std::time::{Duration, SystemTime};

use super::kill_world::KillWorld;
use super::timeline::Timeline;
use super::{Recorder, eventually, invite, offline_login, open_on_network};
use polarized_app::Shell;
use polarized_app::topic::{ActiveMapView, KeptBy, MapView, UiMapId, UtcMillis};

pub const ARR: u64 = 2112625428;
pub const BEE: u64 = 2112625429;

/// The map's home, which nothing is connected to.
pub const HOME: u32 = 31000709;
/// The chain A – B – JITA, which nothing anchors by itself.
pub const A: u32 = 31000007;
pub const B: u32 = 31000023;
pub const JITA: u32 = 30000142;
/// Not on the map.
pub const AMARR: u32 = 30002187;

/// The timeline, and a network with a second member.
pub struct Setup {
    pub time: Timeline,
    pub world: KillWorld,
}

/// Our installation, a peer that has the same map open, and the map.
pub struct Pair {
    pub ours: Shell<Recorder>,
    pub peer: Shell<Recorder>,
    pub map: UiMapId,
}

impl Setup {
    pub async fn new() -> Self {
        Self {
            time: Timeline::new().await,
            world: KillWorld::new().await,
        }
    }

    /// An installation with a map that has HOME and the hidden chain.
    pub async fn with_hidden_chain(&self) -> (Shell<Recorder>, UiMapId) {
        let (shell, map) = self.with_only_the_hidden_chain().await;
        shell.add_home(map.clone(), HOME).await.unwrap();
        (shell, map)
    }

    /// The same without HOME, so nothing shows.
    pub async fn with_only_the_hidden_chain(&self) -> (Shell<Recorder>, UiMapId) {
        let shell = self.time.open_with(self.world.options()).await;
        let map = shell.create_map("Chain".into()).await.unwrap();
        shell.connect(map.clone(), A, B).await.unwrap();
        shell.connect(map.clone(), B, JITA).await.unwrap();
        (shell, map)
    }

    /// The same with a peer on the map.
    pub async fn pair(&self) -> Pair {
        let (ours, map) = self.with_hidden_chain().await;
        let network = &self.world.network;
        let peer = open_on_network(&self.world.dir("peer"), network, offline_login()).await;
        peer.join_map(invite(&ours, &map).await).await.unwrap();
        shows(&peer, "the map", &[HOME]).await;
        Pair { ours, peer, map }
    }

    /// Logs a character in, online in space in `system`.
    pub async fn log_in(&self, shell: &Shell<Recorder>, id: u64, name: &str, system: u32) {
        self.time.log_in(shell, id, name, system).await;
        self.pass(shell, 5).await;
    }

    pub async fn fly(&self, shell: &Shell<Recorder>, id: u64, system: u32) {
        (self.time.sso).update_character(id, |c| c.solar_system_id = system);
        self.pass(shell, 10).await;
    }

    /// Character `id` logs off in the game. ESI is asked for that less often
    /// than for the location.
    pub async fn log_off(&self, shell: &Shell<Recorder>, id: u64) {
        self.time.sso.update_character(id, |c| c.online = false);
        self.pass(shell, 65).await;
    }

    pub async fn pass(&self, shell: &Shell<Recorder>, secs: u64) {
        self.time.run_to(shell, self.time.secs() + secs).await;
    }
}

impl Pair {
    pub async fn both_show(&self, what: &str, systems: &[u32]) {
        shows(&self.ours, what, systems).await;
        shows(&self.peer, what, systems).await;
    }

    pub async fn shutdown(self) {
        self.ours.shutdown().await;
        self.peer.shutdown().await;
    }
}

/// The systems `view` shows. Nothing else on it may be of any other.
pub fn drawn(view: &MapView) -> Vec<u32> {
    let systems: Vec<u32> = view.systems.iter().map(|s| s.id).collect();
    for c in &view.connections {
        assert!(systems.contains(&c.a) && systems.contains(&c.b), "{c:?}");
    }
    systems
}

/// Waits until `shell` was pushed a view of just `systems`, in the order of
/// their IDs.
pub async fn shows(shell: &Shell<Recorder>, what: &str, systems: &[u32]) -> MapView {
    eventually(&format!("{what}: {systems:?}"), || async {
        let pushed = shell.sink().last::<ActiveMapView>()?.map?;
        (drawn(&pushed) == systems).then_some(pushed)
    })
    .await
}

/// When the first chain on `view` that nothing anchors hides, if it waits.
pub fn hides_at(view: &MapView) -> Option<UtcMillis> {
    match view.kept_chains.first()?.by {
        KeptBy::Wait { hides_at } => Some(hides_at),
        KeptBy::Panel | KeptBy::Route => None,
    }
}

/// Waits until `shell` was pushed a chain that stays for a while after its last
/// character left (D7), and lets that time pass.
pub async fn waits_over(shell: &Shell<Recorder>) {
    let hides_at = eventually("a chain that waits", || async {
        hides_at(&shell.sink().last::<ActiveMapView>()?.map?)
    })
    .await;
    let since_1970 = Duration::from_millis(hides_at.0.try_into().unwrap());
    shell.end_waits_at(SystemTime::UNIX_EPOCH + since_1970);
}

/// The system our character `id` is shown in on the active map.
pub fn is_in(shell: &Shell<Recorder>, id: u64) -> Option<u32> {
    let characters = shell.get_presence().characters;
    let found = characters.into_iter().find(|c| c.character_id.0 == id)?;
    found.system_id
}
