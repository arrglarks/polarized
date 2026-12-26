//! The log's half of a jump source: what the character's Local chat log
//! says, and what becomes of it.

use std::mem;
use std::time::{Duration, SystemTime};

use polarized_core::{SystemId, can_respawn_in, should_map_jump};
use polarized_sde::Sde;

use super::held::Held;
use super::source::LONGEST_DISAGREEMENT;
use super::{EsiReason, JumpSource, Outcome, Source};
use crate::log_reader::{Arrival, LineKind, LogNews, Place};

/// Two changes stamped closer than this don't happen in space: the log is
/// flapping (C4).
pub(crate) const FLAPPING: Duration = Duration::from_secs(5);

/// What the log has said so far.
#[derive(Debug, Default)]
pub(super) struct Log {
    /// Where the character is by the log, once a line was written since
    /// Polarized began to follow it. The lines from before may be from a
    /// session that has ended (J2).
    pub(super) location: Option<SystemId>,
    /// The last system it named: its current one.
    pub(super) last: Option<SystemId>,
    /// Whether a line was written since Polarized began to follow it.
    pub(super) is_current: bool,
    /// Whether it says "Unknown" since it last named a system (J4).
    is_unknown: bool,
    /// Whether the next system it names is a starting point, as its file has
    /// named none yet (J2).
    is_starting: bool,
    /// When its last change of system was read, not counting starting
    /// points. Never forgotten: the log has recorded a jump since Polarized
    /// started (N3).
    pub(super) changed_at: Option<SystemTime>,
    /// The time stamped on that change, if it was in the same file.
    stamped_at: Option<SystemTime>,
    /// How many changes came too soon after the one before.
    pub(super) flapping_changes: usize,
    /// When its last change of system or starting point was read. ESI has
    /// some time from then on to agree with it (C2).
    pub(super) since: Option<SystemTime>,
    /// The systems it named that ESI, some seconds behind, hasn't yet, in
    /// order. An answer that names one of them is late unless it is the last
    /// (C1). Empty once ESI has caught up.
    pub(super) ahead: Vec<Step>,
    /// What it named last since ESI became the source, by which it can
    /// become the source again (C7).
    pub(super) new_line: Option<NewLine>,
    /// Since when the client writes to a file in which no arrival was
    /// recognised so far (N3).
    pub(super) nothing_recognised_since: Option<SystemTime>,
    /// Since when it can't be read (C6).
    pub(super) trouble_since: Option<SystemTime>,
}

/// A line that names a system while ESI is the source.
#[derive(Debug, Clone, Copy)]
pub(super) struct NewLine {
    pub(super) system: SystemId,
    /// When the log was first read to name the system.
    pub(super) read_at: SystemTime,
}

/// A system the log named.
#[derive(Debug, Clone, Copy)]
pub(super) struct Step {
    pub(super) system: SystemId,
    kind: StepKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepKind {
    /// What the log told of it, a jump or a respawn, stands for ESI's jump
    /// there too.
    Change,
    /// The log told nothing (J2).
    StartingPoint,
}

/// The step that ESI has reached.
#[derive(Debug, Clone, Copy)]
pub(super) struct Reached {
    pub(super) kind: StepKind,
    /// The system the log named before that, if ESI has skipped it.
    pub(super) after: Option<SystemId>,
}

impl Log {
    /// The log names `system`, while ESI last named `esi`.
    pub(super) fn goes_ahead_to(
        &mut self,
        system: SystemId,
        kind: StepKind,
        esi: Option<SystemId>,
    ) {
        let last = self.last_ahead().or(esi);
        if last != Some(system) {
            self.ahead.push(Step { system, kind });
        }
    }

    /// The last system it named that ESI hasn't named yet.
    pub(super) fn last_ahead(&self) -> Option<SystemId> {
        self.ahead.last().map(|step| step.system)
    }

    /// ESI names `system` now. Returns the step it has reached with that, if
    /// it was behind and the log has named the system.
    pub(super) fn esi_reaches(&mut self, system: SystemId) -> Option<Reached> {
        let reached = (self.ahead.iter()).position(|step| step.system == system)?;
        let steps: Vec<Step> = self.ahead.drain(..=reached).collect();
        Some(Reached {
            kind: steps[reached].kind,
            after: (reached.checked_sub(1)).map(|before| steps[before].system),
        })
    }

    /// ESI, asked at `asked_at`, still names `system`. If the log is there
    /// again too, ESI may be about to name the systems in between, but not
    /// for ever.
    pub(super) fn esi_stays_in(&mut self, system: SystemId, asked_at: SystemTime) {
        let agrees = self.last_ahead() == Some(system);
        if agrees && (self.since).is_some_and(|since| asked_at >= since + LONGEST_DISAGREEMENT) {
            self.ahead.clear();
        }
    }

    /// Whether the client wrote to a file without a recognised arrival when
    /// ESI, asked at `asked_at`, saw a jump: the file should have named it.
    pub(super) fn is_not_understood(&self, asked_at: SystemTime) -> bool {
        (self.nothing_recognised_since).is_some_and(|since| asked_at >= since)
    }

    /// The log names another system on a line stamped `at`. Returns whether
    /// that is too soon after the last change.
    fn is_flapping(&mut self, at: SystemTime) -> bool {
        let is_flapping = self.stamped_at.replace(at).is_some_and(|last| {
            let apart = at.duration_since(last).unwrap_or_else(|e| e.duration());
            apart < FLAPPING
        });
        self.flapping_changes += usize::from(is_flapping);
        is_flapping
    }
}

impl JumpSource {
    pub(super) fn log_told(&mut self, news: LogNews, now: SystemTime) -> Vec<Outcome> {
        match news {
            LogNews::Arrived(arrival) => self.log_arrived(arrival, now),
            LogNews::NothingRecognised => {
                self.log.nothing_recognised_since = Some(now);
                Vec::new()
            }
            LogNews::Trouble => {
                self.log.trouble_since = Some(now);
                Vec::new()
            }
            LogNews::TroubleOver => {
                self.log.trouble_since = None;
                if self.source == Source::Esi(EsiReason::Unreadable) && self.log.last.is_none() {
                    // It hid nothing.
                    self.source = Source::Esi(EsiReason::NoLog);
                }
                Vec::new()
            }
            LogNews::Gone => self.log_is_gone(),
        }
    }

    /// The log isn't read any more, or in other folders (F4). What it told
    /// stands: a held jump stays held (C8), and ESI may still be about to see
    /// what the log told first (C1).
    fn log_is_gone(&mut self) -> Vec<Outcome> {
        let outcomes = self.take_over(EsiReason::NoLog);
        let log = mem::take(&mut self.log);
        self.log = Log {
            location: log.location,
            changed_at: log.changed_at,
            since: log.since,
            ahead: log.ahead,
            flapping_changes: log.flapping_changes,
            ..Log::default()
        };
        outcomes
    }

    fn log_arrived(&mut self, arrival: Arrival, now: SystemTime) -> Vec<Outcome> {
        let log = &mut self.log;
        log.nothing_recognised_since = None;
        log.is_current = arrival.kind != LineKind::Old;
        log.is_starting |= arrival.kind != LineKind::Next;
        let to = match arrival.place {
            Place::System(system) => system,
            // The character is still shown where it was.
            Place::Unknown => {
                log.is_unknown = true;
                return Vec::new();
            }
            Place::Unusable => {
                log.is_unknown = false;
                log.is_starting = false;
                return self.take_over(EsiReason::NotUnderstood);
            }
        };
        let was_unknown = mem::take(&mut log.is_unknown);
        if mem::take(&mut log.is_starting) {
            return self.log_starts_in(to, now);
        }
        let from = log.last.replace(to).filter(|from| *from != to);
        if from.is_some() && log.is_flapping(arrival.at) {
            log.changed_at = Some(now);
            // Its last word isn't better than ESI's.
            log.location = None;
            return self.take_over(EsiReason::Mismatch);
        }
        match (self.source, from) {
            (Source::Log, Some(from)) => self.log_changed(from, to, was_unknown, arrival.at, now),
            (Source::Log, None) => {
                log.location = Some(to);
                Vec::new()
            }
            (Source::Esi(_), from) => {
                if from.is_some() {
                    log.changed_at = Some(now);
                }
                if log.new_line.is_none_or(|line| line.system != to) {
                    log.new_line = Some(NewLine {
                        system: to,
                        read_at: now,
                    });
                }
                self.trust_log_if_esi_agrees();
                Vec::new()
            }
        }
    }

    /// The log names `to` as a starting point (J2). It settles no held jump,
    /// and jumps that ESI saw without a gap are still ESI's to tell.
    fn log_starts_in(&mut self, to: SystemId, now: SystemTime) -> Vec<Outcome> {
        let outcomes = self.esi.tell_all_missed();
        if let Some(from) = self.log.last.replace(to).filter(|from| *from != to) {
            self.esi.log_left(from);
        }
        self.log.stamped_at = None;
        self.trust_log(NewLine {
            system: to,
            read_at: now,
        });
        outcomes
    }

    /// The log says that the character went from `from` to `to`, on a line
    /// stamped `at`.
    fn log_changed(
        &mut self,
        from: SystemId,
        to: SystemId,
        was_unknown: bool,
        at: SystemTime,
        now: SystemTime,
    ) -> Vec<Outcome> {
        let mut outcomes = Vec::new();
        if self.held.is_some_and(|held| held.to == from) {
            // It went on from where it was held, so it was there (H6). But a
            // log that flapped, or started anew elsewhere, had left there
            // already: that hold is still ESI's to settle (C8).
            outcomes.extend(self.settle_as_jump());
        }
        // ESI may have seen where it was in between (C3).
        let (missed, jumps) = self.esi.log_names(to);
        outcomes.extend(jumps);
        let from = missed.unwrap_or(from);

        let from_dock = self.is_last_known_docked_in(from);
        if self.esi.undecided().is_none() {
            (self.log).goes_ahead_to(to, StepKind::Change, self.esi.location());
        }
        self.esi.log_left(from);
        self.log.location = Some(to);
        self.log.changed_at = Some(now);
        self.log.since = Some(now);
        // The line's own time, but this computer's clock may be behind (J3).
        let at = at.min(now);
        if was_unknown {
            outcomes.push(Outcome::Respawned { to });
        } else if can_respawn_in(to) && should_map_jump(from, to, Sde::embedded()) {
            outcomes.extend(self.settle_early());
            self.held = Some(Held {
                from,
                to,
                at,
                read_at: now,
                from_dock,
            });
            outcomes.push(Outcome::Held { from, to });
            // ESI may have seen it first.
            outcomes.extend(self.settle_by_esi());
        } else {
            // Nobody respawns in J-space (H1), and nothing is held that the
            // map would leave out (J5).
            outcomes.push(Outcome::Jumped { from, to, at });
        }
        outcomes
    }

    /// Whether ESI last said that the character was docked in `system`,
    /// which the log now names as left, and no logged change since that
    /// answer shows that it has undocked (H4).
    fn is_last_known_docked_in(&self, system: SystemId) -> bool {
        self.esi.last_in(system).is_some_and(|answer| {
            let changed_at = self.log.changed_at;
            answer.docked && changed_at.is_none_or(|changed| answer.asked_at >= changed)
        })
    }
}
