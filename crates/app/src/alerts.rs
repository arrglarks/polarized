//! Alerts for kill warnings (spec #382 §8.5–8.6): the sound, the desktop
//! notification and what it says. Which systems alert, and when, is
//! [`KillWarnings`](crate::kill_warnings::KillWarnings)'s to decide.
//!
//! [`Shell::start_alerts`](crate::Shell::start_alerts) hands them to an
//! [`Alerter`], on threads of their own: a slow audio device or notification
//! daemon holds up nothing else.

mod sound;
mod system;

use polarized_runtime::Timestamp;

use crate::topic::KillWarning;

pub use system::SystemAlerter;

/// What makes the user notice an alert: the OS in the app, a recorder in
/// tests. Its methods may block. Each is called on one thread, but they are
/// called at the same time.
pub trait Alerter: Send + Sync + 'static {
    /// Whether the user is in Polarized's window, so that they see its
    /// notices: not behind another window, and not minimised.
    fn window_has_focus(&self) -> bool;

    /// Plays the warning sound.
    fn play_sound(&self) -> Result<(), String>;

    /// Sends a desktop notification that makes no sound of its own.
    fn notify(&self, notification: &DesktopNotification) -> Result<(), String>;
}

/// A notification shown by the OS, outside Polarized's window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopNotification {
    pub title: String,
    pub body: String,
}

impl DesktopNotification {
    /// The one for all of `alerting` at `now`: the systems that alert
    /// together, the nearest first. `None` if there are none.
    pub(crate) fn about(alerting: &[KillWarning], now: Timestamp) -> Option<Self> {
        let (nearest, others) = alerting.split_first()?;
        let mut from = distance(nearest);
        if others.is_empty() {
            let kills = counted(nearest.count, "kill");
            let latest = &nearest.latest;
            let ship = latest.type_name.as_deref().unwrap_or("Unknown type");
            let ago = ago(latest.killed_at.0, now.0);
            // It begins the sentence here.
            from[..1].make_ascii_uppercase();
            return Some(Self {
                title: format!("{kills} in {}", nearest.system_name),
                body: format!("{from}. Latest: {ship}, {ago}."),
            });
        }
        let others: Vec<&str> = others.iter().map(|w| w.system_name.as_str()).collect();
        Some(Self {
            title: format!("Kills in {} systems nearby", alerting.len()),
            body: format!(
                "Nearest: {}, {from}. Also {}.",
                nearest.system_name,
                listed(&others)
            ),
        })
    }
}

/// How far a system is from its nearest character: "2 jumps from Arr", or
/// "where Arr is". The notice is read out with the same words, which are
/// `warningText`'s in the UI's `kills.ts`: keep the two alike.
fn distance(warning: &KillWarning) -> String {
    let character = &warning.character;
    match warning.jumps {
        0 => format!("where {character} is"),
        jumps => format!("{} from {character}", counted(jumps, "jump")),
    }
}

fn counted(n: u32, what: &str) -> String {
    let plural = if n == 1 { "" } else { "s" };
    format!("{n} {what}{plural}")
}

/// How long ago `at` was at `now`, in UTC ms. A kill that warns is at most
/// 15 minutes old.
fn ago(at: i64, now: i64) -> String {
    match now.saturating_sub(at) / 60_000 {
        ..1 => "less than a minute ago".into(),
        minutes => format!("{minutes} min ago"),
    }
}

/// "Tama", "Tama and Hek", "Tama, Hek and Amarr".
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [name] => (*name).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topic::{KillLine, KillmailId, UtcMillis};

    const NOW: i64 = 1_800_000_000_000;

    fn warning(system: &str, jumps: u32, count: u32, seconds_ago: i64) -> KillWarning {
        KillWarning {
            system_id: 31_000_001,
            system_name: system.into(),
            class: Some("C1".into()),
            jumps,
            character: "Arr".into(),
            count,
            latest: KillLine {
                killmail_id: KillmailId(1),
                type_name: Some("Loki".into()),
                npc_only: false,
                isk: None,
                killed_at: UtcMillis(NOW - seconds_ago * 1000),
            },
        }
    }

    /// The title and body for `alerting`.
    fn text(alerting: &[KillWarning]) -> (String, String) {
        let DesktopNotification { title, body } =
            DesktopNotification::about(alerting, Timestamp(NOW)).unwrap();
        (title, body)
    }

    fn both(title: &str, body: &str) -> (String, String) {
        (title.into(), body.into())
    }

    #[test]
    fn one_system_says_how_many_how_far_and_what_was_last() {
        assert_eq!(
            text(&[warning("J123456", 2, 2, 4 * 60 + 59)]),
            both(
                "2 kills in J123456",
                "2 jumps from Arr. Latest: Loki, 4 min ago."
            )
        );
        assert_eq!(
            text(&[warning("Tama", 1, 1, 59)]),
            both(
                "1 kill in Tama",
                "1 jump from Arr. Latest: Loki, less than a minute ago."
            )
        );
    }

    #[test]
    fn at_0_jumps_it_says_where_the_character_is() {
        assert_eq!(
            text(&[warning("Tama", 0, 1, 60)]),
            both("1 kill in Tama", "Where Arr is. Latest: Loki, 1 min ago.")
        );
        assert_eq!(
            text(&[warning("Tama", 0, 1, 0), warning("Hek", 1, 1, 0)]).1,
            "Nearest: Tama, where Arr is. Also Hek."
        );
    }

    #[test]
    fn several_systems_share_one() {
        let mut alerting = vec![
            warning("J123456", 1, 1, 0),
            warning("Tama", 2, 5, 0),
            warning("Hek", 3, 1, 0),
        ];
        assert_eq!(
            text(&alerting),
            both(
                "Kills in 3 systems nearby",
                "Nearest: J123456, 1 jump from Arr. Also Tama and Hek."
            )
        );
        alerting.push(warning("Amarr", 3, 1, 0));
        assert_eq!(
            text(&alerting).1,
            "Nearest: J123456, 1 jump from Arr. Also Tama, Hek and Amarr."
        );
    }

    #[test]
    fn a_type_without_a_name_and_a_kill_still_to_come_read_well() {
        let mut odd = warning("Hek", 2, 1, -30);
        odd.latest.type_name = None;
        assert_eq!(
            text(&[odd]).1,
            "2 jumps from Arr. Latest: Unknown type, less than a minute ago."
        );
        assert_eq!(DesktopNotification::about(&[], Timestamp(NOW)), None);
    }
}
