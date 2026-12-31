//! Polarized desktop app: the Tauri shell, the Rust–UI contract (ADR 0008)
//! and the Svelte UI in `ui/`.
//!
//! - [`Shell`] holds the open [`Installation`](polarized_runtime::Installation)
//!   and the model the UI's **state topics** are built from. It doesn't know
//!   about Tauri beyond the [`Sink`] it pushes to, so it is tested without a
//!   window.
//! - [`topic`] defines what the UI sees. Each topic has a `get_*` command and
//!   a typed event carrying its whole value; see that module for how to add
//!   one.
//! - `commands.rs` holds the Tauri commands, thin wrappers over [`Shell`].
//!   They return `Result<T, CommandError>`.
//! - [`specta_builder`] registers every command and event, and generates
//!   `ui/src/lib/bindings.ts`. Regenerate it after changing any of them:
//!
//!   ```sh
//!   POLARIZED_UPDATE_BINDINGS=1 cargo test -p polarized-app --test it bindings::
//!   ```
//!
//!   Without the variable that test fails when the committed file is stale.
//!
//! `app` depends on `runtime` for everything about maps, never directly on
//! `store` or `core`'s storage, on `sde` for static data, which it resolves
//! into the topics (`map_view.rs`) so the UI holds none, on `esi` for
//! characters, on `eve-logs` to read their Local chat logs and for what counts
//! as their jumps, on `eve-scout` for EVE-Scout's feed, on `zkillboard` for
//! zKillboard's, and on `releases` for the check for new versions.
//!
//! # EVE SSO client ID
//!
//! Logins use the client ID Polarized is registered under with CCP. To use
//! another application's, set `POLARIZED_SSO_CLIENT_ID`, either when running
//! the app or when building it (the run-time value wins). That application
//! must have the callback `http://localhost:52746/callback` and the scopes
//! `esi-location.read_location.v1`, `esi-location.read_ship_type.v1`,
//! `esi-location.read_online.v1` and `publicData`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tauri::{Manager, RunEvent, WindowEvent};

mod about;
mod alerts;
mod args;
mod clipboard;
mod commands;
#[cfg(feature = "e2e")]
mod e2e;
mod error;
mod folder_picker;
mod kill_warnings;
mod map_view;
mod shell;
pub mod topic;

pub use alerts::{Alerter, DesktopNotification, SystemAlerter};
pub use clipboard::{CLIPBOARD_POLL, Clipboard, SystemClipboard};
pub use error::{CommandError, ErrorKind};
pub use folder_picker::{FolderPicker, SystemFolderPicker};
pub use polarized_gate::EsiAffiliations;
pub use polarized_net_arti::TorStatus;
pub use shell::{
    ALERT_WINDOW, COMBINE_WINDOW, INVITE_TIMEOUT, LOG_NOTICE_AFTER, LOG_TICK, Login, Network,
    OpenOptions, POLL_TICK, PRESENCE_INTERVAL, Shell, Sink, UiEvent,
};

/// Every command and event the UI can use.
pub fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        // Topics and notices only travel from Rust to the UI, so one shape
        // per type is enough.
        .disable_serde_phases()
        // The most corporations and alliances an access policy holds.
        .constant("POLICY_MAX", polarized_runtime::AccessPolicy::MAX_IDS)
        .commands(tauri_specta::collect_commands![
            commands::get_installation,
            commands::get_maps,
            commands::list_maps,
            commands::set_active_map,
            commands::create_map,
            commands::create_gated_map,
            commands::resolve_policy_name,
            commands::policy_suggestions,
            commands::resolve_acl_character,
            commands::edit_acl,
            commands::rename_map,
            commands::set_eve_scout_import,
            commands::open_eve_scout,
            commands::open_zkillboard,
            commands::set_update_check,
            commands::set_kills,
            commands::set_warning_range,
            commands::set_kill_sound,
            commands::set_kill_notification,
            commands::set_route_preference,
            commands::set_route_eol,
            commands::set_route_mass,
            commands::set_smallest_route_hole,
            commands::set_log_reading,
            commands::choose_log_folder,
            commands::use_default_log_folders,
            commands::dismiss_log_notice,
            commands::dismiss_new_version,
            commands::open_release,
            commands::get_about,
            commands::open_repository,
            commands::open_issue_tracker,
            commands::get_characters,
            commands::login_character,
            commands::cancel_login,
            commands::logout_character,
            commands::set_character_switch,
            commands::set_presence_shown,
            commands::switch_off_last_character,
            commands::confirm_shared_characters,
            commands::get_presence,
            commands::get_kills,
            commands::get_destinations,
            commands::pick_destination,
            commands::add_private_destination,
            commands::remove_private_destination,
            commands::add_map_destination,
            commands::remove_map_destination,
            commands::dismiss_kill_warning,
            commands::open_kill,
            commands::open_system_kills,
            commands::get_active_map_view,
            commands::get_web_picture,
            commands::save_web_picture,
            commands::add_home,
            commands::remove_home,
            commands::pin_system,
            commands::unpin_system,
            commands::remove_system,
            commands::set_label,
            commands::set_notes,
            commands::connect,
            commands::search_systems,
            commands::search_leads_to,
            commands::search_hole_types,
            commands::lead_to,
            commands::lead_to_unknown,
            commands::resolve_conflict,
            commands::select_system,
            commands::paste_scan,
            commands::add_signature,
            commands::set_signature_kind,
            commands::set_signature_name,
            commands::remove_signatures,
            commands::preview_missing_removal,
            commands::set_hole_type,
            commands::set_connection_size,
            commands::claim_signature,
            commands::dismiss_signature_prompt,
            commands::dismiss_removal_offer,
            commands::report_eol,
            commands::clear_eol,
            commands::report_mass,
            commands::clear_mass,
            commands::set_signature_hole,
            commands::set_signature_class,
            commands::set_signature_size,
            commands::report_signature_eol,
            commands::clear_signature_eol,
            commands::report_signature_mass,
            commands::clear_signature_mass,
            commands::mark_collapsed,
            commands::set_first_seen,
            commands::preview_connection_removal,
            commands::remove_signature,
            commands::cancel_removal,
            commands::confirm_removal,
            commands::tidied_up,
            commands::undo,
            commands::forget_undo,
            commands::get_active_map_peers,
            commands::copy_invite,
            commands::preview_invite,
            commands::join_map,
            commands::leave_map,
            commands::leave_map_anyway,
            commands::add_manager,
            commands::remove_manager,
            commands::hand_over_ownership,
            commands::decline_previous_owner,
        ])
        .events(tauri_specta::collect_events![
            topic::Installation,
            topic::Maps,
            topic::Characters,
            topic::Notice,
            topic::ActiveMapView,
            topic::Presence,
            topic::Kills,
            topic::Destinations,
            topic::ActiveMapPeers,
        ])
}

/// Writes the TypeScript bindings for [`specta_builder`] to `path`.
pub fn export_bindings(path: &Path) -> Result<(), String> {
    specta_builder()
        .export(specta_typescript::Typescript::default(), path)
        .map_err(|e| e.to_string())
}

/// What the app runs with: where its data is, how characters log in, and
/// how maps reach peers.
struct Setup {
    data_dir: PathBuf,
    login: Login,
    network: Network,
    /// The Tor client, to bootstrap once the maps are open.
    tor: Tor,
    /// How often gated maps re-check.
    recheck: polarized_runtime::RecheckTiming,
    /// Where EVE-Scout's feed is.
    eve_scout: polarized_eve_scout::EveScoutConfig,
    /// Where to look for new versions.
    releases: polarized_releases::ReleasesConfig,
    /// Where zKillboard's feed is.
    zkillboard: polarized_zkillboard::ZkillboardConfig,
    /// Where to look for EVE's logs.
    log_places: polarized_eve_logs::LogPlaces,
    /// Asks the user for the folder of EVE's logs.
    folder_picker: Arc<dyn FolderPicker>,
    /// How long that folder is unreadable before the user is told.
    log_notice_after: Duration,
    /// Whether kill warnings make a sound and send desktop notifications.
    alerts: bool,
}

/// The OS data directory, the real EVE SSO and ESI, and Tor.
#[cfg(not(feature = "e2e"))]
async fn setup(os_data_dir: PathBuf, app: tauri::AppHandle) -> std::io::Result<Setup> {
    let (network, tor) = tor(&os_data_dir);
    Ok(Setup {
        data_dir: os_data_dir,
        login: Login::system(),
        network,
        tor,
        recheck: polarized_runtime::RecheckTiming::Standard,
        eve_scout: polarized_eve_scout::EveScoutConfig::eve_scout(),
        releases: polarized_releases::ReleasesConfig::github(),
        zkillboard: polarized_zkillboard::ZkillboardConfig::zkillboard(),
        log_places: polarized_eve_logs::LogPlaces::of_this_computer(),
        folder_picker: Arc::new(SystemFolderPicker::new(app)),
        log_notice_after: shell::LOG_NOTICE_AFTER,
        alerts: true,
    })
}

/// As without the `e2e` feature, unless the command line overrides them.
#[cfg(feature = "e2e")]
async fn setup(os_data_dir: PathBuf, _: tauri::AppHandle) -> std::io::Result<Setup> {
    let overrides = e2e::Overrides::from_args();
    let login = overrides.login().unwrap_or_else(Login::system);
    let data_dir = overrides.data_dir.clone().unwrap_or(os_data_dir);
    let (network, tor) = match overrides.network() {
        Some(network) => (network?, None),
        None => tor(&data_dir),
    };
    Ok(Setup {
        data_dir,
        login,
        network,
        tor,
        recheck: overrides.recheck(),
        eve_scout: e2e::eve_scout(),
        releases: overrides.releases(),
        zkillboard: overrides.zkillboard(),
        log_places: overrides.log_places(),
        folder_picker: overrides.folder_picker(),
        log_notice_after: overrides.log_notice_after(),
        alerts: overrides.alerts,
    })
}

/// The Tor client, if the app uses Tor.
type Tor = Option<Arc<polarized_net_arti::ArtiTransport>>;

/// The Tor client in `<data_dir>/tor`, not started yet. This can't fail: if
/// Tor can't start, the maps work offline and the `installation` topic says
/// Tor failed while it retries.
fn tor(data_dir: &Path) -> (Network, Tor) {
    let arti = Arc::new(polarized_net_arti::ArtiTransport::open(
        &data_dir.join("tor"),
    ));
    let network = Network {
        transport: arti.clone(),
        tor: arti.status(),
    };
    (network, Some(arti))
}

/// Quits as closing the window does, saying goodbye to every map's peers,
/// when the OS asks the app to stop: SIGTERM (such as at logout) or Ctrl+C
/// in a terminal.
fn quit_on_signal(handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            let Ok(mut terminate) = signal(SignalKind::terminate()) else {
                return;
            };
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
        }
        #[cfg(not(unix))]
        if tokio::signal::ctrl_c().await.is_err() {
            return;
        }
        handle.exit(0);
    });
}

/// Runs the app until the user quits.
pub fn run() {
    let builder = specta_builder();
    let app = tauri::Builder::default()
        .invoke_handler(builder.invoke_handler())
        .on_window_event(|window, event| {
            // A scan copied while the window was in the background, in case
            // polling can't see the clipboard (#13).
            if let WindowEvent::Focused(true) = event
                && let Some(shell) = window.try_state::<Shell<tauri::AppHandle>>()
            {
                shell.read_clipboard();
            }
        })
        .setup(move |app| {
            builder.mount_events(app);
            let os_data_dir = app.path().app_data_dir()?;
            let handle = app.handle().clone();
            let (shell, tor, alerts) = tauri::async_runtime::block_on(async move {
                let Setup {
                    data_dir,
                    login,
                    network,
                    tor,
                    recheck,
                    eve_scout,
                    releases,
                    zkillboard,
                    log_places,
                    folder_picker,
                    log_notice_after,
                    alerts,
                } = setup(os_data_dir, handle.clone()).await?;
                let options = OpenOptions {
                    network,
                    recheck,
                    eve_scout,
                    releases,
                    zkillboard: Some(zkillboard),
                    log_places,
                    folder_picker,
                    log_notice_after,
                    ..OpenOptions::default()
                };
                let shell = Shell::open_with(data_dir, handle, login, options).await?;
                Ok::<_, Box<dyn std::error::Error>>((shell, tor, alerts))
            })?;
            app.manage(shell);
            // Every map works offline at once; Tor connects in the
            // background, retrying until it can.
            if let Some(tor) = tor {
                tauri::async_runtime::block_on(async move { tor.bootstrap() });
            }
            quit_on_signal(app.handle().clone());
            // Watch the clipboard for scanner pastes, fetch EVE-Scout's
            // and zKillboard's feeds, alert the user to kill warnings, keep
            // routes right as connections age, hide the chains that everyone
            // has left for a while and check for new versions. Read
            // the characters' Local chat logs, which needs no answer from
            // EVE's servers. Find out which logins still work, without holding
            // up the window, then start polling ESI for the characters'
            // locations.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let shell = handle.state::<Shell<tauri::AppHandle>>();
                shell.start_eve_scout();
                if alerts {
                    shell.start_alerts(SystemAlerter::new(handle.clone()));
                }
                shell.start_kills();
                shell.start_ageing_routes();
                shell.start_ending_waits();
                shell.start_update_checks();
                shell.watch_clipboard(SystemClipboard::default());
                shell.start_reading_logs();
                shell.check_characters().await;
                shell.start_polling();
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the app couldn't start");
    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Some(shell) = app.try_state::<Shell<tauri::AppHandle>>()
        {
            tauri::async_runtime::block_on(shell.shutdown());
        }
    });
}
