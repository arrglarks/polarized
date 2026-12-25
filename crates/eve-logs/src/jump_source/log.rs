//! The log's half of a jump source: what the character's Local chat log
//! says, and what becomes of it.

use std::collections::BTreeSet;
use std::mem;
use std::time::SystemTime;

use polarized_core::{SystemId, can_respawn_in, should_map_jump};
use polarized_sde::Sde;

use super::held::Held;
use super::{JumpSource, Outcome};
use crate::log_reader::{Arrival, LineKind, LogNews, Place};

/// What the log has said so far.
#[derive(Debug, Default)]
pub(super) struct Log {
    /// Whether the character's jumps are taken from it: from the first
    /// system it names.
    pub(super) is_source: bool,
    /// The system it says the character is in, once a line was written
    /// since Polarized began to follow it. The lines from before may be from
    /// a session that has ended (J2).
    pub(super) location: Option<SystemId>,
    /// The last system it named: its current one.
    pub(super) last: Option<SystemId>,
    /// What a change from there to the next system it names will be.
    next: Change,
    /// When its last change of system was read, not counting starting
    /// points.
    changed_at: Option<SystemTime>,
    /// The systems it named and left that ESI may still be about to name,
    /// as it is some seconds behind (C1). Emptied once ESI names the log's
    /// current system, unless that is one of them: ESI may then still mean
    /// the earlier visit.
    pub(super) left: BTreeSet<SystemId>,
}

/// What a change from one system the log named to the next one is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Change {
    /// A jump, or a respawn that looks like one.
    #[default]
    Jump,
    /// The log said "Unknown" in between, so it is treated like a respawn
    /// (J4).
    AfterUnknown,
    /// Neither: the next system is a starting point (J2).
    StartingPoint,
}

impl JumpSource {
    pub(super) fn log_told(&mut self, news: LogNews, now: SystemTime) -> Vec<Outcome> {
        match news {
            LogNews::Arrived(arrival) => self.log_arrived(arrival, now),
            // For now, ESI doesn't take over.
            LogNews::Trouble | LogNews::TroubleOver => Vec::new(),
        }
    }

    fn log_arrived(&mut self, arrival: Arrival, now: SystemTime) -> Vec<Outcome> {
        let log = &mut self.log;
        let starts = arrival.kind != LineKind::Next;
        let to = match arrival.place {
            Place::System(system) => system,
            // The character is still shown where it was.
            Place::Unknown if !starts && log.next != Change::StartingPoint => {
                log.next = Change::AfterUnknown;
                return Vec::new();
            }
            Place::Unknown | Place::Unusable => {
                log.next = Change::StartingPoint;
                return Vec::new();
            }
        };
        log.is_source = true;
        log.location = (arrival.kind != LineKind::Old).then_some(to);
        let change = match mem::take(&mut log.next) {
            _ if starts => Change::StartingPoint,
            change => change,
        };
        let Some(from) = log.last.replace(to).filter(|from| *from != to) else {
            return Vec::new();
        };
        log.left.insert(from);
        self.esi.log_left(from);
        if change == Change::StartingPoint {
            // Not even a held jump is settled by it.
            return Vec::new();
        }

        let from_dock = self.is_last_known_docked_in(from);
        self.log.changed_at = Some(now);
        // The line's own time, but this computer's clock may be behind (J3).
        let at = arrival.at.min(now);
        // It went on from there, so it was there (H6).
        let mut outcomes = Vec::from_iter(self.settle_as_jump());
        if change == Change::AfterUnknown {
            outcomes.push(Outcome::Respawned { to });
        } else if can_respawn_in(to) && should_map_jump(from, to, Sde::embedded()) {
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
