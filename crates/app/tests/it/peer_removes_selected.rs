//! Another member's edit takes the last anchor of the selected system's chain
//! (#444). Its open panel keeps it on the view, so a paste still goes in (D8 of
//! #745). If another panel is open over that one, the system goes, and a paste
//! that names none asks for one. Installations share an in-memory network
//! instead of Tor.

use std::time::Duration;

use crate::common::{FakeClipboard, Recorder, eventually, offline_login, open_on_network};
use polarized_app::topic::{KeptBy, MapView, Notice, OnScreen, OpenPanel, UiMapId};
use polarized_app::{Clipboard, Shell};
use polarized_runtime::MemoryNetwork;

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const B: u32 = 31000023;

const SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\t\t0.0%\t4.72 AU\n";

/// `me` built a map with home HOME and the given connections, and `peer`
/// joined it and holds all of it.
struct Pair {
    me: Shell<Recorder>,
    peer: Shell<Recorder>,
    map: UiMapId,
    clipboard: FakeClipboard,
    _dir: tempfile::TempDir,
}

impl Pair {
    async fn new(links: &[(u32, u32)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let network = MemoryNetwork::new();
        let me = open_on_network(&dir.path().join("me"), &network, offline_login()).await;
        let map = me.create_map("Chain".into()).await.unwrap();
        me.add_home(map.clone(), HOME).await.unwrap();
        for &(a, b) in links {
            me.connect(map.clone(), a, b).await.unwrap();
        }
        let clipboard = FakeClipboard::default();
        me.watch_clipboard_every(clipboard.clone(), Duration::from_millis(10));
        me.copy_invite(map.clone()).await.unwrap();
        let invite = clipboard.text().unwrap();

        let peer = open_on_network(&dir.path().join("peer"), &network, offline_login()).await;
        peer.join_map(invite).await.unwrap();
        let mine = view(&me).await;
        eventually("the peer to hold the map", || async {
            let theirs = peer.get_active_map_view().await.ok()?.map?;
            (theirs.connections.len() == mine.connections.len()).then_some(())
        })
        .await;
        Self {
            me,
            peer,
            map,
            clipboard,
            _dir: dir,
        }
    }

    /// `me`'s UI has `panel` open now.
    fn open(&self, panel: OpenPanel) {
        let panel = Some(panel);
        (self.me)
            .set_on_screen(self.map.clone(), OnScreen { panel, route: None })
            .unwrap();
    }

    /// The peer removes the connection between A and B.
    async fn peer_cuts_off_b(&self) {
        self.peer
            .remove_connection(self.map.clone(), format!("{A}:{B}"))
            .await
            .unwrap();
    }

    /// `me` selects `system`, which its view shows, and that opens its panel.
    async fn select(&self, system: u32) {
        eventually("me to see the system", || async {
            shows(&view(&self.me).await, system).then_some(())
        })
        .await;
        self.me
            .select_system(self.map.clone(), Some(system))
            .await
            .unwrap();
        self.open(OpenPanel::System { system_id: system });
        assert_eq!(view(&self.me).await.selected, Some(system));
    }

    /// Waits until the peer's edit has left `system` without an anchor. Its
    /// open panel still keeps it on `me`'s view, selected.
    async fn cut_off(&self, system: u32) {
        let shown = eventually("the system to lose its last anchor", || async {
            let mine = view(&self.me).await;
            let kept = mine.kept_chains.first()?.clone();
            (kept.systems == [system]).then_some((kept.by, mine.selected))
        })
        .await;
        assert_eq!(shown, (KeptBy::Panel, Some(system)));
    }

    /// `me` selects B and opens the panel of HOME's connection over B's. Then
    /// the peer cuts B off, and nothing keeps it on `me`'s view.
    async fn hide_selected_b(&self) {
        self.select(B).await;
        self.open(OpenPanel::Connection {
            connection_id: format!("{A}:{HOME}"),
        });
        self.peer_cuts_off_b().await;
        let shown = eventually("B to leave me's view", || async {
            let mine = view(&self.me).await;
            (!shows(&mine, B)).then_some(mine)
        })
        .await;
        assert_eq!(shown.selected, None);
    }

    /// Once `system` has lost its last anchor, pastes as Ctrl+V does while
    /// its panel is open.
    async fn paste_goes_in_once_cut_off(&self, system: u32) {
        self.cut_off(system).await;
        self.me
            .paste_scan(self.map.clone(), Some(system), SCAN.into())
            .await
            .unwrap();
        let told = self.me.sink().all::<Notice>();
        assert!(
            matches!(told[..], [Notice::PasteAccepted { system_id, .. }] if system_id == system),
            "{told:?}"
        );
    }
}

fn asks_for_a_system() -> Notice {
    Notice::PasteIgnored {
        reason: "select a system first".into(),
    }
}

fn shows(view: &MapView, system: u32) -> bool {
    view.systems.iter().any(|s| s.id == system)
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

#[tokio::test]
async fn a_paste_still_goes_in_once_a_peer_removes_the_selected_home() {
    let pair = Pair::new(&[(HOME, A)]).await;
    pair.peer.add_home(pair.map.clone(), B).await.unwrap();
    pair.select(B).await;

    pair.peer.remove_home(pair.map.clone(), B).await.unwrap();

    pair.paste_goes_in_once_cut_off(B).await;
}

#[tokio::test]
async fn a_paste_still_goes_in_once_a_peer_unpins_the_selected_system() {
    let pair = Pair::new(&[(HOME, A)]).await;
    pair.peer.pin_system(pair.map.clone(), B).await.unwrap();
    pair.select(B).await;

    pair.peer.unpin_system(pair.map.clone(), B).await.unwrap();

    pair.paste_goes_in_once_cut_off(B).await;
}

#[tokio::test]
async fn a_paste_still_goes_in_once_a_peers_removal_cuts_off_the_selected_system() {
    let pair = Pair::new(&[(HOME, A), (A, B)]).await;
    pair.select(B).await;

    pair.peer_cuts_off_b().await;

    pair.paste_goes_in_once_cut_off(B).await;
}

// With a connection's panel open over it, the system's own keeps nothing.

#[tokio::test]
async fn a_paste_asks_for_a_system_once_a_peer_hides_the_selected_one() {
    let pair = Pair::new(&[(HOME, A), (A, B)]).await;
    pair.hide_selected_b().await;

    pair.me
        .paste_scan(pair.map.clone(), None, SCAN.into())
        .await
        .unwrap();

    assert_eq!(pair.me.sink().all::<Notice>(), [asks_for_a_system()]);
}

#[tokio::test]
async fn a_scan_on_the_clipboard_asks_for_a_system_once_a_peer_hides_the_selected_one() {
    let pair = Pair::new(&[(HOME, A), (A, B)]).await;
    pair.hide_selected_b().await;

    pair.clipboard.clone().write_text(SCAN).unwrap();

    let told = eventually("a notice about the scan", || async {
        pair.me.sink().all::<Notice>().pop()
    })
    .await;
    assert_eq!(told, asks_for_a_system());
}
