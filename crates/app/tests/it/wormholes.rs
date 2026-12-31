//! Wormholes on the map (#42): each connection's two wormholes with their
//! hole-type details, reported state, and the estimate as absolute times.

use std::path::Path;
use std::time::{Duration, Instant};

use crate::common::{Recorder, offline_login};
use polarized_app::topic::{
    ActiveMapView, ConnectionLine, ConnectionPick, EolStage, HoleTypeEnd, LeadsTo, MapView,
    MassState, ScanGroup, SignatureGroup, SignatureLine, Size, UiMapId, UnknownSystem, UtcMillis,
    WormholeLine,
};
use polarized_app::{ErrorKind, Shell};

const J123555: u32 = 31000709; // C2, statics E545 (to null) and N062 (to C5)
const J105443: u32 = 31000007; // C1, static Z060
const HOUR: i64 = 60 * 60 * 1000;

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
    shell.connect(id.clone(), J123555, J105443).await.unwrap();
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
        .add_signature(
            map.clone(),
            J123555,
            "abc-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    shell
        .claim_signature(map.clone(), conn.clone(), J123555, Some("abc-123".into()))
        .await
        .unwrap();
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("h296".into()))
        .await
        .unwrap();

    let after = line(&shell).await;
    let first_seen = after.first_seen.0;
    let estimate = after.estimate.unwrap();
    // H296 lives 24 h; EOL 4h and EOL 1h are 4 h and 1 h before that.
    assert_eq!(estimate.expires_at.0, first_seen + 24 * HOUR);
    assert_eq!(estimate.eol4h_at.0, first_seen + 20 * HOUR);
    assert_eq!(estimate.eol1h_at.0, first_seen + 23 * HOUR);
    let home_end = &after.b_wormhole;
    assert_eq!(home_end.system, J123555);
    assert_eq!(home_end.sig_id.as_deref(), Some("ABC-123"));
    assert_eq!(home_end.hole_type.as_deref(), Some("H296"));
    let details = home_end.details.as_ref().unwrap();
    assert_eq!(details.lifetime_minutes, 24 * 60);
    assert_eq!(details.max_mass_kg.0, 3_300_000_000);
    assert_eq!(details.max_jump_mass_kg.0, 2_000_000_000);
    assert_eq!(details.class.as_deref(), Some("C5"));
    shell.shutdown().await;
}

#[tokio::test]
async fn setting_a_hole_type_leaves_the_claimed_sig_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .add_signature(
            map.clone(),
            J123555,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    shell
        .claim_signature(map.clone(), conn.clone(), J123555, Some("ABC-123".into()))
        .await
        .unwrap();

    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("h296".into()))
        .await
        .unwrap();

    let end = line(&shell).await.b_wormhole;
    assert_eq!(end.sig_id.as_deref(), Some("ABC-123"));
    assert_eq!(end.hole_type.as_deref(), Some("H296"));

    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("".into()))
        .await
        .unwrap();

    let end = line(&shell).await.b_wormhole;
    assert_eq!(end.sig_id.as_deref(), Some("ABC-123"));
    assert_eq!(end.hole_type, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_k162_takes_its_lifetime_from_the_other_end() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;

    shell
        .set_hole_type(map.clone(), conn.clone(), J105443, Some("K162".into()))
        .await
        .unwrap();
    let only_k162 = line(&shell).await;
    assert_eq!(only_k162.estimate, None);
    assert_eq!(only_k162.a_wormhole.details, None);

    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("N062".into()))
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
    assert_eq!(k162.class.as_deref(), Some("C2"));
    shell.shutdown().await;
}

#[tokio::test]
async fn unknown_hole_types_and_bad_connections_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;

    let e = shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("Q999".into()))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    let e = shell
        .report_eol(map.clone(), "nonsense".into(), EolStage::Eol4h)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    let e = shell
        .report_eol(map.clone(), format!("{J105443}:30000142"), EolStage::Eol4h)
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
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("H296".into()))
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
async fn reporting_eol_sets_expiry_at_report_time_plus_four_hours() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("H296".into()))
        .await
        .unwrap();

    shell
        .report_eol(map.clone(), conn.clone(), EolStage::Eol4h)
        .await
        .unwrap();

    let after = line(&shell).await;
    let reported = after.reported.eol.unwrap().at.0;
    let estimate = after.estimate.unwrap();
    // A fresh hole reported EOL is EOL 4h from the report on, EOL 1h three
    // hours later.
    assert_eq!(estimate.eol4h_at.0, reported);
    assert_eq!(estimate.eol1h_at.0, reported + 3 * HOUR);
    assert_eq!(estimate.expires_at.0, reported + 4 * HOUR);
    shell.shutdown().await;
}

#[tokio::test]
async fn reporting_eol_1h_puts_the_hole_at_eol_1h_and_expires_it_an_hour_later() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("H296".into()))
        .await
        .unwrap();

    shell
        .report_eol(map.clone(), conn.clone(), EolStage::Eol1h)
        .await
        .unwrap();

    let after = line(&shell).await;
    let eol = after.reported.eol.unwrap();
    assert_eq!(eol.stage, EolStage::Eol1h);
    let estimate = after.estimate.unwrap();
    assert_eq!(estimate.eol1h_at.0, eol.at.0);
    assert_eq!(estimate.expires_at.0, eol.at.0 + HOUR);

    // Reporting EOL 4h after it puts the hole back at EOL 4h.
    shell
        .report_eol(map.clone(), conn.clone(), EolStage::Eol4h)
        .await
        .unwrap();
    let after = line(&shell).await;
    let eol = after.reported.eol.unwrap();
    assert_eq!(eol.stage, EolStage::Eol4h);
    assert_eq!(after.estimate.unwrap().expires_at.0, eol.at.0 + 4 * HOUR);
    shell.shutdown().await;
}

#[tokio::test]
async fn clearing_eol_restores_the_estimate_from_the_hole_type() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("H296".into()))
        .await
        .unwrap();
    shell
        .report_eol(map.clone(), conn.clone(), EolStage::Eol4h)
        .await
        .unwrap();

    shell.clear_eol(map.clone(), conn.clone()).await.unwrap();

    let after = line(&shell).await;
    assert_eq!(after.reported.eol, None);
    // An H296 lives 24 hours from first seen.
    let estimate = after.estimate.unwrap();
    assert_eq!(estimate.expires_at.0, after.first_seen.0 + 24 * HOUR);

    let e = shell
        .clear_eol(map.clone(), "nonsense".into())
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    let e = shell
        .clear_eol(map.clone(), format!("{J105443}:30000142"))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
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
async fn clearing_mass_takes_the_report_off_the_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .report_mass(map.clone(), conn.clone(), MassState::Critical)
        .await
        .unwrap();

    shell.clear_mass(map.clone(), conn.clone()).await.unwrap();

    assert_eq!(line(&shell).await.reported.mass, None);

    let e = shell
        .clear_mass(map.clone(), "nonsense".into())
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    let e = shell
        .clear_mass(map.clone(), format!("{J105443}:30000142"))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_collapsed_connection_has_no_estimate_but_stays_on_the_map() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("H296".into()))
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
async fn an_idle_app_pushes_no_views_as_time_passes() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("H296".into()))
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

// ----- What is seen on an unknown system's signature (#103) -----

/// A shell with an active map holding J123555 and its unclaimed wormhole
/// signature ABC-123: an unknown system.
async fn with_unknown(dir: &Path) -> (Shell<Recorder>, UiMapId) {
    let shell = open(dir).await;
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), J123555).await.unwrap();
    shell
        .add_signature(
            id.clone(),
            J123555,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    (shell, id)
}

async fn unknown(shell: &Shell<Recorder>) -> UnknownSystem {
    view(shell).await.unknowns.into_iter().next().unwrap()
}

/// The class on the row of the signature `unknown` stands for (#175).
async fn row_class(shell: &Shell<Recorder>) -> Option<String> {
    let view = view(shell).await;
    let card = view.systems.iter().find(|s| s.id == J123555).unwrap();
    let row = card
        .signatures
        .iter()
        .find(|l| l.sig_id == "ABC-123")
        .unwrap();
    row.class.clone()
}

#[tokio::test]
async fn an_unknown_systems_hole_type_and_reports_are_set_from_its_panel() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;

    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("h296".into()))
        .await
        .unwrap();
    shell
        .report_signature_eol(map.clone(), J123555, "ABC-123".into(), EolStage::Eol4h)
        .await
        .unwrap();
    shell
        .report_signature_mass(map.clone(), J123555, "ABC-123".into(), MassState::Critical)
        .await
        .unwrap();

    let u = unknown(&shell).await;
    assert_eq!(u.hole_type.as_deref(), Some("H296"));
    assert_eq!(u.class.as_deref(), Some("C5"));
    let eol = u.reported.eol.expect("EOL was reported");
    assert_eq!(u.reported.mass.map(|m| m.mass), Some(MassState::Critical));
    // A reported EOL sets the lifetime to four hours from the report.
    assert_eq!(eol.stage, EolStage::Eol4h);
    assert_eq!(u.estimate.unwrap().expires_at.0, eol.at.0 + 4 * HOUR);

    // A blank type clears it.
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some(" ".into()))
        .await
        .unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.hole_type, None);
    assert_eq!(u.class, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unknown_systems_class_is_set_by_hand_while_its_hole_type_gives_none() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    let set_class = |class: Option<&str>| {
        shell.set_signature_class(
            map.clone(),
            J123555,
            "ABC-123".into(),
            class.map(str::to_owned),
        )
    };

    set_class(Some("C3")).await.unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.class.as_deref(), Some("C3"));
    assert!(!u.class_given);
    assert_eq!(u.estimate, None, "a hand-set class gives no estimate");
    // Its signature's row shows it too (#175).
    assert_eq!(row_class(&shell).await.as_deref(), Some("C3"));

    // The hole type's class wins while it gives one.
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("H296".into()))
        .await
        .unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.class.as_deref(), Some("C5"));
    assert!(u.class_given);

    // A K162 gives none, so the hand-set class counts again.
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("K162".into()))
        .await
        .unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.class.as_deref(), Some("C3"));
    assert!(!u.class_given);

    // "not known" clears it.
    set_class(None).await.unwrap();
    assert_eq!(unknown(&shell).await.class, None);
    assert_eq!(row_class(&shell).await, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unknown_system_takes_only_real_classes_and_real_signatures() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;

    let e = shell
        .set_signature_class(map.clone(), J123555, "ABC-123".into(), Some("C7".into()))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    let e = shell
        .set_signature_class(map.clone(), J123555, "XYZ-999".into(), Some("C3".into()))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    assert_eq!(unknown(&shell).await.class, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unknown_system_takes_only_real_hole_types_and_real_signatures() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;

    let e = shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("Q999".into()))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    let e = shell
        .report_signature_eol(map.clone(), J123555, "XYZ-999".into(), EolStage::Eol4h)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    let e = shell
        .report_signature_mass(map.clone(), J123555, "nonsense".into(), MassState::Reduced)
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    assert_eq!(unknown(&shell).await.hole_type, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unknown_system_reported_eol_1h_expires_an_hour_later() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("H296".into()))
        .await
        .unwrap();

    shell
        .report_signature_eol(map.clone(), J123555, "ABC-123".into(), EolStage::Eol1h)
        .await
        .unwrap();

    let u = unknown(&shell).await;
    let eol = u.reported.eol.expect("EOL was reported");
    assert_eq!(eol.stage, EolStage::Eol1h);
    assert_eq!(u.expires_at.0, eol.at.0 + HOUR);
    assert_eq!(u.estimate.unwrap().eol1h_at.0, eol.at.0);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unknown_systems_eol_report_is_cleared_from_its_panel() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell
        .report_signature_eol(map.clone(), J123555, "ABC-123".into(), EolStage::Eol4h)
        .await
        .unwrap();

    shell
        .clear_signature_eol(map.clone(), J123555, "ABC-123".into())
        .await
        .unwrap();

    let u = unknown(&shell).await;
    assert_eq!(u.reported.eol, None);
    assert_eq!(u.estimate, None, "no hole type and no report: no estimate");

    let e = shell
        .clear_signature_eol(map.clone(), J123555, "XYZ-999".into())
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unknown_systems_mass_report_is_cleared_from_its_panel() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell
        .report_signature_mass(map.clone(), J123555, "ABC-123".into(), MassState::Reduced)
        .await
        .unwrap();

    shell
        .clear_signature_mass(map.clone(), J123555, "ABC-123".into())
        .await
        .unwrap();

    assert_eq!(unknown(&shell).await.reported.mass, None);

    let e = shell
        .clear_signature_mass(map.clone(), J123555, "XYZ-999".into())
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    shell.shutdown().await;
}

// ----- Naming an unknown system's system by hand ("Leads to", #105) -----

#[tokio::test]
async fn naming_an_unknown_system_maps_its_hole_and_the_row_shows_the_far_end() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("h296".into()))
        .await
        .unwrap();
    let first_seen = unknown(&shell).await.first_seen;
    let before = view(&shell).await;
    let row = &before.systems[0].signatures[0];
    assert!(row.unknown, "an unclaimed wormhole signature can be named");

    shell
        .lead_to(
            map.clone(),
            J123555,
            "ABC-123".into(),
            J105443,
            ConnectionPick::Decide,
        )
        .await
        .unwrap();

    let v = view(&shell).await;
    assert!(v.unknowns.is_empty());
    assert!(v.systems.iter().any(|s| s.id == J105443));
    let line = &v.connections[0];
    assert_eq!(line.id, format!("{J105443}:{J123555}@{J123555}/ABC-123"));
    assert_eq!(line.first_seen, first_seen);
    assert_eq!(line.b_wormhole.sig_id.as_deref(), Some("ABC-123"));
    assert_eq!(line.b_wormhole.hole_type.as_deref(), Some("H296"));
    let home = v.systems.iter().find(|s| s.id == J123555).unwrap();
    let row = &home.signatures[0];
    assert!(!row.unknown);
    let far = row.far_end.as_ref().expect("the row shows the far end");
    assert_eq!(far.system.id, J105443);
    assert_eq!(far.connection_id, line.id);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unknown_system_cannot_be_named_after_its_own_system_or_no_system() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;

    for target in [J123555, 32_000_001] {
        let e = shell
            .lead_to(
                map.clone(),
                J123555,
                "ABC-123".into(),
                target,
                ConnectionPick::Decide,
            )
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidArgument);
    }
    let e = shell
        .lead_to(
            map.clone(),
            J123555,
            "XYZ-999".into(),
            J105443,
            ConnectionPick::Decide,
        )
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    assert_eq!(view(&shell).await.unknowns.len(), 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_leads_to_search_leaves_out_the_signatures_own_system() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;

    assert_eq!(shell.search_systems("J123555".into()).len(), 1);
    assert!(
        shell
            .search_leads_to(map.clone(), J123555, "J123555".into())
            .await
            .unwrap()
            .is_empty()
    );
    let hits = shell
        .search_leads_to(map.clone(), J123555, "j105443".into())
        .await
        .unwrap();
    assert_eq!(hits.iter().map(|h| h.id).collect::<Vec<_>>(), [J105443]);
    shell.shutdown().await;
}

// ----- Claiming a signature in the Connection panel (#107) -----

#[tokio::test]
async fn a_signature_is_claimed_and_un_claimed_from_the_connection_panel() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell.connect(map.clone(), J123555, J105443).await.unwrap();
    let conn = format!("{J105443}:{J123555}");
    // J123555 is the high end.
    assert_eq!(line(&shell).await.b_wormhole.claimable, ["ABC-123"]);

    shell
        .claim_signature(map.clone(), conn.clone(), J123555, Some("ABC-123".into()))
        .await
        .unwrap();

    let v = view(&shell).await;
    assert!(v.unknowns.is_empty());
    let end = &v.connections[0].b_wormhole;
    assert_eq!(end.sig_id.as_deref(), Some("ABC-123"));
    assert!(end.claimable.is_empty(), "a claimed sig is never offered");

    shell
        .claim_signature(map.clone(), conn.clone(), J123555, None)
        .await
        .unwrap();

    let v = view(&shell).await;
    assert_eq!(v.unknowns.len(), 1, "its unknown system comes back");
    assert_eq!(v.connections[0].b_wormhole.sig_id, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_claim_takes_only_a_signature_of_that_end_on_the_map() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell.connect(map.clone(), J123555, J105443).await.unwrap();
    let conn = format!("{J105443}:{J123555}");

    for (system, sig) in [
        (J123555, "XYZ-999"),
        (J105443, "ABC-123"),
        (J123555, "nope"),
    ] {
        let e = shell
            .claim_signature(map.clone(), conn.clone(), system, Some(sig.into()))
            .await
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidArgument, "{system} {sig}");
    }
    assert_eq!(view(&shell).await.unknowns.len(), 1);
    shell.shutdown().await;
}

// ----- "Leads to" claims onto an existing connection (#108) -----

async fn add_wormhole_sig(shell: &Shell<Recorder>, map: &UiMapId, system: u32, sig: &str) {
    shell
        .add_signature(
            map.clone(),
            system,
            sig.into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn naming_a_connected_system_claims_the_sig_onto_its_open_end() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell.connect(map.clone(), J123555, J105443).await.unwrap();

    let outcome = shell
        .lead_to(
            map.clone(),
            J123555,
            "ABC-123".into(),
            J105443,
            ConnectionPick::Decide,
        )
        .await
        .unwrap();

    assert_eq!(outcome, LeadsTo::Done);
    let v = view(&shell).await;
    assert_eq!(v.connections.len(), 1, "no new connection");
    assert_eq!(v.connections[0].id, format!("{J105443}:{J123555}"));
    assert_eq!(
        v.connections[0].b_wormhole.sig_id.as_deref(),
        Some("ABC-123")
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn with_several_open_ends_the_member_picks_one_or_a_new_hole() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    // Two holes J123555–J105443, both open in J123555: the bare one, with
    // XYZ-999 claimed in J105443, and one named from JKL-012 there.
    shell.connect(map.clone(), J123555, J105443).await.unwrap();
    let bare = format!("{J105443}:{J123555}");
    add_wormhole_sig(&shell, &map, J105443, "XYZ-999").await;
    add_wormhole_sig(&shell, &map, J105443, "JKL-012").await;
    shell
        .claim_signature(map.clone(), bare.clone(), J105443, Some("XYZ-999".into()))
        .await
        .unwrap();
    shell
        .lead_to(
            map.clone(),
            J105443,
            "JKL-012".into(),
            J123555,
            ConnectionPick::New,
        )
        .await
        .unwrap();
    let founded = format!("{J105443}:{J123555}@{J105443}/JKL-012");

    let outcome = shell
        .lead_to(
            map.clone(),
            J123555,
            "ABC-123".into(),
            J105443,
            ConnectionPick::Decide,
        )
        .await
        .unwrap();

    let LeadsTo::Choose { connections } = outcome else {
        panic!("expected a choice, got {outcome:?}")
    };
    let ids: Vec<_> = connections
        .iter()
        .map(|h| h.connection_id.clone())
        .collect();
    assert_eq!(ids, [bare.clone(), founded.clone()]);
    assert_eq!(connections[0].far_sig_id.as_deref(), Some("XYZ-999"));
    assert_eq!(connections[1].far_sig_id.as_deref(), Some("JKL-012"));
    assert_eq!(view(&shell).await.unknowns.len(), 1, "nothing written yet");

    let outcome = shell
        .lead_to(
            map.clone(),
            J123555,
            "ABC-123".into(),
            J105443,
            ConnectionPick::Existing {
                connection_id: founded.clone(),
            },
        )
        .await
        .unwrap();

    assert_eq!(outcome, LeadsTo::Done);
    let v = view(&shell).await;
    let line = v.connections.iter().find(|c| c.id == founded).unwrap();
    assert_eq!(line.b_wormhole.sig_id.as_deref(), Some("ABC-123"));
    assert_eq!(v.connections.len(), 2);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_leads_to_search_lists_neighbours_with_an_open_end_first() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    let search = |query: &str| {
        let (shell, map, query) = (&shell, map.clone(), query.to_owned());
        async move {
            shell
                .search_leads_to(map, J123555, query)
                .await
                .unwrap()
                .into_iter()
                .map(|h| h.id)
                .collect::<Vec<_>>()
        }
    };
    assert!(search("").await.is_empty(), "no neighbours yet");

    shell.connect(map.clone(), J123555, J105443).await.unwrap();

    assert_eq!(search("").await, [J105443], "quick picks with no query");
    let hits = search("J1").await;
    assert_eq!(hits[0], J105443, "quick picks come first");
    assert_eq!(hits.iter().filter(|&&id| id == J105443).count(), 1);
    assert!(hits.len() > 1, "then the other matches");

    add_wormhole_sig(&shell, &map, J123555, "DEF-456").await;
    shell
        .claim_signature(
            map.clone(),
            format!("{J105443}:{J123555}"),
            J123555,
            Some("DEF-456".into()),
        )
        .await
        .unwrap();

    assert!(search("").await.is_empty(), "its end is claimed now");
    shell.shutdown().await;
}

/// D29 of #745.
#[tokio::test]
async fn connect_and_leads_to_map_a_new_hole_in_place_of_a_dead_connection() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    let bare = format!("{J105443}:{J123555}");
    // First seen long before today, it has outlived every hole type.
    let has_died = || shell.set_first_seen(map.clone(), bare.clone(), UtcMillis(0));
    shell.connect(map.clone(), J123555, J105443).await.unwrap();
    has_died().await.unwrap();

    shell.connect(map.clone(), J123555, J105443).await.unwrap();

    let fresh = line(&shell).await;
    assert_eq!(fresh.id, bare);
    assert!(fresh.first_seen.0 > 0);

    has_died().await.unwrap();
    let quick_picks = shell.search_leads_to(map.clone(), J123555, String::new());
    assert!(quick_picks.await.unwrap().is_empty(), "no open end");
    let decide = ConnectionPick::Decide;
    let led = shell.lead_to(map.clone(), J123555, "ABC-123".into(), J105443, decide);
    assert_eq!(led.await.unwrap(), LeadsTo::Done);

    let v = view(&shell).await;
    let ids: Vec<&str> = v.connections.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, [format!("{bare}@{J123555}/ABC-123")]);
    shell.shutdown().await;
}

#[tokio::test]
async fn leads_to_re_points_a_sig_claimed_later_and_a_founding_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    const J160837: u32 = 31000010;
    shell.connect(map.clone(), J123555, J105443).await.unwrap();
    shell
        .claim_signature(
            map.clone(),
            format!("{J105443}:{J123555}"),
            J123555,
            Some("ABC-123".into()),
        )
        .await
        .unwrap();
    let far = |v: &MapView| {
        let home = v.systems.iter().find(|s| s.id == J123555).unwrap();
        home.signatures[0].far_end.clone().unwrap()
    };
    assert!(!far(&view(&shell).await).founding, "claimed later");

    shell
        .lead_to(
            map.clone(),
            J123555,
            "ABC-123".into(),
            J160837,
            ConnectionPick::Decide,
        )
        .await
        .unwrap();

    let v = view(&shell).await;
    let far = far(&v);
    assert_eq!(far.system.id, J160837);
    assert!(far.founding);
    let bare = v
        .connections
        .iter()
        .find(|c| c.id == format!("{J105443}:{J123555}"))
        .unwrap();
    assert_eq!(bare.b_wormhole.sig_id, None, "un-claimed from the old hole");

    let outcome = shell
        .lead_to(
            map.clone(),
            J123555,
            "ABC-123".into(),
            J105443,
            ConnectionPick::Decide,
        )
        .await
        .unwrap();
    assert_eq!(outcome, LeadsTo::Done);
    let v = view(&shell).await;
    assert_eq!(v.connections.len(), 1, "its connection is removed");
    shell.shutdown().await;
}

// ----- A connection's size (#153) -----

#[tokio::test]
async fn a_connections_size_comes_from_its_end_that_is_not_a_k162() {
    for (h296_end, k162_end) in [(J123555, J105443), (J105443, J123555)] {
        let tmp = tempfile::tempdir().unwrap();
        let (shell, map, conn) = with_connection(tmp.path()).await;
        assert_eq!(line(&shell).await.size, None, "no hole type is known");

        shell
            .set_hole_type(map.clone(), conn.clone(), k162_end, Some("K162".into()))
            .await
            .unwrap();
        assert_eq!(line(&shell).await.size, None, "a lone K162 has no size");

        shell
            .set_hole_type(map.clone(), conn.clone(), h296_end, Some("H296".into()))
            .await
            .unwrap();
        let l = line(&shell).await;
        assert_eq!(l.size, Some(Size::Xl));
        let h296 = if l.a_wormhole.system == h296_end {
            &l.a_wormhole
        } else {
            &l.b_wormhole
        };
        assert_eq!(h296.details.as_ref().unwrap().size, Size::Xl);

        shell
            .mark_collapsed(map.clone(), conn.clone())
            .await
            .unwrap();
        assert_eq!(line(&shell).await.size, None, "a collapsed one has none");
        shell.shutdown().await;
    }
}

#[tokio::test]
async fn an_unknown_system_has_its_signatures_size() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    assert_eq!(unknown(&shell).await.size, None, "no hole type");

    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("H296".into()))
        .await
        .unwrap();
    assert_eq!(unknown(&shell).await.size, Some(Size::Xl));

    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("K162".into()))
        .await
        .unwrap();
    assert_eq!(unknown(&shell).await.size, None, "a K162");
    shell.shutdown().await;
}

// ----- A hand-set size (#256) -----

#[tokio::test]
async fn an_unknown_systems_size_is_set_by_hand_while_its_hole_type_gives_none() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    let set_size =
        |size: Option<Size>| shell.set_signature_size(map.clone(), J123555, "ABC-123".into(), size);
    let set_hole = |hole: &str| {
        shell.set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some(hole.into()))
    };

    set_size(Some(Size::L)).await.unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.size, Some(Size::L));
    assert!(!u.size_given);

    // An entered type that gives a size wins: H296 is XL.
    set_hole("H296").await.unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.size, Some(Size::Xl));
    assert!(u.size_given);

    // A K162 gives none, so the hand-set size, for the far end, counts.
    set_hole("K162").await.unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.size, Some(Size::L));
    assert!(!u.size_given);

    set_size(None).await.unwrap();
    assert_eq!(unknown(&shell).await.size, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_unknown_system_takes_a_size_only_for_a_real_signature() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;

    let e = shell
        .set_signature_size(map.clone(), J123555, "XYZ-999".into(), Some(Size::M))
        .await
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidArgument);
    assert_eq!(unknown(&shell).await.size, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_connections_size_is_set_by_hand_while_its_hole_types_give_none() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;

    shell
        .set_connection_size(map.clone(), conn.clone(), Some(Size::M))
        .await
        .unwrap();
    let l = line(&shell).await;
    assert_eq!(l.size, Some(Size::M));
    assert!(!l.size_given);

    // A K162 at one end still gives no size.
    shell
        .set_hole_type(map.clone(), conn.clone(), J105443, Some("K162".into()))
        .await
        .unwrap();
    assert_eq!(line(&shell).await.size, Some(Size::M));

    // The other end's type gives one, and it wins: N062 is L.
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("N062".into()))
        .await
        .unwrap();
    let l = line(&shell).await;
    assert_eq!(l.size, Some(Size::L));
    assert!(l.size_given);

    shell
        .set_connection_size(map.clone(), conn.clone(), None)
        .await
        .unwrap();
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, None)
        .await
        .unwrap();
    assert_eq!(line(&shell).await.size, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_hand_set_size_carries_over_on_claim_but_not_over_the_connections_own() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell.connect(map.clone(), J123555, J105443).await.unwrap();
    let conn = format!("{J105443}:{J123555}");
    add_wormhole_sig(&shell, &map, J123555, "XYZ-999").await;
    shell
        .set_signature_size(map.clone(), J123555, "ABC-123".into(), Some(Size::S))
        .await
        .unwrap();
    shell
        .set_signature_size(map.clone(), J123555, "XYZ-999".into(), Some(Size::Xl))
        .await
        .unwrap();

    shell
        .claim_signature(map.clone(), conn.clone(), J123555, Some("ABC-123".into()))
        .await
        .unwrap();
    assert_eq!(line(&shell).await.size, Some(Size::S), "carried over");

    // Claiming another signature there leaves the size the connection has.
    shell
        .claim_signature(map.clone(), conn.clone(), J123555, None)
        .await
        .unwrap();
    shell
        .claim_signature(map.clone(), conn.clone(), J123555, Some("XYZ-999".into()))
        .await
        .unwrap();
    assert_eq!(line(&shell).await.size, Some(Size::S));
    shell.shutdown().await;
}

// ----- Possible hole types of an unknown system (#257) -----

/// The unknown system's possible hole types as its chips show them, `★`
/// before a static; `None` when it offers none.
async fn chips(shell: &Shell<Recorder>) -> Option<Vec<String>> {
    unknown(shell).await.possible_hole_types.map(|types| {
        types
            .iter()
            .map(|p| format!("{}{}", if p.is_static { "★" } else { "" }, p.code))
            .collect()
    })
}

#[tokio::test]
async fn an_unknown_system_offers_its_possible_hole_types_statics_first() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _map) = with_unknown(tmp.path()).await;

    let chips = chips(&shell).await.expect("no type is entered");
    // The C2's statics (to null-sec, then to a C5), then K162, then the
    // rest by the class each leads into, then by code.
    assert_eq!(chips[..4], ["★E545", "★N062", "K162", "B274"]);
    assert_eq!(chips.iter().filter(|c| c.starts_with('★')).count(), 2);
    assert!(chips.contains(&"D382".to_owned()), "a C2 to C2 wanderer");
    assert!(
        !chips.contains(&"H296".to_owned()),
        "spawns only in C5 and C6"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_hand_set_class_narrows_the_possible_hole_types() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;

    shell
        .set_signature_class(map.clone(), J123555, "ABC-123".into(), Some("C5".into()))
        .await
        .unwrap();
    // From the C2 to a C5: the static N062, a K162 from a C5, or the C008
    // frigate hole.
    assert_eq!(chips(&shell).await.unwrap(), ["★N062", "K162", "C008"]);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_hand_set_size_narrows_the_possible_hole_types() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;

    shell
        .set_signature_size(map.clone(), J123555, "ABC-123".into(), Some(Size::S))
        .await
        .unwrap();
    // Only frigate holes: the C2's statics are L.
    let chips = chips(&shell).await.unwrap();
    assert_eq!(chips[..2], ["K162", "Q003"]);
    assert!(!chips.iter().any(|c| c.starts_with('★')));
    shell.shutdown().await;
}

#[tokio::test]
async fn a_picked_type_is_an_ordinary_entered_type_and_clearing_it_brings_the_chips_back() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    let before = chips(&shell).await.unwrap();

    // A pick is the ordinary hole type edit.
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("N062".into()))
        .await
        .unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.hole_type.as_deref(), Some("N062"));
    assert_eq!(u.class.as_deref(), Some("C5"));
    assert_eq!(u.size, Some(Size::L));
    assert_eq!(u.possible_hole_types, None, "a type is entered");

    // Clearing the field undoes it.
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some(" ".into()))
        .await
        .unwrap();
    assert_eq!(unknown(&shell).await.hole_type, None);
    assert_eq!(chips(&shell).await.unwrap(), before);
    shell.shutdown().await;
}

#[tokio::test]
async fn an_entered_type_stays_entered_when_inference_would_give_the_same_type() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    // To null-sec and S: only the Q003 frigate hole is left.
    shell
        .set_signature_class(map.clone(), J123555, "ABC-123".into(), Some("NS".into()))
        .await
        .unwrap();
    shell
        .set_signature_size(map.clone(), J123555, "ABC-123".into(), Some(Size::S))
        .await
        .unwrap();
    assert_eq!(
        unknown(&shell).await.inferred_hole_type.as_deref(),
        Some("Q003")
    );

    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("Q003".into()))
        .await
        .unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.hole_type.as_deref(), Some("Q003"), "still entered");
    assert_eq!(
        u.inferred_hole_type, None,
        "an entered type is never inferred"
    );
    assert_eq!(u.possible_hole_types, None);
    shell.shutdown().await;
}

// ----- Inferred type, class and size on an unknown system (#258) -----

/// Sets the hand-set class and size of the unknown system's signature.
async fn hand_set(shell: &Shell<Recorder>, map: &UiMapId, class: Option<&str>, size: Option<Size>) {
    shell
        .set_signature_class(
            map.clone(),
            J123555,
            "ABC-123".into(),
            class.map(Into::into),
        )
        .await
        .unwrap();
    shell
        .set_signature_size(map.clone(), J123555, "ABC-123".into(), size)
        .await
        .unwrap();
}

#[tokio::test]
async fn an_inferred_type_drives_an_unknown_systems_expiry_and_estimate() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    // From the C2 to null-sec and S: only the Q003 frigate hole is left,
    // which lives 4.5 hours.
    hand_set(&shell, &map, Some("NS"), Some(Size::S)).await;

    let u = unknown(&shell).await;
    assert_eq!(u.inferred_hole_type.as_deref(), Some("Q003"));
    assert_eq!(u.hole_type, None, "an inferred type is never entered");
    assert_eq!(u.possible_hole_types, None, "the chips hide once inferred");
    let lifetime = 9 * HOUR / 2;
    assert_eq!(u.expires_at.0, u.first_seen.0 + lifetime);
    let estimate = u.estimate.expect("the inferred type gives a lifetime");
    assert_eq!(estimate.expires_at.0, u.first_seen.0 + lifetime);
    shell.shutdown().await;
}

#[tokio::test]
async fn the_far_ends_inferred_type_gives_an_inferred_k162_its_size_and_expiry() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    // From the C2 into a drifter C14 only a K162 fits, whose other end can
    // only be a D382: L, living 16 hours.
    hand_set(&shell, &map, Some("C14"), None).await;

    let u = unknown(&shell).await;
    assert_eq!(u.inferred_hole_type.as_deref(), Some("K162"));
    assert_eq!(u.size, Some(Size::L));
    assert!(u.size_inferred);
    assert!(!u.size_given, "an inferred size can be set by hand");
    assert_eq!(u.class.as_deref(), Some("C14"));
    assert!(!u.class_inferred, "set by hand");
    assert_eq!(u.expires_at.0, u.first_seen.0 + 16 * HOUR);
    assert_eq!(u.estimate.unwrap().expires_at.0, u.first_seen.0 + 16 * HOUR);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_size_every_possible_type_agrees_on_is_inferred_while_several_are_left() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    // From the C2 to high-sec: a B274, or a K162 from an L hole.
    hand_set(&shell, &map, Some("HS"), None).await;

    let u = unknown(&shell).await;
    assert_eq!(u.inferred_hole_type, None);
    assert_eq!(chips(&shell).await.unwrap(), ["K162", "B274"]);
    assert_eq!((u.size, u.size_inferred), (Some(Size::L), true));
    assert_eq!(u.class.as_deref(), Some("HS"));
    assert!(!u.class_inferred && !u.class_given);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_class_every_possible_type_agrees_on_is_inferred_while_several_are_left() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let map = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(map.clone(), J105443).await.unwrap();
    shell
        .add_signature(
            map.clone(),
            J105443,
            "ABC-123".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    // From the C1, an L hole can only be one to Pochven, or a K162 from one.
    shell
        .set_signature_size(map.clone(), J105443, "ABC-123".into(), Some(Size::L))
        .await
        .unwrap();

    let u = unknown(&shell).await;
    assert_eq!(u.inferred_hole_type, None);
    assert_eq!(u.possible_hole_types.map(|p| p.len()), Some(3));
    assert_eq!(u.class.as_deref(), Some("Pochven"));
    assert!(u.class_inferred);
    assert!(!u.class_given, "an inferred class can be set by hand");
    assert_eq!((u.size, u.size_inferred), (Some(Size::L), false));
    // The row and the ghost card show the same class.
    let view = view(&shell).await;
    let card = view.systems.iter().find(|s| s.id == J105443).unwrap();
    assert_eq!(card.signatures[0].class.as_deref(), Some("Pochven"));
    shell.shutdown().await;
}

#[tokio::test]
async fn an_entered_types_class_and_size_are_given_not_inferred() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("N062".into()))
        .await
        .unwrap();

    let u = unknown(&shell).await;
    assert_eq!(u.inferred_hole_type, None);
    assert_eq!(u.class.as_deref(), Some("C5"));
    assert!(u.class_given && !u.class_inferred);
    assert_eq!(u.size, Some(Size::L));
    assert!(u.size_given && !u.size_inferred);
    shell.shutdown().await;
}

#[tokio::test]
async fn nothing_inferred_is_written_so_it_goes_once_its_facts_do() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    let before = chips(&shell).await.unwrap();
    hand_set(&shell, &map, Some("NS"), Some(Size::S)).await;
    assert_eq!(
        unknown(&shell).await.inferred_hole_type.as_deref(),
        Some("Q003")
    );

    // Clearing the hand-set class and size leaves nothing inferred behind:
    // no type, class or size was ever written.
    hand_set(&shell, &map, None, None).await;
    let u = unknown(&shell).await;
    assert_eq!(u.hole_type, None);
    assert_eq!(u.inferred_hole_type, None);
    assert_eq!((u.class, u.size), (None, None));
    assert_eq!(u.expires_at.0, u.first_seen.0 + 48 * HOUR);
    assert_eq!(chips(&shell).await.unwrap(), before);
    shell.shutdown().await;
}

// ----- Possible and inferred types on connections (#259) -----

const J135100: u32 = 31001881; // C5, static H296
const J172943: u32 = 31001883; // C5, static H296

/// A shell with an active map holding one connection between `a` and `b`,
/// and its ID.
async fn connected(dir: &Path, a: u32, b: u32) -> (Shell<Recorder>, UiMapId, String) {
    let shell = open(dir).await;
    let id = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(id.clone(), a).await.unwrap();
    shell.connect(id.clone(), a, b).await.unwrap();
    (shell, id, format!("{}:{}", a.min(b), a.max(b)))
}

/// A connection end's possible hole types as its chips show them, `★`
/// before a static; `None` when it offers none.
fn end_chips(w: &WormholeLine) -> Option<Vec<String>> {
    w.possible_hole_types.as_ref().map(|types| {
        types
            .iter()
            .map(|p| format!("{}{}", if p.is_static { "★" } else { "" }, p.code))
            .collect()
    })
}

#[tokio::test]
async fn the_far_end_of_an_h296_connection_is_an_inferred_k162() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = connected(tmp.path(), J135100, J172943).await;
    shell
        .set_hole_type(map.clone(), conn.clone(), J135100, Some("H296".into()))
        .await
        .unwrap();

    let l = line(&shell).await;
    let (near, far) = (&l.a_wormhole, &l.b_wormhole);
    assert_eq!(near.hole_type.as_deref(), Some("H296"));
    assert_eq!(near.inferred_hole_type, None, "entered, so never inferred");
    assert_eq!(end_chips(near), None, "a type is entered");
    assert_eq!(far.hole_type, None, "nothing inferred is written");
    assert_eq!(far.inferred_hole_type.as_deref(), Some("K162"));
    assert_eq!(end_chips(far), None, "the chips hide once inferred");
    // Both ends lead into a known system, which gives the class.
    assert_eq!(near.class.as_deref(), Some("C5"));
    assert_eq!(far.class.as_deref(), Some("C5"));
    // The pair's size, given by the H296.
    assert_eq!(l.size, Some(Size::Xl));
    assert!(l.size_given && !l.size_inferred);
    shell.shutdown().await;
}

const TANOO: u32 = 30000001; // high-sec
const SENTINEL_MZ: u32 = 31000001; // drifter C14, static D382

#[tokio::test]
async fn an_inferred_type_drives_a_connections_size_and_expiry() {
    let tmp = tempfile::tempdir().unwrap();
    // Between high-sec and a C14 only one pair fits: an S877 in high-sec,
    // a K162 in the C14. An S877 is L and lives 16 hours.
    let (shell, _map, _conn) = connected(tmp.path(), TANOO, SENTINEL_MZ).await;

    let l = line(&shell).await;
    let (hs, c14) = (&l.a_wormhole, &l.b_wormhole);
    assert_eq!(hs.hole_type, None, "nothing inferred is written");
    assert_eq!(hs.inferred_hole_type.as_deref(), Some("S877"));
    assert_eq!(c14.inferred_hole_type.as_deref(), Some("K162"));
    assert_eq!((end_chips(hs), end_chips(c14)), (None, None));
    assert_eq!(hs.class.as_deref(), Some("C14"));
    assert_eq!(c14.class.as_deref(), Some("HS"));
    assert_eq!((l.size, l.size_inferred), (Some(Size::L), true));
    assert!(!l.size_given, "an inferred size can be set by hand");
    let estimate = l.estimate.expect("the inferred type gives a lifetime");
    assert_eq!(estimate.expires_at.0, l.first_seen.0 + 16 * HOUR);
    assert_eq!(estimate.eol4h_at.0, l.first_seen.0 + 12 * HOUR);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_pick_on_one_end_leaves_the_other_end_inferred() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = connected(tmp.path(), J135100, J172943).await;
    let l = line(&shell).await;
    for w in [&l.a_wormhole, &l.b_wormhole] {
        let chips = end_chips(w).expect("no type is entered or inferred");
        // A K162 the far C5's static could pair with, then the C5's static.
        assert_eq!(chips[..2], ["★K162", "★H296"]);
    }

    // A pick is the ordinary hole type edit, on the clicked end alone.
    shell
        .set_hole_type(map.clone(), conn.clone(), J172943, Some("H296".into()))
        .await
        .unwrap();
    let l = line(&shell).await;
    assert_eq!(l.b_wormhole.hole_type.as_deref(), Some("H296"));
    assert_eq!(l.a_wormhole.hole_type, None, "the other end is not written");
    assert_eq!(l.a_wormhole.inferred_hole_type.as_deref(), Some("K162"));
    assert_eq!(end_chips(&l.a_wormhole), None);
    // The K162 end shows the pair's data.
    assert_eq!(l.estimate.unwrap().expires_at.0, l.first_seen.0 + 24 * HOUR);

    // Clearing the pick brings both ends' chips back.
    shell
        .set_hole_type(map.clone(), conn.clone(), J172943, None)
        .await
        .unwrap();
    let l = line(&shell).await;
    assert_eq!(l.a_wormhole.inferred_hole_type, None);
    assert!(end_chips(&l.a_wormhole).is_some() && end_chips(&l.b_wormhole).is_some());
    assert_eq!(l.estimate, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_hand_set_connection_size_narrows_and_counts_only_while_no_type_gives_one() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = connected(tmp.path(), J135100, J172943).await;
    let set_size = |size| shell.set_connection_size(map.clone(), conn.clone(), size);

    set_size(Some(Size::S)).await.unwrap();
    let l = line(&shell).await;
    assert_eq!(l.size, Some(Size::S));
    assert!(!l.size_inferred && !l.size_given, "set by hand");
    let chips = end_chips(&l.a_wormhole).unwrap();
    assert!(!chips.contains(&"★H296".to_owned()), "an H296 is XL");
    assert!(chips.contains(&"C008".to_owned()), "a frigate hole to a C5");

    // An entered type gives the size, and the hand-set one doesn't count.
    shell
        .set_hole_type(map.clone(), conn.clone(), J135100, Some("H296".into()))
        .await
        .unwrap();
    let l = line(&shell).await;
    assert_eq!(l.size, Some(Size::Xl));
    assert!(l.size_given);
    assert_eq!(
        l.b_wormhole.inferred_hole_type.as_deref(),
        Some("K162"),
        "the overridden size narrows nothing"
    );

    shell
        .set_hole_type(map.clone(), conn.clone(), J135100, None)
        .await
        .unwrap();
    assert_eq!(line(&shell).await.size, Some(Size::S), "counts again");
    shell.shutdown().await;
}

#[tokio::test]
async fn merged_twins_show_what_both_entries_infer() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let map = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(map.clone(), J135100).await.unwrap();
    add_wormhole_sig(&shell, &map, J135100, "ABC-123").await;
    // One entry from a jump, one founded on the signature: shown as one
    // connection (ADR 0010).
    shell.connect(map.clone(), J135100, J172943).await.unwrap();
    shell
        .lead_to(
            map.clone(),
            J135100,
            "ABC-123".into(),
            J172943,
            ConnectionPick::New,
        )
        .await
        .unwrap();
    let bare = format!("{J135100}:{J172943}");
    let founded = format!("{J135100}:{J172943}@{J135100}/ABC-123");
    shell
        .set_hole_type(map.clone(), bare.clone(), J135100, Some("H296".into()))
        .await
        .unwrap();

    let v = view(&shell).await;
    assert_eq!(v.connections.len(), 1, "shown as one");
    let l = &v.connections[0];
    assert_eq!(l.id, founded);
    assert_eq!(l.a_wormhole.sig_id.as_deref(), Some("ABC-123"));
    assert_eq!(l.a_wormhole.hole_type.as_deref(), Some("H296"));
    assert_eq!(l.b_wormhole.inferred_hole_type.as_deref(), Some("K162"));
    assert_eq!(l.estimate.unwrap().expires_at.0, l.first_seen.0 + 24 * HOUR);

    // A size set through either entry is the merged one's.
    shell
        .set_hole_type(map.clone(), founded.clone(), J135100, None)
        .await
        .unwrap();
    shell
        .set_connection_size(map.clone(), bare.clone(), Some(Size::S))
        .await
        .unwrap();
    let v = view(&shell).await;
    assert_eq!(v.connections.len(), 1);
    let l = &v.connections[0];
    assert_eq!(l.a_wormhole.hole_type, None);
    assert_eq!((l.size, l.size_inferred), (Some(Size::S), false));
    assert!(
        !end_chips(&l.a_wormhole)
            .unwrap()
            .contains(&"★H296".to_owned())
    );
    shell.shutdown().await;
}

// ----- Known values on the signature row (#260) -----

/// The row of signature `sig` in `system`.
async fn row_of(shell: &Shell<Recorder>, system: u32, sig: &str) -> SignatureLine {
    let view = view(shell).await;
    let card = view.systems.iter().find(|s| s.id == system).unwrap();
    card.signatures
        .iter()
        .find(|l| l.sig_id == sig)
        .unwrap()
        .clone()
}

/// What a row lists of its unclaimed signature: type, class and size.
fn known(row: &SignatureLine) -> (Option<&str>, Option<&str>, Option<Size>) {
    (row.hole_type.as_deref(), row.class.as_deref(), row.size)
}

#[tokio::test]
async fn a_row_lists_an_inferred_type_class_and_size_the_same_as_entered_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    // From the C2 into a drifter C14 only a K162 fits, whose other end can
    // only be a D382: the type and its size L are inferred.
    hand_set(&shell, &map, Some("C14"), None).await;
    let inferred = row_of(&shell, J123555, "ABC-123").await;
    assert_eq!(known(&inferred), (Some("K162"), Some("C14"), Some(Size::L)));

    // Entering the same type gives the same row.
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("K162".into()))
        .await
        .unwrap();
    assert_eq!(
        known(&row_of(&shell, J123555, "ABC-123").await),
        known(&inferred)
    );

    // From the C1, an L hole can only be one to Pochven, or a K162 from
    // one: the class is inferred.
    shell.connect(map.clone(), J123555, J105443).await.unwrap();
    shell
        .add_signature(
            map.clone(),
            J105443,
            "DEF-456".into(),
            ScanGroup::Signature,
            SignatureGroup::Wormhole,
            None,
        )
        .await
        .unwrap();
    shell
        .set_signature_size(map.clone(), J105443, "DEF-456".into(), Some(Size::L))
        .await
        .unwrap();
    assert_eq!(
        known(&row_of(&shell, J105443, "DEF-456").await),
        (None, Some("Pochven"), Some(Size::L))
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_row_with_nothing_known_carries_no_values() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, _map) = with_unknown(tmp.path()).await;
    // Many types are still possible, agreeing on no class or size.
    assert!(unknown(&shell).await.possible_hole_types.is_some());
    assert_eq!(
        known(&row_of(&shell, J123555, "ABC-123").await),
        (None, None, None)
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn a_claimed_rows_far_end_carries_its_connections_size() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell
        .lead_to(
            map.clone(),
            J123555,
            "ABC-123".into(),
            J105443,
            ConnectionPick::Decide,
        )
        .await
        .unwrap();
    let far = row_of(&shell, J123555, "ABC-123").await.far_end.unwrap();
    assert_eq!(far.size, None, "nothing gives a size");

    shell
        .set_connection_size(map.clone(), far.connection_id.clone(), Some(Size::M))
        .await
        .unwrap();
    let row = row_of(&shell, J123555, "ABC-123").await;
    assert_eq!(row.far_end.as_ref().unwrap().size, Some(Size::M));
    assert_eq!(known(&row), (None, None, None), "the far end carries them");

    shell
        .set_hole_type(
            map.clone(),
            far.connection_id.clone(),
            J123555,
            Some("N062".into()),
        )
        .await
        .unwrap();
    let far = row_of(&shell, J123555, "ABC-123").await.far_end.unwrap();
    assert_eq!(far.hole_type.as_deref(), Some("N062"));
    assert_eq!(far.size, Some(Size::L), "the hole type's size wins");
    shell.shutdown().await;
}

#[tokio::test]
async fn a_claimed_rows_hole_type_and_size_are_entered_or_inferred_alike() {
    let tmp = tempfile::tempdir().unwrap();
    // Between high-sec and a C14 only an S877 (L) to a K162 fits (#259).
    let (shell, map, conn) = connected(tmp.path(), TANOO, SENTINEL_MZ).await;
    add_wormhole_sig(&shell, &map, TANOO, "ABC-123").await;
    shell
        .claim_signature(map.clone(), conn.clone(), TANOO, Some("ABC-123".into()))
        .await
        .unwrap();

    let far = row_of(&shell, TANOO, "ABC-123").await.far_end.unwrap();
    assert_eq!(far.hole_type.as_deref(), Some("S877"), "inferred");
    assert_eq!(far.size, Some(Size::L));
    shell.shutdown().await;
}

// ----- Warnings when the facts can't all be true (#261) -----

const J160650: u32 = 31000880; // C3, static U210
const KUHARAH: u32 = 30000021; // Pochven, static C729

#[tokio::test]
async fn an_h296_entered_in_a_c3_warns_that_no_type_fits() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let map = shell.create_map("Home".into()).await.unwrap();
    shell.add_home(map.clone(), J160650).await.unwrap();
    add_wormhole_sig(&shell, &map, J160650, "ABC-123").await;
    let u = unknown(&shell).await;
    assert!(
        !u.no_type_fits && !u.warning,
        "nothing entered, nothing wrong"
    );

    // An H296 spawns only in C5s and C6s. The edit isn't blocked.
    shell
        .set_signature_hole(map.clone(), J160650, "ABC-123".into(), Some("H296".into()))
        .await
        .unwrap();
    let u = unknown(&shell).await;
    assert_eq!(u.hole_type.as_deref(), Some("H296"), "still entered");
    assert!(u.no_type_fits);
    assert!(u.warning, "the line to the unknown system shows a ⚠");
    assert_eq!((u.overridden_class, u.overridden_size), (None, None));
    assert!(
        row_of(&shell, J160650, "ABC-123").await.warning,
        "the row shows a ⚠"
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn both_ends_entered_as_k162_warns_that_no_type_fits_at_both_ends() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = connected(tmp.path(), J135100, J172943).await;
    add_wormhole_sig(&shell, &map, J135100, "ABC-123").await;
    shell
        .claim_signature(map.clone(), conn.clone(), J135100, Some("ABC-123".into()))
        .await
        .unwrap();
    for system in [J135100, J172943] {
        shell
            .set_hole_type(map.clone(), conn.clone(), system, Some("K162".into()))
            .await
            .unwrap();
    }

    let l = line(&shell).await;
    for w in [&l.a_wormhole, &l.b_wormhole] {
        assert_eq!(w.hole_type.as_deref(), Some("K162"), "both stay entered");
        assert!(w.no_type_fits, "under each end's type field");
        assert_eq!(w.overridden_class, None);
    }
    assert_eq!(l.overridden_size, None);
    assert!(l.warning, "the map line shows a ⚠");
    assert!(
        row_of(&shell, J135100, "ABC-123").await.warning,
        "and the claimed row"
    );

    // Clearing one end leaves a pair that fits, and the warning goes.
    shell
        .set_hole_type(map.clone(), conn.clone(), J172943, None)
        .await
        .unwrap();
    let l = line(&shell).await;
    assert!(!l.warning && !l.a_wormhole.no_type_fits && !l.b_wormhole.no_type_fits);
    assert!(!row_of(&shell, J135100, "ABC-123").await.warning);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_hand_set_class_a_known_far_system_beats_warns_until_cleared() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    // Marked as leading to a C5, then found to lead to the C1.
    shell
        .set_signature_class(map.clone(), J123555, "ABC-123".into(), Some("C5".into()))
        .await
        .unwrap();
    assert!(!unknown(&shell).await.warning, "nothing overrides it yet");
    shell
        .lead_to(
            map.clone(),
            J123555,
            "ABC-123".into(),
            J105443,
            ConnectionPick::Decide,
        )
        .await
        .unwrap();

    let l = line(&shell).await;
    let end = &l.b_wormhole;
    assert_eq!(end.system, J123555);
    assert_eq!(
        end.class.as_deref(),
        Some("C1"),
        "the far system's class wins"
    );
    assert_eq!(
        end.overridden_class.as_deref(),
        Some("C5"),
        "named to clear"
    );
    assert!(!end.no_type_fits);
    assert_eq!(l.a_wormhole.overridden_class, None);
    assert!(l.warning, "the map line shows a ⚠");
    assert!(
        row_of(&shell, J123555, "ABC-123").await.warning,
        "and the row"
    );

    // "Clear C5" is the ordinary edit with no class.
    shell
        .set_signature_class(map.clone(), J123555, "ABC-123".into(), None)
        .await
        .unwrap();
    let l = line(&shell).await;
    assert_eq!(l.b_wormhole.overridden_class, None);
    assert!(!l.warning);
    assert!(!row_of(&shell, J123555, "ABC-123").await.warning);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_hand_set_size_the_hole_type_beats_warns_until_cleared() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    // Set to S by hand, then N062 entered, which is L. Neither edit is
    // blocked.
    shell
        .set_signature_size(map.clone(), J123555, "ABC-123".into(), Some(Size::S))
        .await
        .unwrap();
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("N062".into()))
        .await
        .unwrap();

    let u = unknown(&shell).await;
    assert_eq!(u.size, Some(Size::L), "the hole type's size wins");
    assert!(u.size_given);
    assert_eq!(u.overridden_size, Some(Size::S), "named to clear");
    assert_eq!(u.overridden_class, None);
    assert!(!u.no_type_fits && u.warning);
    assert!(row_of(&shell, J123555, "ABC-123").await.warning);

    // "Clear S" is the ordinary edit with no size.
    shell
        .set_signature_size(map.clone(), J123555, "ABC-123".into(), None)
        .await
        .unwrap();
    let u = unknown(&shell).await;
    assert_eq!((u.overridden_size, u.warning), (None, false));
    assert!(!row_of(&shell, J123555, "ABC-123").await.warning);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_hand_set_connection_size_the_hole_type_beats_warns_until_cleared() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = connected(tmp.path(), J135100, J172943).await;
    shell
        .set_connection_size(map.clone(), conn.clone(), Some(Size::S))
        .await
        .unwrap();
    shell
        .set_hole_type(map.clone(), conn.clone(), J135100, Some("H296".into()))
        .await
        .unwrap();

    let l = line(&shell).await;
    assert_eq!(l.size, Some(Size::Xl));
    assert_eq!(l.overridden_size, Some(Size::S), "named to clear");
    for w in [&l.a_wormhole, &l.b_wormhole] {
        assert!(!w.no_type_fits);
    }
    assert!(l.warning);

    shell
        .set_connection_size(map.clone(), conn.clone(), None)
        .await
        .unwrap();
    let l = line(&shell).await;
    assert_eq!((l.overridden_size, l.warning), (None, false));
    shell.shutdown().await;
}

#[tokio::test]
async fn a_jump_that_contradicts_a_picked_type_only_warns() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    // N062, the C2's static to a C5, is picked ...
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("N062".into()))
        .await
        .unwrap();
    assert!(!unknown(&shell).await.warning);
    // ... then a jump shows it leads to the C1.
    shell
        .lead_to(
            map.clone(),
            J123555,
            "ABC-123".into(),
            J105443,
            ConnectionPick::Decide,
        )
        .await
        .unwrap();

    let l = line(&shell).await;
    let end = &l.b_wormhole;
    assert_eq!(end.system, J123555);
    assert_eq!(end.hole_type.as_deref(), Some("N062"), "never rewritten");
    assert!(end.no_type_fits && l.a_wormhole.no_type_fits);
    assert!(l.warning);
    assert!(row_of(&shell, J123555, "ABC-123").await.warning);
    shell.shutdown().await;
}

#[tokio::test]
async fn data_gaps_never_warn() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = connected(tmp.path(), J135100, KUHARAH).await;
    // O753 leads to Pochven but has no spawn data: it may sit in the C5.
    shell
        .set_hole_type(map.clone(), conn.clone(), J135100, Some("O753".into()))
        .await
        .unwrap();
    let l = line(&shell).await;
    assert!(!l.a_wormhole.no_type_fits && !l.b_wormhole.no_type_fits);
    assert!(!l.warning);

    // C729 has no target class: it may lead to the C5.
    shell
        .set_hole_type(map.clone(), conn.clone(), J135100, None)
        .await
        .unwrap();
    shell
        .set_hole_type(map.clone(), conn.clone(), KUHARAH, Some("C729".into()))
        .await
        .unwrap();
    let l = line(&shell).await;
    assert!(!l.a_wormhole.no_type_fits && !l.b_wormhole.no_type_fits);
    assert!(!l.warning);
    shell.shutdown().await;
}

// ----- Hole type suggestions (#311) -----

/// The suggestions at `end` for `prefix`, `★` before a static.
async fn suggestions(
    shell: &Shell<Recorder>,
    map: &UiMapId,
    end: HoleTypeEnd,
    prefix: &str,
) -> Vec<String> {
    shell
        .search_hole_types(map.clone(), end, prefix.into())
        .await
        .unwrap()
        .iter()
        .map(|p| format!("{}{}", if p.is_static { "★" } else { "" }, p.code))
        .collect()
}

fn unknown_end() -> HoleTypeEnd {
    HoleTypeEnd::Unknown {
        system_id: J123555,
        sig_id: "ABC-123".into(),
    }
}

#[tokio::test]
async fn an_unknown_systems_hole_type_field_suggests_codes_by_prefix() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;

    assert_eq!(
        suggestions(&shell, &map, unknown_end(), "N0").await[0],
        "★N062"
    );
    assert_eq!(
        suggestions(&shell, &map, unknown_end(), "k1").await,
        ["K162"]
    );
    assert!(
        suggestions(&shell, &map, unknown_end(), "X999")
            .await
            .is_empty()
    );
    assert!(
        suggestions(&shell, &map, unknown_end(), "")
            .await
            .is_empty()
    );
    shell.shutdown().await;
}

#[tokio::test]
async fn fitting_types_come_first_even_once_a_type_is_entered() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map) = with_unknown(tmp.path()).await;
    shell
        .set_signature_hole(map.clone(), J123555, "ABC-123".into(), Some("N062".into()))
        .await
        .unwrap();

    // The C2's static E545 still fits, as if N062 weren't entered; every
    // other E type follows in code order, unflagged, once each.
    let e = suggestions(&shell, &map, unknown_end(), "e").await;
    assert_eq!(e[0], "★E545");
    let rest = &e[1..];
    assert!(rest.iter().all(|c| c.starts_with('E')));
    let mut sorted = rest.to_vec();
    sorted.sort();
    sorted.dedup();
    assert_eq!(rest, sorted, "the others in code order, no duplicates");
    assert!(rest.len() > 1);
    shell.shutdown().await;
}

#[tokio::test]
async fn a_connection_ends_suggestions_count_the_other_end() {
    let tmp = tempfile::tempdir().unwrap();
    let (shell, map, conn) = with_connection(tmp.path()).await;
    let end = |system_id| HoleTypeEnd::Connection {
        connection: conn.clone(),
        system_id,
    };
    // H296 entered on the C2's end: the C1's end can only be a K162, first.
    shell
        .set_hole_type(map.clone(), conn.clone(), J123555, Some("H296".into()))
        .await
        .unwrap();
    let k = suggestions(&shell, &map, end(J105443), "k").await;
    assert_eq!(k[0].trim_start_matches('★'), "K162");
    // The C2's own end ignores its H296: a K162 still fits there too.
    let near = suggestions(&shell, &map, end(J123555), "k").await;
    assert_eq!(near[0].trim_start_matches('★'), "K162");
    assert_eq!(
        suggestions(&shell, &map, end(J123555), "h29").await,
        ["H296"]
    );
    shell.shutdown().await;
}
