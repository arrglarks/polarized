//! Which of the two is the character's jump source, its log or ESI, and the
//! limits at which that changes (section 4 of #541).

use std::time::{Duration, SystemTime};

use polarized_core::{Space, classify};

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
const TROUBLE_PATIENCE: Duration = Duration::from_secs(10);
/// How long the log must name no other system to become the source again
/// while ESI is silent.
const QUIET: Duration = Duration::from_secs(30);

impl JumpSource {
    /// Does what is due at `now` because time has passed.
    pub(super) fn reach_limits(&mut self, now: SystemTime) -> Vec<Outcome> {
        self.esi.forget_changes(now);
        let mut outcomes = Vec::new();
        let in_trouble = |since: &mut SystemTime| now >= *since + TROUBLE_PATIENCE;
        if self.log.trouble_since.take_if(in_trouble).is_some() {
            // C6.
            outcomes.extend(self.take_over(EsiReason::Unreadable));
        }
        let missed = (self.esi.undecided()).is_some_and(|c| now >= c.heard_at + LOG_PATIENCE);
        if missed {
            // ESI's change is handled as without a log (C3).
            outcomes.extend(self.take_over(self.doubts(EsiReason::MissedJump)));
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

    /// 30 s after a logged change or a starting point: if ESI contradicts
    /// it, the character is where ESI says (C2), and a held jump is dropped
    /// (H5). If ESI is silent, a held jump is settled without it (H4).
    fn end_disagreement(&mut self, now: SystemTime) -> Vec<Outcome> {
        let held = self.held.map(|held| held.read_at);
        let Some(since) = held.or(self.log.since) else {
            return Vec::new();
        };
        let ends = since + LONGEST_DISAGREEMENT;
        // A system that the log hasn't named has a limit of its own (C3).
        let is_undecided = held.is_none() && self.esi.undecided().is_some();
        if now < ends || is_undecided {
            return Vec::new();
        }
        if !self.esi_contradicts_log(ends - LAST_WORD) {
            return self.settle_by_silence().into_iter().collect();
        }
        self.log.ahead.clear();
        self.log.location = None;
        let mut outcomes = Vec::from_iter(self.settle(Settlement::Dropped));
        if self.source == Source::Log {
            outcomes.extend(self.take_over(self.doubts(EsiReason::Mismatch)));
        }
        outcomes
    }

    /// Whether ESI's last answer was asked for at `since` or later and names
    /// another system than the log. If ESI is the source, that is the last
    /// one the log named before, if ESI hasn't got there yet.
    fn esi_contradicts_log(&self, since: SystemTime) -> bool {
        let logged = match self.source {
            Source::Log => self.log.last,
            Source::Esi(_) => (self.held.map(|held| held.to)).or(self.log.last_ahead()),
        };
        let (Some(esi), Some(logged)) = (self.esi.location(), logged) else {
            return false;
        };
        // The log says "Unknown" in Abyssal deadspace, which is no
        // disagreement (J4).
        esi != logged && classify(esi) != Space::Abyssal && self.esi_answered_since(since)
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
