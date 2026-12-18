//! Confirming a cascade removal sends the alternative the user chose
//! (spec #316 §3.5, #322): "Keep ‹A›" / "Keep ‹B›", or a paste offer's "All
//! missing" / "Only the N taking no systems". Rust confirms exactly that
//! one, so a peer's edit between preview and confirm can't swap it for
//! another: an alternative the map no longer offers is refused, and nothing
//! is written. Installations share an in-memory network instead of Tor.

use std::any::Any;
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use polarized_app::topic::{
    MapView, PasteScope, RemovalChoice, ScanGroup, SignatureGroup, UiMapId,
};
use polarized_app::{
    Clipboard, ErrorKind, Login, Network, OpenOptions, Shell, Sink, TorStatus, UiEvent,
};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};
use polarized_runtime::MemoryNetwork;
use tokio::sync::watch;

const HOME: u32 = 31000709;
const A: u32 = 31000007;
const B: u32 = 31000023;
const C: u32 = 31000001;
const E: u32 = 31000003;
const F: u32 = 31000004;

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
    _dir: tempfile::TempDir,
}

impl Pair {
    async fn new(
        links: &[(u32, u32)],
        claims: &[(u32, u32, &str)],
        unclaimed: &[(u32, &str)],
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let network = MemoryNetwork::new();
        let me = open(&dir.path().join("me"), &network).await;
        let map = me.create_map("Chain".into()).await.unwrap();
        me.add_home(map.clone(), HOME).await.unwrap();
        for &(a, b) in links {
            me.connect(map.clone(), a, b).await.unwrap();
        }
        for &(system, other, sig) in claims {
            add_signature(&me, &map, system, sig).await;
            me.claim_signature(map.clone(), link(system, other), system, Some(sig.into()))
                .await
                .unwrap();
        }
        for &(system, sig) in unclaimed {
            add_signature(&me, &map, system, sig).await;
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
            _dir: dir,
        }
    }

    /// The peer connects `a` and `b`, and `me` sees it.
    async fn peer_connects(&self, a: u32, b: u32) {
        self.peer.connect(self.map.clone(), a, b).await.unwrap();
        eventually("me to see the peer's connection", || async {
            let mine = self.me.get_active_map_view().await.ok()?.map?;
            mine.connections
                .iter()
                .any(|c| c.id == link(a, b))
                .then_some(())
        })
        .await;
    }
}

fn link(a: u32, b: u32) -> String {
    format!("{}:{}", a.min(b), a.max(b))
}

async fn add_signature(shell: &Shell<Recorder>, id: &UiMapId, system: u32, sig: &str) {
    shell
        .add_signature(
            id.clone(),
            system,
            sig.into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

fn shown(view: &MapView) -> Vec<u32> {
    view.systems.iter().map(|s| s.id).collect()
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// The map as `me` sees it, without the removal preview.
async fn map_only(shell: &Shell<Recorder>) -> MapView {
    MapView {
        removal: None,
        ..view(shell).await
    }
}

#[tokio::test]
async fn keep_is_refused_once_a_peer_lets_a_home_reach_the_connection() {
    // E - F: no home reaches it, so the preview asks which end to keep.
    let pair = Pair::new(&[(HOME, A), (E, F)], &[], &[]).await;
    let (me, map) = (&pair.me, &pair.map);
    me.preview_connection_removal(map.clone(), link(E, F), None)
        .await
        .unwrap();
    me.preview_connection_removal(map.clone(), link(E, F), Some(F))
        .await
        .unwrap();

    pair.peer_connects(HOME, E).await;
    let before = map_only(me).await;
    let err = me
        .confirm_removal(map.clone(), RemovalChoice::Keep(F))
        .await
        .unwrap_err();

    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    assert_eq!(map_only(me).await, before, "nothing is written");
    // The removal it now is, Remove, still goes through: E stays with HOME.
    me.confirm_removal(map.clone(), RemovalChoice::Remove)
        .await
        .unwrap();
    let after = view(me).await;
    assert!(shown(&after).contains(&E));
    assert!(!shown(&after).contains(&F));
}

#[tokio::test]
async fn remove_is_refused_once_a_peer_cuts_the_connection_off_from_every_home() {
    // HOME - A - B, and A - B is removed: A reaches HOME, so there's nothing
    // to choose. The peer then marks HOME - A collapsed, and no home
    // reaches A - B any more.
    let pair = Pair::new(&[(HOME, A), (A, B)], &[], &[]).await;
    let (me, map) = (&pair.me, &pair.map);
    me.preview_connection_removal(map.clone(), link(A, B), None)
        .await
        .unwrap();
    assert_eq!(view(me).await.removal.unwrap().keep, None);

    pair.peer
        .mark_collapsed(map.clone(), link(HOME, A))
        .await
        .unwrap();
    eventually("me to see the peer's collapse", || async {
        let mine = me.get_active_map_view().await.ok()?.map?;
        mine.removal?.keep.map(drop)
    })
    .await;

    let before = map_only(me).await;
    let err = me
        .confirm_removal(map.clone(), RemovalChoice::Remove)
        .await
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    assert_eq!(map_only(me).await, before, "nothing is written");
}

#[tokio::test]
async fn only_those_taking_no_systems_is_refused_once_a_peer_makes_every_one_spare_systems() {
    // AAA-111 leads to B, which HOME reaches another way; BBB-222 leads to
    // C, a dead end; CCC-333 is unclaimed.
    let pair = Pair::new(
        &[(HOME, A), (HOME, B), (A, B), (A, C)],
        &[(A, B, "AAA-111"), (A, C, "BBB-222")],
        &[(A, "CCC-333")],
    )
    .await;
    let (me, map) = (&pair.me, &pair.map);
    let missing = ids(&["AAA-111", "BBB-222", "CCC-333"]);
    me.remove_signatures(map.clone(), A, missing.clone())
        .await
        .unwrap();
    me.preview_missing_removal(map.clone(), A, missing, PasteScope::OnlySparing)
        .await
        .unwrap();

    // HOME now reaches C too: every missing signature takes no systems, so
    // there is no second choice.
    pair.peer_connects(HOME, C).await;
    let before = map_only(me).await;
    let err = me
        .confirm_removal(map.clone(), RemovalChoice::Paste(PasteScope::OnlySparing))
        .await
        .unwrap_err();

    assert_eq!(err.kind, ErrorKind::InvalidArgument);
    assert_eq!(map_only(me).await, before, "nothing is written");
}
