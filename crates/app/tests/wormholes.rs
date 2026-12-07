//! Wormholes on the map (#42): each connection's two wormholes with their
//! hole-type details, reported state, and the estimate as absolute times.

use std::any::Any;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use polarized_app::topic::{
    ActiveMapView, ConnectionLine, Installation, MapView, MassState, UiMapId, UtcMillis,
};
use polarized_app::{ErrorKind, Login, Shell, Sink, UiEvent};
use polarized_esi::fake::{MemoryKeychain, NoBrowser};
use polarized_esi::{EsiConfig, SsoConfig};

const J123555: u32 = 31000709; // C2, statics E545 (to null) and N062 (to C5)
const J105443: u32 = 31000007; // C1, static Z060
const HOUR: i64 = 60 * 60 * 1000;

/// Records every push, in order.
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

fn offline_login() -> Login {
    Login {
        config: SsoConfig::eve("unused"),
        esi: EsiConfig::eve(),
        keychain: Arc::new(MemoryKeychain::default()),
        browser: Arc::new(NoBrowser),
    }
}

async fn open(dir: &Path) -> Shell<Recorder> {
    Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap()
}

/// A shell with an active map holding one connection, J123555 to J105443.
async fn with_connection(dir: &Path) -> (Shell<Recorder>, UiMapId, String) {
    let shell = open(dir).await;
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell
        .add_connection(id.clone(), J123555, J105443)
        .await
        .unwrap();
    (shell, id, format!("{J105443}:{J123555}"))
}

async fn view(shell: &Shell<Recorder>) -> MapView {
    shell.get_active_map_view().await.unwrap().map.unwrap()
}

async fn line(shell: &Shell<Recorder>) -> ConnectionLine {
    view(shell).await.connections.into_iter().next().unwrap()
}

#[tokio::test]
async fn a_hole_type_gives_a_countdown_from_first_seen() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;

    let before = line(&shell).await;
    assert_eq!(before.estimate, None);

    shell
        .set_wormhole(
            map.clone(),
            conn.clone(),
            J123555,
            Some("abc-123".into()),
            Some("h296".into()),
        )
        .await
        .unwrap();

    let after = line(&shell).await;
    let first_seen = after.first_seen.0;
    let estimate = after.estimate.unwrap();
    // H296 lives 24 h; EOL is the default 4 h before that.
    assert_eq!(estimate.expires_at.0, first_seen + 24 * HOUR);
    assert_eq!(estimate.eol_at.0, first_seen + 20 * HOUR);
    let home_end = &after.b_wormhole;
    assert_eq!(home_end.system, J123555);
    assert_eq!(home_end.sig_id.as_deref(), Some("ABC-123"));
    assert_eq!(home_end.hole_type.as_deref(), Some("H296"));
    let details = home_end.details.as_ref().unwrap();
    assert_eq!(details.lifetime_minutes, 24 * 60);
    assert_eq!(details.max_mass_kg.0, 3_300_000_000);
    assert_eq!(details.max_jump_mass_kg.0, 2_000_000_000);
    assert_eq!(details.leads_to.as_deref(), Some("C5"));
    shell.shutdown().await;
}

#[tokio::test]
async fn a_k162_takes_its_lifetime_from_the_other_end() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;

    shell
        .set_wormhole(
            map.clone(),
            conn.clone(),
            J105443,
            None,
            Some("K162".into()),
        )
        .await
        .unwrap();
    let only_k162 = line(&shell).await;
    assert_eq!(only_k162.estimate, None);
    assert_eq!(only_k162.a_wormhole.details, None);

    shell
        .set_wormhole(
            map.clone(),
            conn.clone(),
            J123555,
            None,
            Some("N062".into()),
        )
        .await
        .unwrap();
    let both = line(&shell).await;
    assert_eq!(
        both.estimate.unwrap().expires_at.0,
        both.first_seen.0 + 24 * HOUR
    );
    let k162 = both.a_wormhole.details.unwrap();
    assert_eq!(k162.lifetime_minutes, 24 * 60);
    // The K162 in J105443 leads back to J123555, a C2.
    assert_eq!(k162.leads_to.as_deref(), Some("C2"));
    shell.shutdown().await;
}

#[tokio::test]
async fn unknown_hole_types_and_bad_connections_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;

    let e = shell
        .set_wormhole(
            map.clone(),
            conn.clone(),
            J123555,
            None,
            Some("Q999".into()),
        )
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    let e = shell
        .report_eol(map.clone(), "nonsense".into())
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    let e = shell
        .report_eol(map.clone(), format!("{J105443}:30000142"))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

#[tokio::test]
async fn overriding_first_seen_moves_the_countdown_and_survives_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_wormhole(
            map.clone(),
            conn.clone(),
            J123555,
            None,
            Some("H296".into()),
        )
        .await
        .unwrap();

    let seen = 1_800_000_000_000;
    shell
        .set_first_seen(map.clone(), conn.clone(), UtcMillis(seen))
        .await
        .unwrap();
    let moved = line(&shell).await;
    assert_eq!(moved.first_seen.0, seen);
    assert_eq!(moved.estimate.unwrap().expires_at.0, seen + 24 * HOUR);
    shell.shutdown().await;
    drop(shell);

    let shell = open(tmp.path()).await;
    let reopened = line(&shell).await;
    assert_eq!(reopened.first_seen.0, seen);
    assert_eq!(reopened.estimate.unwrap().expires_at.0, seen + 24 * HOUR);
    shell.shutdown().await;
}

#[tokio::test]
async fn reporting_eol_caps_expiry_at_report_time_plus_the_threshold() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_wormhole(
            map.clone(),
            conn.clone(),
            J123555,
            None,
            Some("H296".into()),
        )
        .await
        .unwrap();

    shell.report_eol(map.clone(), conn.clone()).await.unwrap();

    let after = line(&shell).await;
    let reported = after.reported.eol.unwrap().0;
    let estimate = after.estimate.unwrap();
    // A fresh hole reported EOL is EOL from the report on.
    assert_eq!(estimate.eol_at.0, reported);
    assert_eq!(estimate.expires_at.0, reported + 4 * HOUR);
    shell.shutdown().await;
}

#[tokio::test]
async fn reported_mass_is_shown_with_when_it_was_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;

    shell
        .report_mass(map.clone(), conn.clone(), MassState::Critical)
        .await
        .unwrap();

    let mass = line(&shell).await.reported.mass.unwrap();
    assert_eq!(mass.mass, MassState::Critical);
    assert!(mass.at.0 > 0);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_collapsed_connection_has_no_estimate_but_stays_on_the_map() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_wormhole(
            map.clone(),
            conn.clone(),
            J123555,
            None,
            Some("H296".into()),
        )
        .await
        .unwrap();

    shell
        .mark_collapsed(map.clone(), conn.clone())
        .await
        .unwrap();

    let view = view(&shell).await;
    assert_eq!(view.connections.len(), 1);
    let line = &view.connections[0];
    assert!(line.collapsed);
    assert!(line.reported.collapsed.is_some());
    assert_eq!(line.estimate, None);
    assert!(view.systems.iter().any(|s| s.id == J105443));
    shell.shutdown().await;
}

#[tokio::test]
async fn changing_the_eol_threshold_moves_eol_and_is_pushed() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_wormhole(
            map.clone(),
            conn.clone(),
            J123555,
            None,
            Some("H296".into()),
        )
        .await
        .unwrap();
    assert_eq!(shell.get_installation().eol_threshold_minutes, 240);
    let first_seen = line(&shell).await.first_seen.0;
    shell.sink().clear();

    shell.set_eol_threshold(60).await.unwrap();

    assert_eq!(shell.get_installation().eol_threshold_minutes, 60);
    let pushed = shell.sink().all::<Installation>();
    assert_eq!(pushed.last().unwrap().eol_threshold_minutes, 60);
    wait_for_view(&shell, |l| {
        l.estimate
            .is_some_and(|e| e.eol_at.0 == first_seen + 23 * HOUR)
    })
    .await;
    assert_eq!(
        shell.set_eol_threshold(0).await.unwrap_err().kind,
        ErrorKind::InvalidArgument
    );
    shell.shutdown().await;
    drop(shell);

    let shell = open(tmp.path()).await;
    assert_eq!(shell.get_installation().eol_threshold_minutes, 60);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_idle_app_pushes_no_views_as_time_passes() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_wormhole(
            map.clone(),
            conn.clone(),
            J123555,
            None,
            Some("H296".into()),
        )
        .await
        .unwrap();
    wait_for_view(&shell, |l| l.estimate.is_some()).await;
    // Let the combine window after that push run out.
    tokio::time::sleep(Duration::from_millis(300)).await;
    shell.sink().clear();

    tokio::time::sleep(Duration::from_secs(3)).await;

    assert!(shell.sink().all::<ActiveMapView>().is_empty());
    shell.shutdown().await;
}

/// Waits until the last `active_map_view` push's first connection
/// satisfies `done`.
async fn wait_for_view(shell: &Shell<Recorder>, done: impl Fn(&ConnectionLine) -> bool) {
    let start = Instant::now();
    loop {
        let last = shell.sink().all::<ActiveMapView>().pop();
        if let Some(line) = last
            .and_then(|v| v.map)
            .and_then(|m| m.connections.into_iter().next())
            && done(&line)
        {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "timed out waiting for an active_map_view push"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
