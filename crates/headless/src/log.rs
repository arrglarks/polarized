//! Log lines on stderr, for a terminal or for journald.
//!
//! Under systemd (`$JOURNAL_STREAM` set) each line starts with its syslog
//! priority (`<6>`), which journald reads as the entry's level, and has no
//! timestamp of its own. In a terminal the level is coloured. Otherwise
//! (a pipe, a file) lines are plain, with a timestamp.

use std::fmt;
use std::io::{IsTerminal, Write};
use std::sync::OnceLock;
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warn,
    Info,
}

impl Level {
    fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
        }
    }

    fn priority(self) -> u8 {
        match self {
            Self::Error => 3,
            Self::Warn => 4,
            Self::Info => 6,
        }
    }

    fn colour(self) -> &'static str {
        match self {
            Self::Error => "\x1b[31m",
            Self::Warn => "\x1b[33m",
            Self::Info => "\x1b[32m",
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Style {
    Journal,
    Terminal,
    Plain,
}

fn style() -> Style {
    static STYLE: OnceLock<Style> = OnceLock::new();
    *STYLE.get_or_init(|| {
        if std::env::var_os("JOURNAL_STREAM").is_some() {
            Style::Journal
        } else if std::io::stderr().is_terminal() {
            Style::Terminal
        } else {
            Style::Plain
        }
    })
}

/// Writes one log line. Use the [`info!`](crate::info), [`warn!`](crate::warn)
/// and [`error!`](crate::error) macros.
pub fn write(level: Level, args: fmt::Arguments<'_>) {
    let line = match style() {
        Style::Journal => format!("<{}>{args}\n", level.priority()),
        Style::Terminal => format!(
            "{} {}{:5}\x1b[0m {args}\n",
            humantime::format_rfc3339_seconds(SystemTime::now()),
            level.colour(),
            level.name(),
        ),
        Style::Plain => format!(
            "{} {:5} {args}\n",
            humantime::format_rfc3339_seconds(SystemTime::now()),
            level.name(),
        ),
    };
    // One write per line, so lines from different tasks don't interleave.
    let _ = std::io::stderr().lock().write_all(line.as_bytes());
}

#[macro_export]
macro_rules! info {
    ($($arg:tt)*) => { $crate::log::write($crate::log::Level::Info, format_args!($($arg)*)) };
}

#[macro_export]
macro_rules! warn {
    ($($arg:tt)*) => { $crate::log::write($crate::log::Level::Warn, format_args!($($arg)*)) };
}

#[macro_export]
macro_rules! error {
    ($($arg:tt)*) => { $crate::log::write($crate::log::Level::Error, format_args!($($arg)*)) };
}
