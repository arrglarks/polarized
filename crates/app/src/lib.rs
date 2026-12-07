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
//! `store` or `core`'s storage, and on `sde` for static data, which it
//! resolves into the topics (`map_view.rs`) so the UI holds none.

use std::path::Path;

use tauri::{Manager, RunEvent};

mod commands;
mod error;
mod map_view;
mod shell;
pub mod topic;

pub use error::{CommandError, ErrorKind};
pub use shell::{COMBINE_WINDOW, Shell, Sink, UiEvent};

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
            commands::get_active_map_view,
            commands::add_home,
            commands::remove_home,
            commands::pin_system,
            commands::unpin_system,
            commands::edit_system,
            commands::add_connection,
            commands::search_systems,
            commands::select_system,
            commands::paste_scan,
            commands::set_signature,
            commands::remove_signatures,
        ])
        .events(tauri_specta::collect_events![
            topic::Installation,
            topic::Maps,
            topic::Notice,
            topic::ActiveMapView,
        ])
}

/// Writes the TypeScript bindings for [`specta_builder`] to `path`.
pub fn export_bindings(path: &Path) -> Result<(), String> {
    specta_builder()
        .export(specta_typescript::Typescript::default(), path)
        .map_err(|e| e.to_string())
}

/// Runs the app until the user quits.
pub fn run() {
    let builder = specta_builder();
    let app = tauri::Builder::default()
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            let data_dir = app.path().app_data_dir()?;
            let shell =
                tauri::async_runtime::block_on(Shell::open(data_dir, app.handle().clone()))?;
            app.manage(shell);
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
