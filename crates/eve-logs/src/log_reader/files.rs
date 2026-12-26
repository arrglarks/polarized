//! Finds a character's Local chat logs among the files of a logs folder.

use std::io;
use std::path::PathBuf;

use super::{LogFiles, utf16_units};

/// How much of a file's start is read to tell which channel it is from. The
/// header names the channel within the first 226 bytes.
const HEADER_BYTES: u64 = 512;

/// A chat log, by its name: `<channel>_<date>_<time>_<character ID>.txt`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ChatLog {
    pub session: Session,
    pub character_id: u64,
    pub path: PathBuf,
}

/// When the client started a file, as its name says: the date and the time,
/// so that a later one is greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Session(u32, u32);

impl ChatLog {
    /// `None` if the name isn't a chat log's.
    pub(crate) fn named(path: PathBuf) -> Option<Self> {
        let name = path.file_name()?.to_str()?.strip_suffix(".txt")?;
        // From the end: the channel's name can hold underscores.
        let mut parts = name.rsplitn(4, '_');
        let character_id = parts.next()?.parse().ok()?;
        let time = parts.next()?.parse().ok()?;
        let date = parts.next()?.parse().ok()?;
        parts.next()?;
        Some(Self {
            session: Session(date, time),
            character_id,
            path,
        })
    }

    /// Which channel it is from, by its header: the channel's name is
    /// translated (R4). Never reads more than [`HEADER_BYTES`].
    pub(super) fn channel(&self, files: &dyn LogFiles) -> io::Result<Channel> {
        match files.status(&self.path) {
            // The client writes to a file on this computer (R3).
            Ok(status) if status.is_online_only => return Ok(Channel::Other),
            Ok(_) => {}
            // Deleted since it was listed.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Channel::Other),
            Err(error) => return Err(error),
        }
        let bytes = files.read(&self.path, 0, HEADER_BYTES)?;
        let header = String::from_utf16_lossy(&utf16_units(&bytes));
        let id = (header.split_inclusive('\n'))
            .filter(|line| line.ends_with('\n'))
            .find_map(|line| line.trim().strip_prefix("Channel ID:"));
        Ok(match id {
            Some(id) if id.trim() == "local" => Channel::Local,
            None if (bytes.len() as u64) < HEADER_BYTES => Channel::NotWrittenYet,
            _ => Channel::Other,
        })
    }
}

/// Which channel a file is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Channel {
    Local,
    /// Any other, or one that needn't be known: the file can't be the one
    /// the client writes to.
    Other,
    /// The client hasn't written the header yet.
    NotWrittenYet,
}

/// The chat logs that a folder had when it was listed.
#[derive(Debug)]
pub(super) struct Listing {
    /// The EVE logs folder.
    pub folder: PathBuf,
    /// Whose files were looked for.
    pub characters: Vec<u64>,
    /// In any order.
    pub files: Vec<ChatLog>,
}

impl Listing {
    /// Lists the chat logs of `characters` in the EVE logs folder `folder`.
    /// Only names are looked at.
    pub(super) fn of(
        folder: PathBuf,
        characters: Vec<u64>,
        files: &dyn LogFiles,
    ) -> io::Result<Self> {
        let paths = files.list(&folder.join("Chatlogs"))?;
        let files = (paths.into_iter())
            .filter_map(ChatLog::named)
            .filter(|log| characters.contains(&log.character_id))
            .collect();
        Ok(Self {
            folder,
            characters,
            files,
        })
    }
}
