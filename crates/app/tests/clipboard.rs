//! Scanner pastes read from the clipboard by polling and on focus (#44),
//! with a fake clipboard.

use std::any::Any;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use polarized_app::topic::{Notice, SystemCard, UiMapId};
use polarized_app::{CLIPBOARD_POLL, Clipboard, Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};

const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

const SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n\
DEF-456\tCosmic Signature\t\t\t12.5%\t18.04 AU\n";

const OTHER_SCAN: &str =
    "GHI-789\tCosmic Anomaly\tCombat Site\tSerpentis Hideaway\t100.0%\t2.1 AU\n";

/// A poll interval short enough that tests don't wait long, for the tests
/// that don't check the real one.
const FAST: Duration = Duration::from_millis(10);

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
    fn all<E: UiEvent>(&self) -> Vec<E> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| *name == E::NAME)
            .map(|(_, value)| value.downcast_ref::<E>().unwrap().clone())
            .collect()
    }

    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

/// What the fake clipboard holds: text, nothing, or a read error.
type Contents = Result<Option<String>, String>;

/// A clipboard the test writes to, counting reads.
#[derive(Clone)]
struct FakeClipboard {
    contents: Arc<Mutex<Contents>>,
    reads: Arc<AtomicUsize>,
}

impl FakeClipboard {
    fn holding(text: &str) -> Self {
        Self {
            contents: Arc::new(Mutex::new(Ok(Some(text.to_owned())))),
            reads: Arc::default(),
        }
    }

    fn copy(&self, text: &str) {
        *self.contents.lock().unwrap() = Ok(Some(text.to_owned()));
    }

    fn set(&self, contents: Contents) {
        *self.contents.lock().unwrap() = contents;
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

impl Clipboard for FakeClipboard {
    fn read_text(&mut self) -> Result<Option<String>, String> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.contents.lock().unwrap().clone()
    }

    fn write_text(&mut self, text: &str) -> Result<(), String> {
        self.copy(text);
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

/// A shell with an active map whose homes are J123555 and J105443, J123555
/// selected, and no events recorded yet.
async fn with_selection(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.add_home(id.clone(), J105443).await.unwrap();
    shell
        .select_system(id.clone(), Some(J123555))
        .await
        .unwrap();
    shell.sink().clear();
    (shell, id)
}

async fn card(shell: &Shell<Recorder>, id: u32) -> SystemCard {
    let view = shell.get_active_map_view().await.unwrap().map.unwrap();
    view.systems.into_iter().find(|s| s.id == id).unwrap()
}

fn sig_ids(card: &SystemCard) -> Vec<&str> {
    card.signatures.iter().map(|s| s.sig_id.as_str()).collect()
}

fn notices(shell: &Shell<Recorder>) -> Vec<Notice> {
    shell.sink().all::<Notice>()
}

fn accepted(shell: &Shell<Recorder>) -> usize {
    notices(shell)
        .iter()
        .filter(|n| matches!(n, Notice::PasteAccepted { .. }))
        .count()
}

/// Waits up to `limit` for `done`, checking every few milliseconds.
async fn wait_for(limit: Duration, mut done: impl AsyncFnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < limit {
        if done().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    done().await
}

/// Waits until the fake clipboard was read `n` more times.
async fn reads_after(clipboard: &FakeClipboard, n: usize) {
    let target = clipboard.reads() + n;
    reads_reach(clipboard, target).await;
}

/// Waits until the fake clipboard has been read `target` times in total.
///
/// Use this, with the count taken *before* the trigger, when a read is
/// triggered once (startup or focus): the read may finish before
/// `reads_after` could sample the count, and then it would wait forever.
async fn reads_reach(clipboard: &FakeClipboard, target: usize) {
    assert!(
        wait_for(Duration::from_secs(5), async || clipboard.reads() >= target).await,
        "the clipboard wasn't read"
    );
}

#[tokio::test]
async fn a_scan_copied_elsewhere_reaches_the_selected_system_within_half_a_second() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("before the app started");
    shell.watch_clipboard(clipboard.clone());
    reads_after(&clipboard, 1).await;

    clipboard.copy(SCAN);
    let copied = Instant::now();
    // The notice comes last, after the signatures are written.
    let arrived = wait_for(Duration::from_secs(2), async || accepted(&shell) == 1).await;
    assert!(arrived, "the scan never arrived");
    assert!(
        // One poll interval plus the paste, with room for a slow CI machine.
        copied.elapsed() < Duration::from_millis(800),
        "took {:?}",
        copied.elapsed()
    );
    assert_eq!(CLIPBOARD_POLL, Duration::from_millis(400));
    assert_eq!(
        sig_ids(&card(&shell, J123555).await),
        ["ABC-123", "DEF-456"]
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_scan_left_on_the_clipboard_is_applied_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("");
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 1).await;

    clipboard.copy(SCAN);
    reads_after(&clipboard, 10).await;
    assert_eq!(notices(&shell).len(), 1, "{:?}", notices(&shell));
    assert_eq!(accepted(&shell), 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn ordinary_text_is_ignored_without_a_notice() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("");
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 1).await;

    clipboard.copy("o7 fly safe");
    reads_after(&clipboard, 5).await;
    assert_eq!(notices(&shell), []);
    assert!(card(&shell, J123555).await.signatures.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn copying_the_same_scan_again_after_other_text_applies_it_again() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("");
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 1).await;

    clipboard.copy(SCAN);
    reads_after(&clipboard, 3).await;
    clipboard.copy("something else");
    reads_after(&clipboard, 3).await;
    clipboard.copy(SCAN);
    reads_after(&clipboard, 3).await;
    assert_eq!(accepted(&shell), 2);
    shell.shutdown().await;
}

#[tokio::test]
async fn focusing_the_window_reads_a_new_scan_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("");
    // Polling alone wouldn't read again during the test.
    let before = clipboard.reads();
    shell.watch_clipboard_every(clipboard.clone(), Duration::from_secs(3600));
    reads_reach(&clipboard, before + 1).await;

    clipboard.copy(SCAN);
    let before = clipboard.reads();
    shell.read_clipboard();
    reads_reach(&clipboard, before + 1).await;
    assert!(
        wait_for(Duration::from_secs(2), async || accepted(&shell) == 1).await,
        "the scan wasn't applied on focus"
    );
    let before = clipboard.reads();
    shell.read_clipboard();
    reads_reach(&clipboard, before + 1).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(accepted(&shell), 1);
    assert_eq!(
        sig_ids(&card(&shell, J123555).await),
        ["ABC-123", "DEF-456"]
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn ctrl_v_applies_a_scan_polling_already_handled() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("");
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 1).await;
    clipboard.copy(SCAN);
    reads_after(&clipboard, 3).await;
    assert_eq!(accepted(&shell), 1);

    shell
        .paste_scan(id.clone(), Some(J105443), SCAN.into())
        .await
        .unwrap();
    assert_eq!(accepted(&shell), 2);
    assert_eq!(
        sig_ids(&card(&shell, J105443).await),
        ["ABC-123", "DEF-456"]
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn polling_doesnt_reapply_a_scan_pasted_with_ctrl_v() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("");
    let before = clipboard.reads();
    shell.watch_clipboard_every(clipboard.clone(), Duration::from_secs(3600));
    reads_reach(&clipboard, before + 1).await;

    // Pasted before the poller got to it.
    clipboard.copy(OTHER_SCAN);
    shell
        .paste_scan(id.clone(), Some(J123555), OTHER_SCAN.into())
        .await
        .unwrap();
    let before = clipboard.reads();
    shell.read_clipboard();
    reads_reach(&clipboard, before + 1).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(accepted(&shell), 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_scan_on_the_clipboard_before_watching_starts_isnt_applied() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding(SCAN);
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 5).await;
    assert_eq!(notices(&shell), []);
    shell.shutdown().await;
}

#[tokio::test]
async fn without_a_selected_system_a_copied_scan_says_so_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id) = with_selection(tmp.path()).await;
    shell.select_system(id.clone(), None).await.unwrap();
    let clipboard = FakeClipboard::holding("");
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 1).await;

    clipboard.copy(SCAN);
    reads_after(&clipboard, 5).await;
    assert_eq!(
        notices(&shell),
        [Notice::PasteIgnored {
            reason: "select a system first".into()
        }]
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn failing_reads_are_retried_without_notices() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("");
    clipboard.set(Err("the clipboard is busy".into()));
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 5).await;
    assert_eq!(notices(&shell), []);

    clipboard.set(Ok(None));
    reads_after(&clipboard, 2).await;
    clipboard.copy(SCAN);
    assert!(
        wait_for(Duration::from_secs(2), async || accepted(&shell) == 1).await,
        "the scan wasn't applied after reads recovered"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn shutting_down_stops_reading_the_clipboard() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("");
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 1).await;
    shell.shutdown().await;
    let reads = clipboard.reads();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(clipboard.reads() <= reads + 1, "still reading");
}

#[tokio::test]
async fn with_no_system_picked_a_copied_scan_goes_to_the_followed_character() {
    let tmp = tempfile::tempdir().unwrap();
    let sso = FakeSso::start().await;
    let login = Login {
        config: sso.config(),
        esi: sso.esi_config(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(sso.browser()),
    };
    let shell = Shell::open(tmp.path(), Recorder::default(), login)
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.add_home(id.clone(), J105443).await.unwrap();
    sso.set_character(90000001, FakeCharacter::in_space(J105443));
    sso.will_log_in(90000001, "Arr Glarks");
    shell.login_character().await.unwrap();
    shell.poll_characters_at(SystemTime::now()).await;
    shell.sink().clear();

    let clipboard = FakeClipboard::holding("");
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 1).await;
    clipboard.copy(SCAN);
    reads_after(&clipboard, 3).await;
    assert_eq!(
        sig_ids(&card(&shell, J105443).await),
        ["ABC-123", "DEF-456"],
        "{:?}",
        notices(&shell)
    );
    shell.shutdown().await;
}
