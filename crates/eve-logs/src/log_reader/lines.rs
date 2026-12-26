//! Tells the lines that name the system a character arrived in from all
//! others (R6 to R9), in each of the client's languages.

use std::time::SystemTime;

use polarized_sde::Sde;

use super::Place;

/// How the client words an arrival in one of its languages.
struct Language {
    /// The sender of the client's own lines.
    sender: &'static str,
    /// The channel's name, which stands before the colon.
    local: &'static str,
    /// Words that can follow the system's name.
    ending: &'static str,
    /// Its word for a system it doesn't name, as in Abyssal deadspace.
    unknown: &'static str,
}

/// All of them (R6), from the client's own language files (#532).
const LANGUAGES: [Language; 8] = [
    // English
    Language {
        sender: "EVE System",
        local: "Local",
        ending: "",
        unknown: "Unknown",
    },
    // German
    Language {
        sender: "EVE-System",
        local: "Lokal",
        ending: "",
        unknown: "Unbekannt",
    },
    // French
    Language {
        sender: "Système EVE",
        local: "Local",
        ending: "",
        unknown: "Inconnu",
    },
    // Spanish
    Language {
        sender: "Sistema EVE",
        local: "Local",
        ending: "",
        unknown: "Desconocido",
    },
    // Russian
    Language {
        sender: "Система EVE",
        local: "Локальный",
        ending: "",
        unknown: "Неизвестно",
    },
    // Chinese
    Language {
        sender: "EVE系统",
        local: "本地",
        ending: "",
        unknown: "未知",
    },
    // Japanese
    Language {
        sender: "EVE システム",
        local: "ローカル",
        ending: "に変更されました",
        unknown: "不明",
    },
    // Korean
    Language {
        sender: "이브 시스템",
        local: "지역",
        ending: "채널로 변경",
        unknown: "알 수 없음",
    },
];

/// What the client says about its connection (R9). Seen in English only.
const ABOUT_THE_CONNECTION: [&str; 2] = [
    "Connection to chat server lost",
    "Reconnected to chat server",
];

/// What a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Line {
    /// The client says when and where the character arrived.
    Arrival(SystemTime, Place),
    /// The client says something that isn't known.
    Unrecognised,
    /// Any other, such as a player's (R9).
    Ignored,
}

pub(super) fn read(line: &str) -> Line {
    let Some((language, at, text)) = by_client(line) else {
        return Line::Ignored;
    };
    if ABOUT_THE_CONNECTION.contains(&text.trim_end()) {
        return Line::Ignored;
    }
    match language.system_name(text).zip(time(at)) {
        Some((name, at)) => Line::Arrival(at, place(name)),
        None => Line::Unrecognised,
    }
}

/// If the client wrote `line`, its language, the time stamped on it and the
/// text.
fn by_client(line: &str) -> Option<(&'static Language, &str, &str)> {
    // Every line has a byte order mark of its own.
    let line = line.trim_start_matches('\u{feff}').strip_prefix("[ ")?;
    let (at, message) = line.split_once(" ] ")?;
    // The first separator: a player can type one.
    let (sender, text) = message.split_once(" > ")?;
    let language = LANGUAGES.iter().find(|l| l.sender == sender)?;
    Some((language, at, text))
}

impl Language {
    /// The name in `text`, a message of the client's, if it says where the
    /// character arrived.
    fn system_name<'a>(&self, text: &'a str) -> Option<&'a str> {
        // The words before the channel's name don't matter, nor do further
        // uses of it among them.
        let name = text.match_indices(self.local).find_map(|(at, local)| {
            let after = text[at + local.len()..].trim_start();
            after.strip_prefix([':', '：'])
        })?;
        let name = without(name.trim(), self.ending);
        // The client can mark a translated name with an asterisk.
        Some(without(without(name, "."), "*"))
    }
}

/// `name` without `ending`, if it ends in it.
fn without<'a>(name: &'a str, ending: &str) -> &'a str {
    name.strip_suffix(ending).unwrap_or(name).trim_end()
}

/// The time in `text`, such as `2026.08.27 19:25:21`: EVE time, which is UTC.
fn time(text: &str) -> Option<SystemTime> {
    humantime::parse_rfc3339_weak(&text.replace('.', "-")).ok()
}

/// What a client means by `name`. A setting can show English names in any
/// language, so the line's own doesn't matter (R7, R8).
fn place(name: &str) -> Place {
    if LANGUAGES.iter().any(|l| l.unknown == name) {
        return Place::Unknown;
    }
    match Sde::embedded().systems_named(name)[..] {
        [system] => Place::System(system.id),
        _ => Place::Unusable,
    }
}
