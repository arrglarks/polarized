//! ESI's half of a jump source: what ESI says about the character, and what
//! becomes of it.

use std::time::{Duration, SystemTime};

use polarized_core::{Space, SystemId, classify};
use polarized_esi::{Jump, LocationAnswer};

use super::log::StepKind;
use super::{Input, JumpSource, Outcome, Source};

/// How long the jump that goes with a change of system can take to come: the
/// poller may have to ask for the ship first, which takes some 10 s.
const JUMP_PATIENCE: Duration = Duration::from_secs(30);

/// What ESI has said so far.
#[derive(Debug, Default)]
pub(super) struct Esi {
    /// Its last answer.
    pub(super) last: Option<LocationAnswer>,
    /// The last one that named another system than that.
    before: Option<LocationAnswer>,
    /// When it was asked for the answer in which it saw the character's
    /// arrival in the system it last named. `None` if it saw no arrival, or
    /// one the log has already left again (C1).
    pub(super) arrived_at: Option<SystemTime>,
    /// The changes of system it saw whose jump hasn't been dealt with, in
    /// order.
    pub(super) changes: Vec<EsiChange>,
}

/// A change of system between two of ESI's answers.
#[derive(Debug, Clone, Copy)]
pub(super) struct EsiChange {
    from: SystemId,
    pub(super) to: SystemId,
    pub(super) asked_at: SystemTime,
    /// When the answer came.
    pub(super) heard_at: SystemTime,
    /// Where the log had the character before the change, if ESI didn't see
    /// it there: that is where the character went on from.
    logged_in: Option<SystemId>,
    /// The poller's jump, once it has come. It never does after a gap in
    /// polling.
    jump: Option<Jump>,
    teller: Teller,
    /// The lines of the log that are being heard get to this system.
    is_in_lines: bool,
}

/// Whose jump a change is that ESI saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Teller {
    /// The log's: it has told it already.
    Log,
    /// ESI's: it is told when the poller's jump comes.
    Esi,
    /// The log still has time to name the system (C3).
    Undecided,
}

impl Esi {
    /// The system it last named.
    pub(super) fn location(&self) -> Option<SystemId> {
        self.last.map(system_of)
    }

    /// Its last answer that named `system`, if it is recent enough to
    /// remember.
    pub(super) fn last_in(&self, system: SystemId) -> Option<LocationAnswer> {
        let mut answers = [self.last, self.before].into_iter().flatten();
        answers.find(|answer| system_of(*answer) == system)
    }

    /// The log says that the character has left `system`. If ESI still names
    /// it, that is no news about a later visit.
    pub(super) fn log_left(&mut self, system: SystemId) {
        if self.location() == Some(system) {
            self.arrived_at = None;
        }
    }

    /// The first change that the log still has time to name.
    pub(super) fn undecided(&self) -> Option<&EsiChange> {
        self.changes.iter().find(|change| change.is_undecided())
    }

    /// Where the character was before that change.
    pub(super) fn before_undecided(&self) -> Option<SystemId> {
        self.undecided().map(|change| change.from)
    }

    /// The log's lines among `inputs` are heard next.
    pub(super) fn expect(&mut self, inputs: &[Input]) {
        for change in &mut self.changes {
            change.is_in_lines = inputs.iter().any(|input| input.may_name(change.to));
        }
    }

    /// The log names `to` as the character's new system. The change to it,
    /// if ESI has already seen that, is the log's to tell. What ESI saw
    /// before that, or all of it, the log has missed: returns the last
    /// system among those, and the jumps to tell.
    ///
    /// But if ESI hasn't seen `to`, and lines read together with this one
    /// get to where ESI has the character, the log only has to catch up (J1).
    pub(super) fn log_names(&mut self, to: SystemId) -> (Option<SystemId>, Vec<Outcome>) {
        let named = (self.changes.iter()).position(|c| c.is_undecided() && c.to == to);
        if let Some(named) = named {
            self.changes[named].teller = Teller::Log;
        } else if self
            .changes
            .iter()
            .any(|c| c.is_undecided() && c.is_in_lines)
        {
            let next = self.changes.iter_mut().find(|c| c.is_undecided());
            if let Some(next) = next {
                next.logged_in = Some(to);
            }
            return (None, Vec::new());
        }
        let missed = named.unwrap_or(self.changes.len());
        let last = self.changes[..missed].iter().rfind(|c| c.is_undecided());
        (last.map(|c| c.to), self.tell_missed(missed))
    }

    /// The log has missed the undecided ones among the first `count` changes,
    /// which leaves them to ESI. Returns the jumps that have come already.
    fn tell_missed(&mut self, count: usize) -> Vec<Outcome> {
        let undecided = self.changes[..count]
            .iter_mut()
            .filter(|c| c.is_undecided());
        undecided
            .filter_map(|change| {
                change.teller = Teller::Esi;
                change.jump.map(|jump| change.told(jump))
            })
            .collect()
    }

    /// The log has missed all it could still have named. Returns the jumps
    /// that have come already.
    pub(super) fn tell_all_missed(&mut self) -> Vec<Outcome> {
        self.tell_missed(self.changes.len())
    }

    /// Forgets the changes whose jump has been told or won't come any more.
    pub(super) fn forget_changes(&mut self, now: SystemTime) {
        self.changes.retain(|change| {
            change.is_undecided() || change.jump.is_none() && now < change.heard_at + JUMP_PATIENCE
        });
    }
}

impl EsiChange {
    fn is_undecided(&self) -> bool {
        self.teller == Teller::Undecided
    }

    /// What became of the character by `jump`, which goes with this change.
    fn told(&self, jump: Jump) -> Outcome {
        let from = SystemId(jump.from);
        // Nobody gets from Abyssal deadspace to another system but by dying.
        let logged_in = (self.logged_in).filter(|_| classify(from) != Space::Abyssal);
        told(jump, logged_in.unwrap_or(from))
    }
}

/// What became of the character by `jump`, from `from`.
fn told(jump: Jump, from: SystemId) -> Outcome {
    let to = SystemId(jump.to);
    if jump.respawned {
        Outcome::Respawned { to }
    } else {
        let at = jump.seen_at;
        Outcome::Jumped { from, to, at }
    }
}

fn system_of(answer: LocationAnswer) -> SystemId {
    SystemId(answer.solar_system_id)
}

impl JumpSource {
    pub(super) fn esi_answered(&mut self, answer: LocationAnswer, now: SystemTime) -> Vec<Outcome> {
        let system = system_of(answer);
        if self.source == Source::Log && classify(system) == Space::Abyssal {
            // The log says "Unknown" there, and the character is still shown
            // where it was (J4).
            return Vec::new();
        }
        let before = self.esi.last.replace(answer);
        let mut outcomes = Vec::new();
        match before.map(system_of) {
            Some(from) if from != system => {
                self.esi.before = before;
                outcomes.extend(self.esi_saw_change(from, answer, now));
                let caught_up = self.log.ahead.is_empty();
                self.esi.arrived_at = caught_up.then_some(answer.asked_at);
            }
            Some(_) => self.log.esi_stays_in(system, answer.asked_at),
            None => {
                let reached = self.log.esi_reaches(system);
                if reached.is_none() && self.source != Source::Log {
                    self.log.ahead.clear();
                }
            }
        }
        outcomes.extend(self.settle_by_esi());
        if self.source != Source::Log {
            if self.log.ahead.is_empty() {
                // ESI isn't behind the log any more.
                self.log.location = None;
            }
            self.trust_log_if_esi_agrees();
        }
        outcomes
    }

    /// ESI's answer names another system than `from`, which its last one
    /// named. Finds out whose jump that is.
    fn esi_saw_change(
        &mut self,
        from: SystemId,
        answer: LocationAnswer,
        now: SystemTime,
    ) -> Vec<Outcome> {
        let to = system_of(answer);
        let mut outcomes = Vec::new();
        let mut logged_in = None;
        let teller = if let Some(reached) = self.log.esi_reaches(to) {
            // The log named it first (C1).
            match reached.kind {
                StepKind::Change => Teller::Log,
                StepKind::StartingPoint => {
                    logged_in = reached.after;
                    Teller::Esi
                }
            }
        } else {
            let is_held = |system: &SystemId| self.held.is_some_and(|held| held.to == *system);
            if !self.log.ahead.is_empty() {
                // A held jump may turn out never to have happened.
                logged_in = self.log.location.filter(|system| !is_held(system));
                self.log.ahead.clear();
            }
            if self.source != Source::Log {
                Teller::Esi
            } else if self.log.last == Some(to) {
                // ESI got there by a way that the log missed, and agrees
                // with it now.
                for change in &mut self.esi.changes {
                    change.logged_in = None;
                }
                outcomes = self.esi.tell_all_missed();
                if is_held(&to) {
                    Teller::Log
                } else {
                    Teller::Esi
                }
            } else {
                Teller::Undecided
            }
        };
        self.esi.changes.push(EsiChange {
            from,
            to,
            asked_at: answer.asked_at,
            heard_at: now,
            logged_in,
            jump: None,
            teller,
            is_in_lines: false,
        });
        outcomes
    }

    /// The poller's jump comes after the answer in which ESI saw the change,
    /// which has already moved the character, perhaps further on.
    pub(super) fn esi_jumped(&mut self, jump: Jump) -> Vec<Outcome> {
        let change = (self.esi.changes.iter_mut())
            .find(|c| c.to == SystemId(jump.to) && c.asked_at == jump.seen_at);
        let teller = match (&change, self.source) {
            (Some(change), _) => change.teller,
            (None, Source::Log) => Teller::Log,
            (None, Source::Esi(_)) => Teller::Esi,
        };
        let outcome = match &change {
            Some(change) => change.told(jump),
            None => told(jump, SystemId(jump.from)),
        };
        if let Some(change) = change {
            change.jump = Some(jump);
        }
        if teller == Teller::Esi && !jump.respawned && self.log.is_not_understood(jump.seen_at) {
            self.log_is_not_understood();
        }
        (teller == Teller::Esi)
            .then_some(outcome)
            .into_iter()
            .collect()
    }
}
