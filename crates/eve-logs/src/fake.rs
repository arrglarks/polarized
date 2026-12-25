//! A stand-in for an EVE client that writes a chat log, for tests here and
//! in `app` (feature `fake`).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A chat log as an English client writes it, byte for byte: UTF-16LE, with
/// a byte order mark at the start of the file and of every line.
#[derive(Debug)]
pub struct FakeLog {
    path: PathBuf,
}

impl FakeLog {
    /// The Local chat log of `character_id`, named `listener`, who logged in
    /// at `started`: a new file in the EVE logs folder `logs`, with nothing
    /// in it but its header.
    pub fn start(logs: &Path, character_id: u64, listener: &str, started: SystemTime) -> Self {
        Self::start_channel(logs, character_id, listener, started, "Local", "local")
    }

    /// The same for the channel named `channel`, whose ID is `channel_id`.
    pub fn start_channel(
        logs: &Path,
        character_id: u64,
        listener: &str,
        started: SystemTime,
        channel: &str,
        channel_id: &str,
    ) -> Self {
        let folder = logs.join("Chatlogs");
        fs::create_dir_all(&folder).expect("the logs folder can be made");
        let session = eve_time(started);
        let digits = session.replace(['.', ':'], "").replace(' ', "_");
        let log = Self {
            path: folder.join(format!("{channel}_{digits}_{character_id}.txt")),
        };
        let ruler = format!("{}{}\n\n", " ".repeat(8), "-".repeat(63));
        let fields = [
            ("Channel ID:", channel_id),
            ("Channel Name:", channel),
            ("Listener:", listener),
            ("Session started:", &session),
        ];
        let fields: String = fields
            .iter()
            .map(|(key, value)| format!("{}{key:<17}{value}\n", " ".repeat(10)))
            .collect();
        log.write(&utf16(&format!(
            "\u{feff}\r\n\r\n\n\n{ruler}{}{ruler}",
            fields
        )));
        log
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes that the character arrived in `system` at `at`.
    pub fn arrive(&self, at: SystemTime, system: &str) {
        self.line(
            at,
            "EVE System",
            &format!("Channel changed to Local : {system}"),
        );
    }

    /// Writes a message by `sender`: the client or a player.
    pub fn line(&self, at: SystemTime, sender: &str, text: &str) {
        let at = eve_time(at);
        self.write(&utf16(&format!("\u{feff}[ {at} ] {sender} > {text}\r\n")));
    }

    /// Writes `bytes` as they are, such as half a line.
    pub fn write(&self, bytes: &[u8]) {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| file.write_all(bytes))
            .expect("the log can be written");
    }
}

/// `text` as the client encodes it.
pub fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// `at` in whole seconds as the client writes it: `2026.08.27 19:25:21`.
fn eve_time(at: SystemTime) -> String {
    let rfc3339 = humantime::format_rfc3339_seconds(at).to_string();
    rfc3339.replace('-', ".").replace('T', " ").replace('Z', "")
}
