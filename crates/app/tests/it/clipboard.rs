//! Scanner pastes read from the clipboard by polling and on focus (#44),
//! with a fake clipboard.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use crate::common::{Recorder, sso_login};
use polarized_app::topic::{CharacterId, Notice, SystemCard, UiMapId};
use polarized_app::{CLIPBOARD_POLL, Clipboard, Login, Shell};
use polarized_esi::fake::{FakeCharacter, FakeSso, MemoryKeychain};

const J123555: u32 = 31000709;
const J105443: u32 = 31000007;

const SCAN: &str = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n\
DEF-456\tCosmic Signature\t\t\t12.5%\t18.04 AU\n";

const OTHER_SCAN: &str =
    "GHI-789\tCosmic Anomaly\tCombat Site\tSerpentis Hideaway\t100.0%\t2.1 AU\n";

/// A poll interval short enough that tests don't wait long, for the tests
/// that don't check the real one.
const FAST: Duration = Duration::from_millis(10);

/// How long a read may take: one that applies a scan writes to the disk,
/// and a single write can take seconds on a busy machine.
const PATIENCE: Duration = Duration::from_secs(60);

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

const ARR: u64 = 90000001;

/// A login through `sso`.
fn login(sso: &FakeSso) -> Login {
    sso_login(sso, Arc::new(MemoryKeychain::default()))
}

/// A shell with an active map whose homes are J123555 and J105443, and no
/// events recorded yet.
async fn with_map(dir: &Path, sso: &FakeSso) -> (Shell<Recorder>, UiMapId) {
    let shell = Shell::open(dir, Recorder::default(), login(sso))
        .await
        .unwrap();
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell.add_home(id.clone(), J105443).await.unwrap();
    shell.sink().clear();
    (shell, id)
}

/// Logs ARR in, flying in space in `system` and switched on for the map,
/// and polls it once so its system is known.
async fn log_in(shell: &Shell<Recorder>, sso: &FakeSso, system: u32) {
    sso.set_character(ARR, FakeCharacter::in_space(system));
    sso.will_log_in(ARR, "Arr Glarks");
    shell.login_character().await.unwrap();
    shell.poll_characters_at(SystemTime::now()).await;
}

/// A shell with an active map whose homes are J123555 and J105443, our
/// character online in J123555, J123555 selected by hand, and no events
/// recorded yet. The fake SSO must outlive the shell.
async fn with_selection(dir: &Path) -> (Shell<Recorder>, UiMapId, FakeSso) {
    let sso = FakeSso::start().await;
    let (shell, id) = with_map(dir, &sso).await;
    log_in(&shell, &sso, J123555).await;
    shell
        .select_system(id.clone(), Some(J123555))
        .await
        .unwrap();
    shell.sink().clear();
    (shell, id, sso)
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

/// Starts watching the clipboard, copies `SCAN` to it once the watcher
/// has read it, and returns the notices after a few more reads.
async fn notices_after_copying_a_scan(shell: &Shell<Recorder>) -> Vec<Notice> {
    let clipboard = FakeClipboard::holding("");
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 1).await;
    clipboard.copy(SCAN);
    reads_after(&clipboard, 5).await;
    notices(shell)
}

/// The notice for a copied scan held back because none of our characters
/// is in `system`.
fn held_back(system: &str) -> Notice {
    Notice::PasteIgnored {
        reason: format!("no character of yours is in {system}; press Ctrl+V to add it anyway"),
    }
}

/// Waits up to [`PATIENCE`] for `done`, checking every few milliseconds.
async fn wait_for(mut done: impl AsyncFnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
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
        wait_for(async || clipboard.reads() >= target).await,
        "the clipboard wasn't read"
    );
}

#[tokio::test]
async fn a_scan_copied_elsewhere_reaches_the_selected_system_at_the_next_read() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _, _sso) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("before the app started");
    shell.watch_clipboard(clipboard.clone());
    reads_after(&clipboard, 1).await;

    // Within half a second: one interval, and the paste. How long the paste
    // takes depends on the disk, but the clipboard isn't read again before
    // it is done, so by the second read the first has applied the scan.
    assert_eq!(CLIPBOARD_POLL, Duration::from_millis(400));
    clipboard.copy(SCAN);
    reads_after(&clipboard, 2).await;
    assert_eq!(accepted(&shell), 1);
    assert_eq!(
        sig_ids(&card(&shell, J123555).await),
        ["ABC-123", "DEF-456"]
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_scan_left_on_the_clipboard_is_applied_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _, _sso) = with_selection(tmp.path()).await;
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
    let (shell, _, _sso) = with_selection(tmp.path()).await;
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
    let (shell, _, _sso) = with_selection(tmp.path()).await;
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
    let (shell, _, _sso) = with_selection(tmp.path()).await;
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
        wait_for(async || accepted(&shell) == 1).await,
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
    let (shell, id, _sso) = with_selection(tmp.path()).await;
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
    let (shell, id, _sso) = with_selection(tmp.path()).await;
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
    let (shell, _, _sso) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding(SCAN);
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 5).await;
    assert_eq!(notices(&shell), []);
    shell.shutdown().await;
}

#[tokio::test]
async fn without_a_selected_system_a_copied_scan_says_so_once() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, _sso) = with_selection(tmp.path()).await;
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
    let (shell, _, _sso) = with_selection(tmp.path()).await;
    let clipboard = FakeClipboard::holding("");
    clipboard.set(Err("the clipboard is busy".into()));
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 5).await;
    assert_eq!(notices(&shell), []);

    clipboard.set(Ok(None));
    reads_after(&clipboard, 2).await;
    clipboard.copy(SCAN);
    assert!(
        wait_for(async || accepted(&shell) == 1).await,
        "the scan wasn't applied after reads recovered"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn shutting_down_stops_reading_the_clipboard() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _, _sso) = with_selection(tmp.path()).await;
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
    let (shell, _) = with_map(tmp.path(), &sso).await;
    log_in(&shell, &sso, J105443).await;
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

#[tokio::test]
async fn a_copied_scan_isnt_applied_to_a_picked_system_none_of_our_characters_is_in() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, _sso) = with_selection(tmp.path()).await;
    shell
        .select_system(id.clone(), Some(J105443))
        .await
        .unwrap();

    let notices = notices_after_copying_a_scan(&shell).await;

    assert_eq!(notices, [held_back("J105443")]);
    assert!(card(&shell, J105443).await.signatures.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn a_character_gone_offline_in_the_selected_system_doesnt_let_a_copied_scan_in() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _id, sso) = with_selection(tmp.path()).await;
    sso.update_character(ARR, |p| p.online = false);
    // Later than the poll at login, so the character is polled again.
    shell
        .poll_characters_at(SystemTime::now() + Duration::from_secs(60))
        .await;
    shell.sink().clear();

    let notices = notices_after_copying_a_scan(&shell).await;

    assert_eq!(notices, [held_back("J123555")]);
    assert!(card(&shell, J123555).await.signatures.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn a_character_switched_off_for_the_map_doesnt_let_a_copied_scan_in() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, _sso) = with_selection(tmp.path()).await;
    shell
        .set_character_switch(CharacterId(ARR), id.clone(), false)
        .await
        .unwrap();
    shell.sink().clear();

    let notices = notices_after_copying_a_scan(&shell).await;

    assert_eq!(notices, [held_back("J123555")]);
    assert!(card(&shell, J123555).await.signatures.is_empty());
    shell.shutdown().await;
}

#[tokio::test]
async fn a_held_back_scan_isnt_retried_and_ctrl_v_still_adds_it() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, id, _sso) = with_selection(tmp.path()).await;
    shell
        .select_system(id.clone(), Some(J105443))
        .await
        .unwrap();

    let notices = notices_after_copying_a_scan(&shell).await;
    assert_eq!(notices, [held_back("J105443")], "retried");

    shell
        .paste_scan(id.clone(), None, SCAN.into())
        .await
        .unwrap();
    assert_eq!(accepted(&shell), 1);
    assert_eq!(
        sig_ids(&card(&shell, J105443).await),
        ["ABC-123", "DEF-456"]
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_scan_copied_right_after_a_switch_goes_into_the_picked_map() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, previous, _sso) = with_selection(tmp.path()).await;
    let picked = shell.create_map("Picked".into()).await.unwrap();
    shell.add_home(picked.clone(), J123555).await.unwrap();
    shell.confirm_shared_characters().await.unwrap();
    let on = shell.set_character_switch(CharacterId(ARR), picked.clone(), true);
    on.await.unwrap();
    shell.set_active_map(previous.clone()).await.unwrap();
    let clipboard = FakeClipboard::holding("");
    shell.watch_clipboard_every(clipboard.clone(), FAST);
    reads_after(&clipboard, 1).await;
    shell.sink().clear();

    // Saving the switch takes longer than the paste (#638).
    let held = shell.hold_saves().await;
    let (switched, ()) = tokio::join!(shell.set_active_map(picked.clone()), async {
        let is_active = async || shell.get_installation().active_map.as_ref() == Some(&picked);
        assert!(wait_for(is_active).await);
        clipboard.copy(SCAN);
        assert!(wait_for(async || !notices(&shell).is_empty()).await);
        drop(held);
    });
    switched.unwrap();

    let notices = notices(&shell);
    assert!(
        matches!(&notices[..], [Notice::PasteAccepted { map_id, .. }] if *map_id == picked),
        "{notices:?}"
    );
    shell.shutdown().await;
}
