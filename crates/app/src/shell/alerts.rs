//! Raising alerts for kill warnings (spec #382 §8.5–8.6): one sound and,
//! unless the user is in Polarized's window, one desktop notification for
//! all the systems that alert at about the same time.

use std::sync::mpsc::{SyncSender, sync_channel};

use super::*;
use crate::alerts::{Alerter, DesktopNotification};

/// How long after a system alerts others still join it, for one sound and
/// one notification. A kill reader gets kills one file at a time, so two
/// that belong together can come apart.
pub const ALERT_WINDOW: Duration = Duration::from_secs(1);

impl<S: Sink> Shell<S> {
    /// Raises an alert through `alerter` for each system that alerts, until
    /// shutdown. The notices don't wait for it. Called once, within a Tokio
    /// runtime.
    pub fn start_alerts(&self, alerter: impl Alerter) {
        self.start_alerts_combining(alerter, ALERT_WINDOW)
    }

    /// [`start_alerts`](Self::start_alerts) combining the alerts within
    /// `window` instead of [`ALERT_WINDOW`], for tests.
    pub fn start_alerts_combining(&self, alerter: impl Alerter, window: Duration) {
        let alerting = raise_alerts(self.shared.clone(), Arc::new(alerter), window);
        self.tasks().push(tokio::spawn(alerting));
    }
}

/// Takes the systems that alert from the model, combined over `window`, to
/// `alerter`. It may take its time over a sound or a notification, so each
/// has a thread, which ends with this task.
async fn raise_alerts<S: Sink>(
    shared: Arc<Shared<S>>,
    alerter: Arc<impl Alerter>,
    window: Duration,
) {
    let sounds = {
        let alerter = alerter.clone();
        on_a_thread("alert sounds", move |()| alerter.play_sound())
    };
    let notifications = on_a_thread("notifications", move |notification| {
        if alerter.window_has_focus() {
            return Ok(());
        }
        alerter.notify(&notification)
    });
    loop {
        shared.alerts_wanted.notified().await;
        // A system that joined the last alert woke this too.
        if shared.model().alerting.is_empty() {
            continue;
        }
        tokio::time::sleep(window).await;
        let Some(notification) = shared.take_alerts() else {
            continue;
        };
        let settings = shared.kill_settings();
        // Dropped if the thread is that far behind, or gone.
        if settings.sound {
            let _ = sounds.try_send(());
        }
        if settings.desktop_notification {
            let _ = notifications.try_send(notification);
        }
    }
}

impl<S: Sink> Shared<S> {
    /// The notification for the systems that alerted since the last call, if
    /// any did.
    fn take_alerts(&self) -> Option<DesktopNotification> {
        let mut model = self.model();
        let mut alerting = std::mem::take(&mut model.alerting);
        // More kills may have come since.
        for current in self.kill_warnings(&model) {
            if let Some(warning) = alerting.get_mut(&current.system_id) {
                *warning = current;
            }
        }
        let mut alerting: Vec<_> = alerting.into_values().collect();
        // As the notices are.
        alerting.sort_by_key(|warning| (warning.jumps, warning.system_id));
        DesktopNotification::about(&alerting, model.kills_at?)
    }
}

/// Starts a thread named `name` that does `job` with each thing sent to it,
/// and logs what fails. It ends once the sender is dropped. While it is busy
/// one more can wait: the sound or notification for an older alert is no use
/// by the time it recovers.
fn on_a_thread<T: Send + 'static>(
    name: &'static str,
    job: impl Fn(T) -> Result<(), String> + Send + 'static,
) -> SyncSender<T> {
    let (sender, received) = sync_channel(1);
    let started = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            for thing in received {
                if let Err(e) = job(thing) {
                    eprintln!("{name}: {e}");
                }
            }
        });
    if let Err(e) = started {
        eprintln!("couldn't start the thread for {name}: {e}");
    }
    sender
}
