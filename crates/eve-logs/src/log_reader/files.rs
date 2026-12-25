//! Finds a character's Local chat logs among the files of a logs folder.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// How much of a file's start is read to tell which channel it is from. The
/// header names the channel within the first 226 bytes.
const HEADER_BYTES: u64 = 512;

/// A chat log, by its name: `<channel>_<date>_<time>_<character ID>.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChatLog {
    pub character_id: u64,
    pub session: Session,
    pub path: PathBuf,
}

/// When the client started a file, as its name says: the date and the time,
/// so that a later one is greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Session(u32, u32);

impl ChatLog {
    /// `None` if the name isn't a chat log's.
    fn named(path: PathBuf) -> Option<Self> {
        let name = path.file_name()?.to_str()?.strip_suffix(".txt")?;
        // From the end: the channel's name can hold underscores.
        let mut parts = name.rsplitn(4, '_');
        let character_id = parts.next()?.parse().ok()?;
        let time = parts.next()?.parse().ok()?;
        let date = parts.next()?.parse().ok()?;
        parts.next()?;
        Some(Self {
            character_id,
            session: Session(date, time),
            path,
        })
    }

    /// Whether it is from the Local channel, by its header: the channel's
    /// name is translated (R4). `false` too while the header isn't written
    /// yet.
    pub(super) fn is_local(&self) -> io::Result<bool> {
        let mut bytes = Vec::new();
        File::open(&self.path)?
            .take(HEADER_BYTES)
            .read_to_end(&mut bytes)?;
        let units: Vec<u16> = (bytes.chunks_exact(2))
            .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
            .collect();
        let header = String::from_utf16_lossy(&units);
        Ok(header
            .split_inclusive('\n')
            .filter(|line| line.ends_with('\n'))
            .filter_map(|line| line.trim().strip_prefix("Channel ID:"))
            .any(|id| id.trim() == "local"))
    }
}

/// The chat logs of `characters` in the EVE logs folder `folder`, in any
/// order. Only names are looked at.
pub(super) fn chat_logs(folder: &Path, characters: &[u64]) -> io::Result<Vec<ChatLog>> {
    let files = fs::read_dir(folder.join("Chatlogs"))?;
    Ok(files
        .filter_map(|file| ChatLog::named(file.ok()?.path()))
        .filter(|log| characters.contains(&log.character_id))
        .collect())
}
