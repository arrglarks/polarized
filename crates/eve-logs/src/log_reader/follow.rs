//! Follows one Local chat log while the client writes to it.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};

use super::files::{ChatLog, Session};
use super::{Arrival, LineKind, lines};

/// A character's Local chat log and how far it has been read.
#[derive(Debug)]
pub(super) struct Followed {
    file: ChatLog,
    /// Where the first line not read yet starts, in bytes.
    offset: u64,
    /// What the next arrival in it is.
    next: LineKind,
}

impl Followed {
    /// Follows a file that was there when Polarized began to look: of what is
    /// in it already, only the last arrival counts (J2).
    pub(super) fn from_its_end(file: ChatLog) -> Self {
        Self::new(file, LineKind::Old)
    }

    /// Follows a file that has appeared since.
    pub(super) fn from_its_start(file: ChatLog) -> Self {
        Self::new(file, LineKind::StartsFile)
    }

    fn new(file: ChatLog, next: LineKind) -> Self {
        Self {
            file,
            offset: 0,
            next,
        }
    }

    pub(super) fn session(&self) -> Session {
        self.file.session
    }

    /// The arrivals written since the last read, in order. After an error
    /// the next read continues in the same place.
    pub(super) fn read(&mut self) -> io::Result<Vec<Arrival>> {
        let text = self.new_lines()?;
        let mut arrivals: Vec<Arrival> = Vec::new();
        for (at, place) in text.lines().filter_map(lines::arrival) {
            let kind = self.next;
            if kind == LineKind::Old {
                arrivals.clear();
            } else {
                self.next = LineKind::Next;
            }
            arrivals.push(Arrival { place, at, kind });
        }
        if self.next == LineKind::Old {
            // The rest is written from now on.
            self.next = if arrivals.is_empty() {
                LineKind::StartsFile
            } else {
                LineKind::Next
            };
        }
        Ok(arrivals)
    }

    /// The complete lines not read yet. One that is only partly written
    /// waits for the next read (R5).
    fn new_lines(&mut self) -> io::Result<String> {
        // The size comes from the file itself: Windows' folder listing is
        // out of date while the client has it open (R2).
        if fs::metadata(&self.file.path)?.len() <= self.offset {
            return Ok(String::new());
        }
        let mut file = File::open(&self.file.path)?;
        file.seek(SeekFrom::Start(self.offset))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let units: Vec<u16> = (bytes.chunks_exact(2))
            .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
            .collect();
        let complete = (units.iter())
            .rposition(|&unit| unit == u16::from(b'\n'))
            .map_or(0, |end| end + 1);
        self.offset += 2 * complete as u64;
        Ok(String::from_utf16_lossy(&units[..complete]))
    }
}
