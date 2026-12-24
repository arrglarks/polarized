//! Desktop notifications on Linux, over D-Bus as the Desktop Notifications
//! Specification has it. There is no permission to ask for.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use zbus::blocking::{Connection, connection};
use zbus::zvariant::Value;

use super::DesktopNotification;

/// How long the notification daemon may take to answer.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The name of the `.desktop` file and of the icon the packages install.
const DESKTOP_ENTRY: &str = "Polarized";
const ICON: &str = "polarized";

pub(super) struct Desktop {
    /// Kept between notifications: GNOME takes one away once the connection
    /// that sent it is closed.
    bus: Mutex<Option<Connection>>,
}

impl Desktop {
    pub(super) fn new(_app: &tauri::AppHandle) -> Self {
        Self {
            bus: Mutex::default(),
        }
    }

    pub(super) fn notify(&self, notification: &DesktopNotification) -> Result<(), String> {
        let mut bus = self.bus.lock().unwrap_or_else(|e| e.into_inner());
        let connection = match bus.take() {
            Some(connection) => connection,
            None => connect().map_err(|e| format!("no session bus: {e}"))?,
        };
        send(&connection, notification).map_err(|e| e.to_string())?;
        // One that failed is made anew next time.
        *bus = Some(connection);
        Ok(())
    }
}

fn connect() -> zbus::Result<Connection> {
    connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()
}

fn send(connection: &Connection, notification: &DesktopNotification) -> zbus::Result<()> {
    let hints = HashMap::from([
        ("suppress-sound", Value::from(true)),
        ("desktop-entry", Value::from(DESKTOP_ENTRY)),
    ]);
    const NO_ACTIONS: [&str; 0] = [];
    let interface = "org.freedesktop.Notifications";
    connection.call_method(
        Some(interface),
        "/org/freedesktop/Notifications",
        Some(interface),
        "Notify",
        &(
            "Polarized",
            // Replaces no earlier one.
            0u32,
            ICON,
            notification.title.as_str(),
            markup(&notification.body),
            &NO_ACTIONS[..],
            hints,
            // Shown for as long as the desktop likes.
            -1i32,
        ),
    )?;
    Ok(())
}

/// `text` as the body has it, where some daemons read simple markup.
fn markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
