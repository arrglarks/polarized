//! One character's Local chat log: which file it is, and what is new in it.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::path::PathBuf;

use super::files::{Channel, ChatLog, Listing};
use super::follow::Followed;
use super::{LogFiles, LogNews};

/// Follows the newest Local file of one character.
#[derive(Debug, Default)]
pub(super) struct CharacterLog {
    followed: Option<Followed>,
    /// Files newer than that one, or all if there is none, whose channel
    /// isn't known yet. The newest comes first.
    candidates: Vec<Candidate>,
    /// Every file newer than the followed one that was a candidate, so that
    /// none is looked at again (R4).
    known: BTreeSet<ChatLog>,
    /// The folders in which the character's files have been listed.
    looked_in: BTreeSet<PathBuf>,
}

/// A file that may be the character's log.
#[derive(Debug)]
struct Candidate {
    file: ChatLog,
    /// Whether everything in it was written since the first look at its
    /// folder. What was there before may be from a session that has ended
    /// (J2).
    is_new: bool,
}

/// What one round of reading gave.
#[derive(Debug, Default)]
pub(super) struct Round {
    pub news: Vec<LogNews>,
    /// How many of the client's lines were neither arrivals nor known.
    pub unrecognised_lines: usize,
    /// Whether any read failed. It is tried again in the next round.
    pub has_failed: bool,
}

impl CharacterLog {
    pub(super) fn followed(&self) -> Option<&ChatLog> {
        self.followed.as_ref().map(Followed::file)
    }

    /// Reads what is new for `character_id`, given the listings made since
    /// the last round.
    pub(super) fn read(
        &mut self,
        character_id: u64,
        listings: &[Listing],
        files: &dyn LogFiles,
    ) -> Round {
        let mut round = Round::default();
        // The end of a file comes before a newer file. It is complete by
        // now: the listings with the newer one are older than this read.
        if let Some(log) = &mut self.followed {
            round.read(log, files);
        }
        for listing in listings {
            self.add_candidates(character_id, listing);
        }
        if let Some(mut log) = self.find_newer(&mut round, files) {
            round.read(&mut log, files);
            self.followed = Some(log);
        }
        round
    }

    fn add_candidates(&mut self, character_id: u64, listing: &Listing) {
        if !listing.characters.contains(&character_id) {
            return;
        }
        let is_first_look = self.looked_in.insert(listing.folder.clone());
        let session = self.followed().map(|file| file.session);
        let own = (listing.files.iter())
            .filter(|file| file.character_id == character_id && Some(file.session) > session);
        for file in own {
            if self.known.insert(file.clone()) {
                self.candidates.push(Candidate {
                    file: file.clone(),
                    is_new: !is_first_look,
                });
            }
        }
        (self.candidates).sort_by_key(|candidate| Reverse(candidate.file.session));
    }

    /// The newest candidate that is a Local file. Older ones are forgotten,
    /// and newer ones stay if their channel can't be told yet.
    fn find_newer(&mut self, round: &mut Round, files: &dyn LogFiles) -> Option<Followed> {
        let mut looked_at = 0;
        while let Some(candidate) = self.candidates.get_mut(looked_at) {
            match candidate.file.channel(files) {
                Ok(Channel::Local) => {
                    let Candidate { file, is_new } = self.candidates.remove(looked_at);
                    self.candidates.truncate(looked_at);
                    self.known.retain(|known| known.session > file.session);
                    return Some(if is_new {
                        Followed::from_its_start(file)
                    } else {
                        Followed::from_its_end(file)
                    });
                }
                Ok(Channel::Other) => {
                    self.candidates.remove(looked_at);
                }
                Ok(Channel::NotWrittenYet) => {
                    // So its arrivals are still to come.
                    candidate.is_new = true;
                    looked_at += 1;
                }
                Err(_) => {
                    round.has_failed = true;
                    looked_at += 1;
                }
            }
        }
        None
    }
}

impl Round {
    fn read(&mut self, log: &mut Followed, files: &dyn LogFiles) {
        match log.read(files) {
            Ok(new) => {
                self.news
                    .extend(new.arrivals.into_iter().map(LogNews::Arrived));
                (self.news).extend(new.nothing_recognised.then_some(LogNews::NothingRecognised));
                self.unrecognised_lines += new.unrecognised_lines;
            }
            Err(_) => self.has_failed = true,
        }
    }
}
