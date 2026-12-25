//! Tells the lines that name the system a character arrived in from all
//! others (R6 to R9). For now, only an English client's.

use std::time::SystemTime;

use polarized_sde::Sde;

use super::Place;

/// When and where `line` says the character arrived. `None` for every other
/// line, such as a player's.
pub(super) fn arrival(line: &str) -> Option<(SystemTime, Place)> {
    // Every line has a byte order mark of its own.
    let line = line.trim_start_matches('\u{feff}').strip_prefix("[ ")?;
    let (at, message) = line.split_once(" ] ")?;
    // The first separator: a player can type one.
    let (sender, text) = message.split_once(" > ")?;
    if sender != "EVE System" {
        return None;
    }
    let (_, after) = text.split_once("Local")?;
    let name = after.trim_start().strip_prefix(':')?.trim();
    Some((time(at)?, place(name)))
}

/// The time in `text`, such as `2026.08.27 19:25:21`: EVE time, which is UTC.
fn time(text: &str) -> Option<SystemTime> {
    humantime::parse_rfc3339_weak(&text.replace('.', "-")).ok()
}

/// What a client means by `name`.
fn place(name: &str) -> Place {
    if name == "Unknown" {
        return Place::Unknown;
    }
    match Sde::embedded().systems_named(name)[..] {
        [system] => Place::System(system.id),
        _ => Place::Unusable,
    }
}
