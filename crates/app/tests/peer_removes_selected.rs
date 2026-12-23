//! Another member's edit takes the selected system off the view (#444): a
//! paste that names no system then asks for one, as it does after an edit of
//! our own, and never goes into the hidden system. Installations share an
//! in-memory network instead of Tor.

use std::any::Any;
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use polarized_app::topic::{MapView, Notice, RemovalChoice, UiMapId};
use polarized_app::{Clipboard, Login, Network, OpenOptions, Shell, Sink, TorStatus, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const B: u32 = 31000023;

const SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\t\t0.0%\t4.72 AU\n";

#[derive(Default)]
struct Recorder(Mutex<Vec<(&'static str, Box<dyn Any + Send>)>>);

impl Sink for Recorder {
    fn emit<E: UiEvent>(&self, event: &E) {
        self.0
            .lock()
            .unwrap()
            .push((E::NAME, Box::new(event.clone())));
    }
}

impl Recorder {
    fn notices(&self) -> Vec<Notice> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|(_, value)| value.downcast_ref::<Notice>().cloned())
            .collect()
    }
}

/// A clipboard shared between the test and the shell's clipboard thread.
#[derive(Clone, Default)]
struct FakeClipboard(Arc<Mutex<Option<String>>>);

impl Clipboard for FakeClipboard {
    fn read_text(&mut self) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn write_text(&mut self, text: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(text.to_owned());
        Ok(())
    }
}

fn offline_login() -> Login {
    Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    }
}

/// One installation on the test network.
async fn open(dir: &Path, network: &MemoryNetwork) -> Shell<Recorder> {
    let (_tor, status) = watch::channel(TorStatus::Ready);
    let options = OpenOptions {
        network: Network {
            transport: Arc::new(network.transport()),
            tor: status,
        },
        ..OpenOptions::default()
    };
    Shell::open_with(dir, Recorder::default(), offline_login(), options)
        .await
        .unwrap()
}

/// Polls `check` until it returns `Some`.
async fn eventually<T, F: Future<Output = Option<T>>>(
    what: &str,
    mut check: impl FnMut() -> F,
) -> T {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = check().await {
            return value;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "gave up waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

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
        let me = open(&dir.path().join("me"), &network).await;
        let map = me.create_map("Chain".into()).await.unwrap();
        me.add_home(map.clone(), HOME).await.unwrap();
        for &(a, b) in links {
            me.connect(map.clone(), a, b).await.unwrap();
        }
        let clipboard = FakeClipboard::default();
        me.watch_clipboard_every(clipboard.clone(), Duration::from_millis(10));
        me.copy_invite(map.clone()).await.unwrap();
        let invite = clipboard.0.lock().unwrap().clone().unwrap();

        let peer = open(&dir.path().join("peer"), &network).await;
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

    /// `me` selects `system`, which its view shows.
    async fn select(&self, system: u32) {
        eventually("me to see the system", || async {
            shows(&view(&self.me).await, system).then_some(())
        })
        .await;
        self.me
            .select_system(self.map.clone(), Some(system))
            .await
            .unwrap();
        assert_eq!(view(&self.me).await.selected, Some(system));
    }

    /// Waits until the peer's edit takes `system` off `me`'s view, which
    /// then shows nothing selected.
    async fn gone(&self, system: u32) {
        let shown = eventually("the system to leave me's view", || async {
            let mine = view(&self.me).await;
            (!shows(&mine, system)).then_some(mine)
        })
        .await;
        assert_eq!(shown.selected, None);
    }

    /// Once `system` is gone from `me`'s view, pastes as Ctrl+V does with
    /// nothing selected. The paste must ask for a system.
    async fn paste_is_refused_once_gone(&self, system: u32) {
        self.gone(system).await;
        self.me
            .paste_scan(self.map.clone(), None, SCAN.into())
            .await
            .unwrap();
        assert_eq!(self.me.sink().notices(), [asks_for_a_system()]);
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
async fn a_paste_asks_for_a_system_once_a_peer_removes_the_selected_home() {
    let pair = Pair::new(&[(HOME, A)]).await;
    pair.peer.add_home(pair.map.clone(), B).await.unwrap();
    pair.select(B).await;

    pair.peer.remove_home(pair.map.clone(), B).await.unwrap();

    pair.paste_is_refused_once_gone(B).await;
}

#[tokio::test]
async fn a_paste_asks_for_a_system_once_a_peer_unpins_the_selected_system() {
    let pair = Pair::new(&[(HOME, A)]).await;
    pair.peer.pin_system(pair.map.clone(), B).await.unwrap();
    pair.select(B).await;

    pair.peer.unpin_system(pair.map.clone(), B).await.unwrap();

    pair.paste_is_refused_once_gone(B).await;
}

#[tokio::test]
async fn a_paste_asks_for_a_system_once_a_peers_cascade_removal_takes_the_selected_system() {
    let pair = Pair::new(&[(HOME, A), (A, B)]).await;
    pair.select(B).await;

    let connection = format!("{A}:{B}");
    pair.peer
        .preview_connection_removal(pair.map.clone(), connection, None)
        .await
        .unwrap();
    pair.peer
        .confirm_removal(pair.map.clone(), RemovalChoice::Remove)
        .await
        .unwrap();

    pair.paste_is_refused_once_gone(B).await;
}

#[tokio::test]
async fn a_scan_on_the_clipboard_asks_for_a_system_once_a_peer_removes_the_selected_home() {
    let pair = Pair::new(&[(HOME, A)]).await;
    pair.peer.add_home(pair.map.clone(), B).await.unwrap();
    pair.select(B).await;
    pair.peer.remove_home(pair.map.clone(), B).await.unwrap();
    pair.gone(B).await;

    *pair.clipboard.0.lock().unwrap() = Some(SCAN.into());

    let told = eventually("a notice about the scan", || async {
        pair.me.sink().notices().pop()
    })
    .await;
    assert_eq!(told, asks_for_a_system());
}
