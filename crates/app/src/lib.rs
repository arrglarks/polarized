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
//!   POLARIZED_UPDATE_BINDINGS=1 cargo test -p polarized-app --test bindings
//!   ```
//!
//!   Without the variable that test fails when the committed file is stale.
//!
//! `app` depends on `runtime` for everything about maps, never directly on
//! `store` or `core`'s storage, on `sde` for static data, which it resolves
//! into the topics (`map_view.rs`) so the UI holds none, and on `esi` for
//! characters.
//!
//! # EVE SSO client ID
//!
//! Logins use the client ID Polarized is registered under with CCP. To use
//! another application's, set `POLARIZED_SSO_CLIENT_ID`, either when running
//! the app or when building it (the run-time value wins). That application
//! must have the callback `http://localhost:52746/callback` and the scopes
//! `esi-location.read_location.v1`, `esi-location.read_ship_type.v1` and
//! `esi-location.read_online.v1`.

use std::path::{Path, PathBuf};

use tauri::{Manager, RunEvent, WindowEvent};

mod args;
mod clipboard;
mod commands;
#[cfg(feature = "e2e")]
mod e2e;
mod error;
mod map_view;
mod shell;
pub mod topic;

pub use clipboard::{CLIPBOARD_POLL, Clipboard, SystemClipboard};
pub use error::{CommandError, ErrorKind};
pub use shell::{COMBINE_WINDOW, Login, POLL_TICK, PRESENCE_INTERVAL, Shell, Sink, UiEvent};

/// Every command and event the UI can use.
pub fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        // Topics and notices only travel from Rust to the UI, so one shape
        // per type is enough.
        .disable_serde_phases()
        .commands(tauri_specta::collect_commands![
            commands::get_installation,
            commands::get_maps,
            commands::list_maps,
            commands::set_active_map,
            commands::create_map,
            commands::rename_map,
            commands::get_characters,
            commands::login_character,
            commands::logout_character,
            commands::set_character_switch,
            commands::confirm_shared_characters,
            commands::get_presence,
            commands::get_active_map_view,
            commands::add_home,
            commands::remove_home,
            commands::pin_system,
            commands::unpin_system,
            commands::set_label_and_notes,
            commands::connect,
            commands::search_systems,
            commands::select_system,
            commands::paste_scan,
            commands::set_signature,
            commands::remove_signatures,
            commands::set_wormhole,
            commands::report_eol,
            commands::report_mass,
            commands::mark_collapsed,
            commands::set_first_seen,
            commands::set_eol_threshold,
        ])
        .events(tauri_specta::collect_events![
            topic::Installation,
            topic::Maps,
            topic::Characters,
            topic::Notice,
            topic::ActiveMapView,
            topic::Presence,
        ])
}

/// Writes the TypeScript bindings for [`specta_builder`] to `path`.
pub fn export_bindings(path: &Path) -> Result<(), String> {
    specta_builder()
        .export(specta_typescript::Typescript::default(), path)
        .map_err(|e| e.to_string())
}

/// The OS data directory, the real EVE SSO and ESI.
#[cfg(not(feature = "e2e"))]
fn data_dir_and_login(os_data_dir: PathBuf) -> (PathBuf, Login) {
    (os_data_dir, Login::system())
}

/// As without the `e2e` feature, unless the command line overrides them.
#[cfg(feature = "e2e")]
fn data_dir_and_login(os_data_dir: PathBuf) -> (PathBuf, Login) {
    let overrides = e2e::Overrides::from_args();
    let login = overrides.login().unwrap_or_else(Login::system);
    (overrides.data_dir.unwrap_or(os_data_dir), login)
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
            let (data_dir, login) = data_dir_and_login(app.path().app_data_dir()?);
            let shell =
                tauri::async_runtime::block_on(Shell::open(data_dir, app.handle().clone(), login))?;
            app.manage(shell);
            // Watch the clipboard for scanner pastes. Find out which logins
            // still work, without holding up the window, then start polling
            // ESI for the characters' locations.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let shell = handle.state::<Shell<tauri::AppHandle>>();
                shell.watch_clipboard(SystemClipboard::default());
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
