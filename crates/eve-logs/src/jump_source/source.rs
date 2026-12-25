//! Which of the two is the character's jump source, its log or ESI, and the
//! limits at which that changes (section 4 of #541).

use std::time::{Duration, SystemTime};

use polarized_core::{Space, SystemId, classify};

use super::{EsiReason, JumpSource, Outcome, Settlement, Source};

/// How long ESI and the log may name different systems, and the longest a
/// jump is held.
pub(super) const LONGEST_DISAGREEMENT: Duration = Duration::from_secs(30);
/// The end of that time in which ESI must have been asked for an answer that
/// counts then. Without one, ESI is silent.
const LAST_WORD: Duration = Duration::from_secs(10);
/// How long the log gets to name a system that ESI has named first.
const LOG_PATIENCE: Duration = Duration::from_secs(10);

impl JumpSource {
    /// Does what is due at `now` because time has passed.
    pub(super) fn reach_limits(&mut self, now: SystemTime) -> Vec<Outcome> {
        self.esi.forget_changes(now);
        let mut outcomes = Vec::new();
        let missed = (self.esi.undecided()).is_some_and(|c| now >= c.heard_at + LOG_PATIENCE);
        if missed {
            // ESI's change is handled as without a log (C3).
            outcomes.extend(self.take_over(self.doubts(EsiReason::MissedJump)));
        }
        outcomes.extend(self.end_disagreement(now));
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
        let mut outcomes = Vec::from_iter(self.settle(Settlement::Dropped));
        if self.source == Source::Log {
            outcomes.extend(self.take_over(self.doubts(EsiReason::Mismatch)));
        }
        outcomes
    }

    /// Whether ESI's last answer was asked for at `since` or later and names
    /// another system than the log.
    fn esi_contradicts_log(&self, since: SystemTime) -> bool {
        self.esi.last.is_some_and(|answer| {
            let system = SystemId(answer.solar_system_id);
            answer.asked_at >= since
                && self.log.last != Some(system)
                // No disagreement with the log, which says "Unknown" (J4).
                && classify(system) != Space::Abyssal
        })
    }

    /// Makes ESI the jump source, because of `reason`.
    fn take_over(&mut self, reason: EsiReason) -> Vec<Outcome> {
        self.source = Source::Esi(reason);
        self.log.location = None;
        // The log can't tell them any more.
        self.esi.tell_all_missed()
    }

    /// Why ESI isn't believed to be wrong where it differs from the log:
    /// `reason`, unless the log is from before Polarized began to follow it.
    /// Then the character has no current one here.
    fn doubts(&self, reason: EsiReason) -> EsiReason {
        if self.log.is_current {
            reason
        } else {
            EsiReason::NoLog
        }
    }
}
