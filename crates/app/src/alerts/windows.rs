//! Desktop notifications on Windows: toasts. Windows asks for no
//! permission.

use std::path::Path;

use tauri_winrt_notification::Toast;

use super::DesktopNotification;

pub(super) struct Desktop {
    /// Which app Windows shows the toasts as coming from.
    app_id: String,
}

impl Desktop {
    pub(super) fn new(app: &tauri::AppHandle) -> Self {
        // Windows only shows toasts of an app it knows. The installer gives
        // the Start menu's shortcut this ID. A build run from Cargo's target
        // directory has no shortcut, and borrows PowerShell's ID and name,
        // as with Tauri's notification plugin.
        let exe = std::env::current_exe().unwrap_or_default();
        let app_id = if is_cargos(&exe) {
            Toast::POWERSHELL_APP_ID.to_owned()
        } else {
            app.config().identifier.clone()
        };
        Self { app_id }
    }

    pub(super) fn notify(&self, notification: &DesktopNotification) -> Result<(), String> {
        Toast::new(&self.app_id)
            .title(&notification.title)
            .text1(&notification.body)
            // Silent. Otherwise it plays Windows's own.
            .sound(None)
            .show()
            .map_err(|e| e.to_string())
    }
}

/// Whether `exe` is where Cargo builds it.
fn is_cargos(exe: &Path) -> bool {
    exe.parent()
        .is_some_and(|dir| dir.ends_with("target/debug") || dir.ends_with("target/release"))
}
