//! Helpers shared by the shell's integration tests. One belongs here once
//! at least three test files use it with the same meaning; a file that needs
//! a variant keeps its own.

pub mod hidden_chain;
pub mod kill_world;
pub mod timeline;

use std::any::Any;
use std::ffi::OsStr;
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use automerge::Automerge;
use polarized_app::topic::{
    CharacterId, MapView, Notice, ScanGroup, SignatureGroup, SwitchOutcome, UiMapId, UndoAction,
};
use polarized_app::{Clipboard, Login, Network, OpenOptions, Shell, Sink, TorStatus, UiEvent};
use polarized_esi::fake::{FakeSso, MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, Keychain, SsoConfig};
use polarized_runtime::{Invite, MemoryNetwork, OnionAddr};
use tokio::sync::watch;

use self::kill_world::files;

/// A push: when it arrived, its event name and the event.
pub type Push = (Instant, &'static str, Box<dyn Any + Send>);

/// Records every push, in order, with when it arrived, and all of them as the
/// JSON that the UI gets.
#[derive(Default)]
pub struct Recorder(pub Mutex<Vec<Push>>, Mutex<String>);

impl Sink for Recorder {
    fn emit<E: UiEvent>(&self, event: &E) {
        *self.1.lock().unwrap() += &serde_json::to_string(event).unwrap();
        self.0
            .lock()
            .unwrap()
            .push((Instant::now(), E::NAME, Box::new(event.clone())));
    }
}

impl Recorder {
    /// Every push of `E` so far, with when it arrived.
    pub fn timed<E: UiEvent>(&self) -> Vec<(Instant, E)> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, name, _)| *name == E::NAME)
            .map(|(at, _, value)| (*at, value.downcast_ref::<E>().unwrap().clone()))
            .collect()
    }

    /// Every push of `E` so far.
    pub fn all<E: UiEvent>(&self) -> Vec<E> {
        self.timed().into_iter().map(|(_, e)| e).collect()
    }

    /// The last push of `E`, if any.
    pub fn last<E: UiEvent>(&self) -> Option<E> {
        self.all::<E>().pop()
    }

    /// Every push ever, forgotten ones too, as JSON.
    pub fn json(&self) -> String {
        self.1.lock().unwrap().clone()
    }

    /// Forgets every push so far.
    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

/// A clipboard shared between the test and the shell's clipboard thread.
#[derive(Clone, Default)]
pub struct FakeClipboard(Arc<Mutex<Option<String>>>);

impl FakeClipboard {
    /// The text it holds, if any.
    pub fn text(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
}

impl Clipboard for FakeClipboard {
    fn read_text(&mut self) -> Result<Option<String>, String> {
        Ok(self.text())
    }

    fn write_text(&mut self, text: &str) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(text.to_owned());
        Ok(())
    }
}

/// A login for tests in which no character logs in.
pub fn offline_login() -> Login {
    Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    }
}

/// A login through `sso` and its fake ESI. An installation reopened with
/// the same `keychain` keeps its characters.
pub fn sso_login(sso: &FakeSso, keychain: Arc<dyn Keychain>) -> Login {
    Login {
        config: sso.config(),
        esi: sso.esi_config(),
        keychain,
        browser: Arc::new(sso.browser()),
    }
}

/// One installation on the test network, with Tor ready.
pub async fn open_on_network(dir: &Path, network: &MemoryNetwork, login: Login) -> Shell<Recorder> {
    let (_, tor) = watch::channel(TorStatus::Ready);
    let options = OpenOptions {
        network: Network {
            transport: Arc::new(network.transport()),
            tor,
        },
        ..OpenOptions::default()
    };
    Shell::open_with(dir, Recorder::default(), login, options)
        .await
        .unwrap()
}

/// Copies an invite to `map` through a fake clipboard, which `shell` then
/// keeps watching.
pub async fn invite(shell: &Shell<Recorder>, map: &UiMapId) -> String {
    let clipboard = FakeClipboard::default();
    shell.watch_clipboard_every(clipboard.clone(), Duration::from_millis(10));
    shell.copy_invite(map.clone()).await.unwrap();
    clipboard.text().expect("the invite is on the clipboard")
}

/// `shell`'s own address in `map`, once it has the map.
pub async fn own_address(shell: &Shell<Recorder>, map: &UiMapId) -> OnionAddr {
    let invite: Invite = invite(shell, map).await.parse().unwrap();
    invite.addresses()[0].clone()
}

/// Logs `character` in through `sso`.
pub async fn log_in(shell: &Shell<Recorder>, sso: &FakeSso, character: u64, name: &str) {
    sso.will_log_in(character, name);
    shell.login_character().await.unwrap();
}

/// Switches `character` on for the gated `map`, failing the test if the
/// switch is refused or needs another step first.
pub async fn switch_on(shell: &Shell<Recorder>, character: u64, map: &UiMapId) {
    let outcome = shell
        .set_character_switch(CharacterId(character), map.clone(), true)
        .await
        .unwrap();
    assert_eq!(outcome, SwitchOutcome::Switched);
}

/// Every change ever made to the map stored under `dir`, uncompressed.
pub fn map_history(dir: &Path) -> Vec<u8> {
    let mut map = Automerge::new();
    for (path, content) in files(dir) {
        if path.extension() == Some(OsStr::new("am")) {
            // What Automerge writes starts so. A snapshot has the map's ID
            // before it.
            let start = content.windows(4).position(|b| b == b"\x85\x6f\x4a\x83");
            map.load_incremental(&content[start.unwrap()..]).unwrap();
        }
    }
    let changes = map.get_changes(&[]);
    let changes = changes
        .iter()
        .map(|change| format!("{:?}", change.decode()));
    changes.collect::<String>().into_bytes()
}

/// Polls `check` until it returns `Some`, failing the test after 20 s. The
/// in-memory network makes most waits near instant; this only bounds a
/// failure.
pub async fn eventually<T, F: Future<Output = Option<T>>>(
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

/// What the active map shows.
pub async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

/// The ID of connection `a`-`b`, as the view has it.
pub fn link(a: u32, b: u32) -> String {
    format!("{}:{}", a.min(b), a.max(b))
}

/// Adds `sig`, a wormhole, to `system` by hand.
pub async fn add_signature(shell: &Shell<Recorder>, id: &UiMapId, system: u32, sig: &str) {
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

/// Claims `sig` in `system` for `system`'s wormhole of connection
/// `system`-`other`.
pub async fn claim(shell: &Shell<Recorder>, id: &UiMapId, system: u32, other: u32, sig: &str) {
    add_signature(shell, id, system, sig).await;
    shell
        .claim_signature(id.clone(), link(system, other), system, Some(sig.into()))
        .await
        .unwrap();
}

/// What each undo toast said, in order: its action, and how many systems it
/// hid.
pub fn undo_toasts(shell: &Shell<Recorder>) -> Vec<(UndoAction, u32)> {
    let toasts = shell.sink().all::<Notice>().into_iter();
    toasts
        .filter_map(|notice| match notice {
            Notice::Undoable { action, hidden, .. } => Some((action, hidden)),
            _ => None,
        })
        .collect()
}
