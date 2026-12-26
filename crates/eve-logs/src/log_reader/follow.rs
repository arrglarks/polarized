//! Follows one Local chat log while the client writes to it.

use std::io;
use std::mem;

use super::files::ChatLog;
use super::lines::{self, Line};
use super::{Arrival, LineKind, LogFiles, utf16_units};

/// A character's Local chat log and how far it has been read.
#[derive(Debug)]
pub(super) struct Followed {
    file: ChatLog,
    /// Where the first line not read yet starts, in bytes.
    offset: u64,
    /// What the next arrival in it is.
    next: LineKind,
    /// Whether it was told that no arrival in it was recognised.
    told_nothing_recognised: bool,
}

/// What was written to a log since the last read.
#[derive(Debug, Default)]
pub(super) struct NewLines {
    /// In order.
    pub arrivals: Vec<Arrival>,
    /// Whether to tell that the client writes to the file now, but no
    /// arrival in it was recognised so far.
    pub nothing_recognised: bool,
    /// How many of the client's lines were neither arrivals nor known.
    pub unrecognised_lines: usize,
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
            told_nothing_recognised: false,
        }
    }

    pub(super) fn file(&self) -> &ChatLog {
        &self.file
    }

    /// What was written since the last read. After an error the next read
    /// continues in the same place.
    pub(super) fn read(&mut self, files: &dyn LogFiles) -> io::Result<NewLines> {
        let text = self.new_lines(files)?;
        let mut new = NewLines::default();
        let is_written_to = self.next != LineKind::Old && !text.is_empty();
        for line in text.lines() {
            let (at, place) = match lines::read(line) {
                Line::Arrival(at, place) => (at, place),
                Line::Unrecognised => {
                    new.unrecognised_lines += 1;
                    continue;
                }
                Line::Ignored => continue,
            };
            let kind = self.next;
            if kind == LineKind::Old {
                new.arrivals.clear();
            } else {
                self.next = LineKind::Next;
            }
            new.arrivals.push(Arrival { place, at, kind });
        }
        if is_written_to && self.next == LineKind::StartsFile {
            new.nothing_recognised = !mem::replace(&mut self.told_nothing_recognised, true);
        }
        if self.next == LineKind::Old {
            // The rest is written from now on.
            self.next = if new.arrivals.is_empty() {
                LineKind::StartsFile
            } else {
                LineKind::Next
            };
        }
        Ok(new)
    }

    /// The complete lines not read yet. One that is only partly written
    /// waits for the next read (R5).
    fn new_lines(&mut self, files: &dyn LogFiles) -> io::Result<String> {
        let status = files.status(&self.file.path)?;
        // Opening one that was put online would download it (R3).
        if status.size <= self.offset || status.is_online_only {
            return Ok(String::new());
        }
        let new = status.size - self.offset;
        let bytes = files.read(&self.file.path, self.offset, new)?;
        let units = utf16_units(&bytes);
        let complete = (units.iter())
            .rposition(|&unit| unit == u16::from(b'\n'))
            .map_or(0, |end| end + 1);
        self.offset += 2 * complete as u64;
        Ok(String::from_utf16_lossy(&units[..complete]))
    }
}
