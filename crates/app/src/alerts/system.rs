//! The alerts of the real app: the default audio device and the desktop's
//! own notifications.
//!
//! What sends the notification is made per OS, rather than with Tauri's
//! notification plugin: that can't make one silent on Linux, never asks for
//! permission on macOS and goes through an API Apple has deprecated there,
//! and brings a second D-Bus library.

use tauri::Manager;

use super::{Alerter, DesktopNotification, sound};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod desktop;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod desktop;
#[cfg(windows)]
#[path = "windows.rs"]
mod desktop;

/// Sounds and desktop notifications through the OS.
pub struct SystemAlerter {
    app: tauri::AppHandle,
    desktop: desktop::Desktop,
}

impl SystemAlerter {
    pub fn new(app: tauri::AppHandle) -> Self {
        let desktop = desktop::Desktop::new(&app);
        Self { app, desktop }
    }
}

impl Alerter for SystemAlerter {
    /// Waits for the main thread's answer.
    fn window_has_focus(&self) -> bool {
        self.app.webview_windows().values().any(|window| {
            window.is_focused().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
        })
    }

    fn play_sound(&self) -> Result<(), String> {
        sound::play_warning()
    }

    fn notify(&self, notification: &DesktopNotification) -> Result<(), String> {
        self.desktop.notify(notification)
    }
}
