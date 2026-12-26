//! Which of the two is the character's jump source, its log or ESI, and the
//! limits at which that changes (section 4 of #541).

use std::time::{Duration, SystemTime};

use polarized_core::{Space, SystemId, classify};

use super::esi::EsiChange;
use super::log::{NewLine, StepKind};
use super::{EsiReason, JumpSource, Outcome, Settlement, Source};

/// How long ESI and the log may name different systems, and the longest a
/// jump is held.
pub(super) const LONGEST_DISAGREEMENT: Duration = Duration::from_secs(30);
/// The end of that time in which ESI must have been asked for an answer that
/// counts then. Without one, ESI is silent.
const LAST_WORD: Duration = Duration::from_secs(10);
/// How long the log gets to name a system that ESI has named first.
const LOG_PATIENCE: Duration = Duration::from_secs(10);
/// How long the log may give trouble before ESI becomes the source.
pub const TROUBLE_PATIENCE: Duration = Duration::from_secs(10);
/// How long the log must name no other system to become the source again
/// while ESI is silent.
const QUIET: Duration = Duration::from_secs(30);

impl JumpSource {
    /// What to tell the user that its jumps are taken from (N3 of #541). The
    /// log counts only once it has shown that it is current: ESI names its
    /// last system, or it has recorded a change of system since Polarized
    /// started.
    pub fn shown_source(&self) -> Source {
        // A change that is held or was a respawn counts too: the client has
        // written it just now.
        let is_shown_current =
            self.log.changed_at.is_some() || self.log.last == self.esi.location();
        match self.source {
            Source::Log if !is_shown_current => Source::Esi(self.doubts(EsiReason::Mismatch)),
            source => source,
        }
    }

    /// Does what is due at `now` because time has passed.
    pub(super) fn reach_limits(&mut self, now: SystemTime) -> Vec<Outcome> {
        self.esi.forget_changes(now);
        let mut outcomes = Vec::new();
        let in_trouble = |since: &mut SystemTime| now >= *since + TROUBLE_PATIENCE;
        if self.log.trouble_since.take_if(in_trouble).is_some() {
            // C6.
            outcomes.extend(self.take_over(EsiReason::Unreadable));
        }
        let is_missed = |change: &&EsiChange| now >= change.heard_at + LOG_PATIENCE;
        if let Some(missed) = self.esi.undecided().filter(is_missed) {
            let reason = if self.log.is_not_understood(missed.asked_at) {
                EsiReason::NotUnderstood
            } else {
                self.doubts(EsiReason::MissedJump)
            };
            // ESI's change is handled as without a log (C3).
            outcomes.extend(self.take_over(reason));
        }
        outcomes.extend(self.end_disagreement(now));
        if let Some(line) = self.log.new_line
            && now >= line.read_at + QUIET
            && !self.esi_answered_since(line.read_at + QUIET - LAST_WORD)
        {
            // C7.
            self.trust_log(line);
        }
        outcomes
    }

    /// Ends what ESI and the log have disagreed about for 30 s. If ESI
    /// contradicts a held jump, that is dropped (H5), and if it is silent,
    /// the jump is settled without it (H4). If ESI contradicts the log's last
    /// change or starting point, the character is where ESI says (C2).
    fn end_disagreement(&mut self, now: SystemTime) -> Vec<Outcome> {
        let mut outcomes = Vec::new();
        // While ESI is the source, all that counts is what the log named
        // before, as long as ESI may still be behind that.
        let mut logged = match self.source {
            Source::Log => self.log.last.zip(self.log.since),
            Source::Esi(_) => self.log.last_ahead().zip(self.log.since),
        };
        if let Some(held) = self.held {
            if now < held.read_at + LONGEST_DISAGREEMENT {
                return outcomes;
            }
            if !self.esi_contradicts(held.to, held.read_at) {
                outcomes.extend(self.settle_by_silence());
                return outcomes;
            }
            outcomes.extend(self.settle(Settlement::Dropped));
            // If ESI gets there after all, that is news.
            self.log.ahead.retain(|step| step.system != held.to);
            if let Some((system, since)) = &mut logged
                && *system == held.to
            {
                // C2 applies with it, even if a new file has started since.
                *since = held.read_at;
            }
        } else if self.esi.undecided().is_some() {
            // The log still has time to name where ESI has seen it (C3).
            return outcomes;
        }
        if let Some((system, since)) = logged
            && now >= since + LONGEST_DISAGREEMENT
            && self.esi_contradicts(system, since)
        {
            self.log.ahead.clear();
            self.log.location = None;
            if self.source == Source::Log {
                outcomes.extend(self.take_over(self.doubts(EsiReason::Mismatch)));
            }
        }
        outcomes
    }

    /// Whether ESI contradicts the log, which was read at `since` to name
    /// `system`: asked in the last 10 s of the 30 since then, or later, it
    /// names another one.
    fn esi_contradicts(&self, system: SystemId, since: SystemTime) -> bool {
        self.esi_names_another(system, since + LONGEST_DISAGREEMENT - LAST_WORD)
    }

    /// Whether ESI, asked at `since` or later, names another system than
    /// `system`.
    pub(super) fn esi_names_another(&self, system: SystemId, since: SystemTime) -> bool {
        self.esi_answered_since(since)
            && self.esi.location().is_some_and(|esi| {
                // The log says "Unknown" in Abyssal deadspace, which is no
                // disagreement (J4).
                esi != system && classify(esi) != Space::Abyssal
            })
    }

    /// Whether ESI has given an answer it was asked for at `since` or later.
    fn esi_answered_since(&self, since: SystemTime) -> bool {
        self.esi.last.is_some_and(|answer| answer.asked_at >= since)
    }

    /// Makes ESI the jump source, because of `reason`. A held jump stays held
    /// (C8). If ESI is still behind the log, the character stays where the
    /// log had it until ESI gets there (C1).
    pub(super) fn take_over(&mut self, reason: EsiReason) -> Vec<Outcome> {
        self.source = Source::Esi(reason);
        self.log.new_line = None;
        if self.log.ahead.is_empty() {
            self.log.location = None;
        }
        // The log can't tell them any more.
        self.esi.tell_all_missed()
    }

    /// Makes the log the jump source again if its last new line names the
    /// system that ESI does (C7).
    pub(super) fn trust_log_if_esi_agrees(&mut self) {
        let agreed = |line: &NewLine| self.esi.location() == Some(line.system);
        if let Some(line) = self.log.new_line.filter(agreed) {
            self.trust_log(line);
        }
    }

    /// Makes the log the jump source, with `line` as its starting point (J2).
    pub(super) fn trust_log(&mut self, line: NewLine) {
        self.source = Source::Log;
        let log = &mut self.log;
        log.goes_ahead_to(line.system, StepKind::StartingPoint, self.esi.location());
        log.location = log.is_current.then_some(line.system);
        log.since = Some(line.read_at);
        log.new_line = None;
    }

    /// ESI has told a jump that the character's file, written to by then,
    /// doesn't name in any way that is recognised (N3).
    pub(super) fn log_is_not_understood(&mut self) {
        match &mut self.source {
            // It may name it, but nobody can see that.
            Source::Log | Source::Esi(EsiReason::Unreadable) => {}
            Source::Esi(reason) => *reason = EsiReason::NotUnderstood,
        }
    }

    /// The reason to give when ESI has shown the log to be wrong: `reason`,
    /// unless no line was written since Polarized began to follow it. Then
    /// the character has no current log here.
    fn doubts(&self, reason: EsiReason) -> EsiReason {
        if self.log.is_current {
            reason
        } else {
            EsiReason::NoLog
        }
    }
}
