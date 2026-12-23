//! What is known of one peer's gate characters in a gated map (ADR 0014,
//! ADR 0018), from the handshake's check until the session has ended:
//! which of them pass, what to show for each, and whether the peer goes
//! and why. (Only a handshake check that couldn't be finished refuses the
//! peer without it, as `Unverifiable`.)
//!
//! [`PeerCharacters`] takes every event that can change them, from the
//! session and from the map's network task, and gives an [`Answer`]. In
//! every order of events:
//! - A character passes only if the ACL in force admits it. Every answer
//!   tests that anew, so a new ACL needs no event of its own:
//!   [`now`](PeerCharacters::now) takes it in.
//! - A drop is final: later events change nothing, so its reason stands
//!   until the session has ended.
//! - A check says nothing of a character switched off since it began.
//! - Switching the last character off is no drop: the peer is
//!   disconnecting.
//!
//! It only decides. Tokens are verified and characters looked up outside,
//! by [`TheirTokens`](crate::gate::TheirTokens) and
//! [`MapGate`](crate::gate::MapGate), and the network task carries the
//! answers out.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, SystemTime};

use polarized_net::GateReason;
use tokio::time::Instant;

use crate::affiliation::{Checked, Verdict};
use crate::gate::TokenRejected;

/// One peer's gate characters, shared by its session and the map's network
/// task. No character passes before [`registered`](Self::registered).
#[derive(Clone)]
pub(crate) struct PeerCharacters {
    state: Arc<Mutex<State>>,
}

/// What stands for a peer's gate characters after an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answer {
    /// Whether this answer changed which characters pass.
    pub changed: bool,
    pub passing: BTreeSet<u64>,
    /// The last check of each character that is shown, pass or fail.
    pub shown: BTreeMap<u64, Checked>,
    /// Set once none pass any more.
    pub gone: Option<Gone>,
}

/// Why none of a peer's characters pass any more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Gone {
    /// This member refuses or drops it.
    Dropped(Dropped),
    /// It switched its last one off: it is disconnecting.
    SwitchedOff,
}

/// Why a peer was dropped, and what it is remembered by (ADR 0014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Dropped {
    pub reason: GateReason,
    /// The characters whose checks failed last, leaving none.
    pub characters: Vec<u64>,
    /// When the first of their cached checks goes stale, if any was cached.
    pub fresh_until: Option<SystemTime>,
}

/// A check of some of the peer's characters that is running: the ones
/// switched off since it began, which it says nothing of (#451).
#[derive(Debug, Clone, Default)]
pub(crate) struct CheckStarted(Arc<Mutex<BTreeSet<u64>>>);

/// A token that verified during the session.
#[derive(Debug, Clone)]
pub(crate) struct TokenChecked {
    pub id: u64,
    pub token: String,
    /// When the token lapses.
    pub lapses: Instant,
    /// The character's check, by its [`Lookup`] when the token's check
    /// began: `None` if it was passing then.
    pub check: Option<Checked>,
    /// From before the token was checked.
    pub started: CheckStarted,
}

/// Whether a character whose token verified must be looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lookup {
    Needed,
    /// It passes already.
    Passing,
    /// It is off the ACL, so it is [`not_admitted`] (ADR 0018).
    NotAdmitted,
}

struct State {
    /// Whether the ACL in force admits a character.
    admits: Box<dyn Fn(u64) -> bool + Send>,
    /// How long until an `Unverifiable` character is checked again.
    retry: Duration,
    passing: BTreeSet<u64>,
    shown: BTreeMap<u64, Checked>,
    /// When the token of each character that passes lapses, and of each
    /// that passed until a re-check or a new ACL took it out.
    lapses: BTreeMap<u64, Instant>,
    /// Characters whose tokens are checked again, with that token and when:
    /// their lookup came out `Unverifiable`, or they need one after all.
    retries: BTreeMap<u64, (String, Instant)>,
    /// The checks still running or not taken in yet.
    checks: Vec<Weak<Mutex<BTreeSet<u64>>>>,
    gone: Option<Gone>,
}

impl fmt::Debug for PeerCharacters {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let state = lock(&self.state);
        f.debug_struct("PeerCharacters")
            .field("passing", &state.passing)
            .field("gone", &state.gone)
            .finish_non_exhaustive()
    }
}

impl PeerCharacters {
    /// A peer nothing is known of yet. `admits` tests a character against
    /// the ACL in force; an `Unverifiable` one is checked again after
    /// `retry`.
    pub fn new(admits: impl Fn(u64) -> bool + Send + 'static, retry: Duration) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                admits: Box::new(admits),
                retry,
                passing: BTreeSet::new(),
                shown: BTreeMap::new(),
                lapses: BTreeMap::new(),
                retries: BTreeMap::new(),
                checks: Vec::new(),
                gone: None,
            })),
        }
    }

    /// What stands now.
    pub fn now(&self) -> Answer {
        self.take_in(|_| ())
    }

    /// Whether `id`, whose token verified, must be looked up.
    pub fn lookup(&self, id: u64) -> Lookup {
        let state = lock(&self.state);
        if !(state.admits)(id) {
            Lookup::NotAdmitted
        } else if state.passing.contains(&id) {
            Lookup::Passing
        } else {
            Lookup::Needed
        }
    }

    /// The handshake checked the peer's tokens: `rejected` didn't verify,
    /// `verified` did (with when each lapses), and `looked_up` are the
    /// checks of those that needed one.
    ///
    /// Returns the characters that passed, or why the peer is refused. An
    /// ACL that changed during the lookup only counts once the peer is
    /// [`registered`](Self::registered): it can be sent that ACL then.
    pub fn handshake(
        &self,
        rejected: &[TokenRejected],
        verified: BTreeMap<u64, Instant>,
        looked_up: &BTreeMap<u64, Checked>,
    ) -> Result<Vec<u64>, GateReason> {
        let mut state = lock(&self.state);
        state.shown = verified
            .keys()
            .map(|id| (*id, looked_up.get(id).copied().unwrap_or_else(not_admitted)))
            .collect();
        state.lapses = verified;
        let verdict = decide(rejected, &state.shown);
        if let Err(reason) = verdict {
            let checks = state.shown.clone();
            state.drop_peer(reason, &checks);
        }
        verdict
    }

    /// The peer's session is being registered: from now on, the characters
    /// that passed the handshake pass, unless they have left the ACL since.
    pub fn registered(&self) -> Answer {
        self.take_in(|state| {
            for (id, check) in &mut state.shown {
                if check.verdict == Verdict::Passes && !(state.admits)(*id) {
                    *check = not_admitted();
                }
            }
            match decide(&[], &state.shown) {
                Ok(passing) => {
                    state.passing = passing.into_iter().collect();
                    let passing = &state.passing;
                    state.lapses.retain(|id, _| passing.contains(id));
                }
                Err(reason) => {
                    let checks = state.shown.clone();
                    state.drop_peer(reason, &checks);
                }
            }
        })
    }

    /// A check of some of the peer's characters begins: a token's, or a
    /// re-check of the map's. Its result comes with what this returns.
    pub fn check_started(&self) -> CheckStarted {
        let started = CheckStarted::default();
        let mut state = lock(&self.state);
        state.checks.retain(|check| check.strong_count() > 0);
        state.checks.push(Arc::downgrade(&started.0));
        started
    }

    /// A token verified during the session: it renews a passing character,
    /// or adds one just switched on that passes. One that is
    /// `Unverifiable` is checked again later
    /// ([`due_retries`](Self::due_retries)), not only when its token is
    /// renewed.
    ///
    /// A character that a re-check or a new ACL took out stays out until
    /// its last token has lapsed.
    pub fn token_checked(&self, checked: TokenChecked) -> Answer {
        let TokenChecked {
            id,
            token,
            lapses,
            check,
            started,
        } = checked;
        self.take_in(|state| {
            if lock(&started.0).contains(&id) {
                return;
            }
            state.retries.remove(&id);
            if !(state.admits)(id) {
                // If it passed until now, that ends below.
                state.shown.insert(id, not_admitted());
                return;
            }
            if state.passing.contains(&id) {
                state.lapses.insert(id, lapses);
                return;
            }
            match check {
                Some(check) if check.verdict != Verdict::Passes => {
                    state.shown.insert(id, check);
                    if check.verdict == Verdict::Unverifiable {
                        let at = (Instant::now() + state.retry).min(lapses);
                        state.retries.insert(id, (token, at));
                    }
                }
                _ if state.lapses.contains_key(&id) => {}
                Some(check) => {
                    state.passing.insert(id);
                    state.lapses.insert(id, lapses);
                    state.shown.insert(id, check);
                }
                // It passed when its check began, but its last token has
                // lapsed since: it must be looked up like a new one.
                None => {
                    state.retries.insert(id, (token, Instant::now()));
                }
            }
        })
    }

    /// A re-check of the map's characters ended. `started` is from before
    /// it, if this session was live then. Characters not in `checked`
    /// (switched on meanwhile) keep passing.
    pub fn rechecked(
        &self,
        started: Option<&CheckStarted>,
        checked: &BTreeMap<u64, Checked>,
    ) -> Answer {
        self.take_in(|state| {
            let mut failed = BTreeMap::new();
            for id in &state.passing {
                let Some(check) = checked.get(id) else {
                    continue;
                };
                if started.is_some_and(|started| lock(&started.0).contains(id)) {
                    continue;
                }
                if check.verdict == Verdict::Passes {
                    state.shown.insert(*id, *check);
                } else {
                    failed.insert(*id, Some(*check));
                }
            }
            state.take_out(failed);
        })
    }

    /// When a token next lapses.
    pub fn next_lapse(&self) -> Option<Instant> {
        lock(&self.state).lapses.values().min().copied()
    }

    /// Takes out the characters whose tokens have lapsed with no
    /// replacement: they fail `BadToken`, and aren't shown any more.
    pub fn lapse(&self) -> Answer {
        self.take_in(|state| {
            let now = Instant::now();
            let lapsed: Vec<u64> = state
                .lapses
                .iter()
                .filter(|(_, at)| **at <= now)
                .map(|(id, _)| *id)
                .collect();
            for id in &lapsed {
                state.lapses.remove(id);
                state.shown.remove(id);
            }
            state.take_out(lapsed.into_iter().map(|id| (id, None)).collect());
        })
    }

    /// When a token is next checked again.
    pub fn next_retry(&self) -> Option<Instant> {
        let state = lock(&self.state);
        state.retries.values().map(|(_, at)| *at).min()
    }

    /// The tokens due to be checked again.
    pub fn due_retries(&self) -> Vec<String> {
        let now = Instant::now();
        let mut state = lock(&self.state);
        let (due, later) = std::mem::take(&mut state.retries)
            .into_iter()
            .partition(|(_, (_, at))| *at <= now);
        state.retries = later;
        let due: BTreeMap<u64, (String, Instant)> = due;
        due.into_values().map(|(token, _)| token).collect()
    }

    /// The peer switched `id` off.
    pub fn switched_off(&self, id: u64) -> Answer {
        self.take_in(|state| {
            for check in &state.checks {
                if let Some(check) = check.upgrade() {
                    lock(&check).insert(id);
                }
            }
            state.retries.remove(&id);
            state.lapses.remove(&id);
            state.shown.remove(&id);
            if state.passing.remove(&id) && state.passing.is_empty() {
                state.go(Gone::SwitchedOff);
            }
        })
    }

    /// Takes one event in, unless the peer is gone, and then the ACL in
    /// force.
    fn take_in(&self, event: impl FnOnce(&mut State)) -> Answer {
        let mut state = lock(&self.state);
        let before = state.passing.clone();
        if state.gone.is_none() {
            event(&mut state);
            state.take_out(BTreeMap::new());
        }
        Answer {
            changed: state.passing != before,
            passing: state.passing.clone(),
            shown: state.shown.clone(),
            gone: state.gone.clone(),
        }
    }
}

impl State {
    /// Takes the passing characters among `failed` out, with their checks
    /// (`None`: its token lapsed), and those the ACL in force doesn't
    /// admit. Drops the peer if that leaves none.
    fn take_out(&mut self, mut failed: BTreeMap<u64, Option<Checked>>) {
        failed.retain(|id, _| self.passing.contains(id));
        for id in &self.passing {
            if !(self.admits)(*id) {
                failed.insert(*id, Some(not_admitted()));
            }
        }
        if failed.is_empty() {
            return;
        }
        self.passing.retain(|id| !failed.contains_key(id));
        let checks: BTreeMap<u64, Checked> = failed
            .into_iter()
            .filter_map(|(id, check)| Some((id, check?)))
            .collect();
        self.shown.extend(&checks);
        if self.passing.is_empty() {
            let reason = decide(&[], &checks).expect_err("none of them pass");
            self.drop_peer(reason, &checks);
        }
    }

    fn drop_peer(&mut self, reason: GateReason, checks: &BTreeMap<u64, Checked>) {
        self.go(Gone::Dropped(Dropped {
            reason,
            characters: checks.keys().copied().collect(),
            fresh_until: checks
                .values()
                .filter_map(|c| c.affiliation)
                .map(|a| a.fresh_until)
                .min(),
        }));
    }

    /// Nothing happens to the peer's characters any more.
    fn go(&mut self, gone: Gone) {
        self.gone = Some(gone);
        self.lapses.clear();
        self.retries.clear();
    }
}

impl Answer {
    /// Why this member refuses or drops the peer, if it does.
    pub fn dropped(&self) -> Option<&Dropped> {
        match &self.gone {
            Some(Gone::Dropped(dropped)) => Some(dropped),
            _ => None,
        }
    }
}

/// The characters that pass, or why none do (ADR 0014). `rejected` are the
/// tokens that didn't verify; `checked` the verified characters' checks.
fn decide(
    rejected: &[TokenRejected],
    checked: &BTreeMap<u64, Checked>,
) -> Result<Vec<u64>, GateReason> {
    let passing: Vec<u64> = checked
        .iter()
        .filter(|(_, c)| c.verdict == Verdict::Passes)
        .map(|(id, _)| *id)
        .collect();
    if !passing.is_empty() {
        Ok(passing)
    } else if checked.is_empty() && rejected.iter().all(|r| *r == TokenRejected::Bad) {
        Err(GateReason::BadToken)
    } else if rejected.contains(&TokenRejected::Unreachable)
        || checked.values().any(|c| c.verdict == Verdict::Unverifiable)
    {
        Err(GateReason::Unverifiable)
    } else if checked.values().all(|c| c.verdict == Verdict::NotAdmitted) {
        Err(GateReason::NotAdmitted)
    } else {
        Err(GateReason::NotAllowed)
    }
}

/// The check of a character the map's ACL doesn't admit: it is never
/// looked up (ADR 0018).
pub(crate) fn not_admitted() -> Checked {
    Checked {
        verdict: Verdict::NotAdmitted,
        affiliation: None,
        in_grace: false,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BEE: u64 = 1;
    const CEE: u64 = 2;
    const TOKEN_LIFETIME: Duration = Duration::from_secs(20 * 60);
    const RETRY: Duration = Duration::from_secs(5 * 60);

    /// The ACL in force, which lists every character unless one is taken
    /// off it.
    #[derive(Clone, Default)]
    struct Acl(Arc<Mutex<BTreeSet<u64>>>);

    impl Acl {
        fn take_off(&self, id: u64) {
            lock(&self.0).insert(id);
        }

        fn put_back(&self, id: u64) {
            lock(&self.0).remove(&id);
        }
    }

    fn check(verdict: Verdict) -> Checked {
        Checked {
            verdict,
            affiliation: None,
            in_grace: false,
        }
    }

    fn checks<const N: usize>(verdicts: [(u64, Verdict); N]) -> BTreeMap<u64, Checked> {
        verdicts.map(|(id, v)| (id, check(v))).into()
    }

    /// A peer just past the handshake's check, with `verdicts`.
    fn shaken<const N: usize>(verdicts: [(u64, Verdict); N]) -> (Acl, PeerCharacters) {
        let acl = Acl::default();
        let off = acl.clone();
        let peer = PeerCharacters::new(move |id| !lock(&off.0).contains(&id), RETRY);
        let lapses = Instant::now() + TOKEN_LIFETIME;
        let verified = verdicts.map(|(id, _)| (id, lapses)).into();
        let _ = peer.handshake(&[], verified, &checks(verdicts));
        (acl, peer)
    }

    /// A peer in a session, whose `characters` all pass.
    fn live<const N: usize>(characters: [u64; N]) -> (Acl, PeerCharacters) {
        let (acl, peer) = shaken(characters.map(|id| (id, Verdict::Passes)));
        assert_eq!(passing(&peer.registered()), characters);
        (acl, peer)
    }

    /// A check of `id`'s token that begins now, and looks it up if needed.
    fn token(peer: &PeerCharacters, id: u64, verdict: Verdict) -> TokenChecked {
        TokenChecked {
            id,
            token: format!("token of {id}"),
            lapses: Instant::now() + TOKEN_LIFETIME,
            check: match peer.lookup(id) {
                Lookup::Needed => Some(check(verdict)),
                Lookup::Passing => None,
                Lookup::NotAdmitted => Some(not_admitted()),
            },
            started: peer.check_started(),
        }
    }

    fn passing(answer: &Answer) -> Vec<u64> {
        answer.passing.iter().copied().collect()
    }

    fn shown(answer: &Answer) -> Vec<(u64, Verdict)> {
        answer
            .shown
            .iter()
            .map(|(id, c)| (*id, c.verdict))
            .collect()
    }

    fn reason(answer: &Answer) -> Option<GateReason> {
        answer.dropped().map(|d| d.reason)
    }

    #[test]
    fn a_peer_passes_the_handshake_on_any_one_passing_character() {
        let (_acl, peer) = shaken([
            (BEE, Verdict::NotAllowed),
            (CEE, Verdict::Passes),
            (3, Verdict::Unverifiable),
        ]);
        assert_eq!(passing(&peer.now()), [0; 0], "no session yet");
        let answer = peer.registered();
        assert_eq!(passing(&answer), [CEE]);
        assert_eq!(answer.gone, None);
        assert_eq!(answer.shown.len(), 3);
    }

    #[test]
    fn a_handshake_with_no_passing_character_says_why() {
        use TokenRejected::{Bad, Unreachable};
        use Verdict::{NotAdmitted, NotAllowed, Unverifiable};
        type Case<'a> = (&'a [TokenRejected], &'a [(u64, Verdict)], GateReason);
        let cases: [Case; 8] = [
            (&[], &[], GateReason::BadToken),
            (&[Bad, Bad], &[], GateReason::BadToken),
            (&[Bad, Unreachable], &[], GateReason::Unverifiable),
            (
                &[Bad],
                &[(1, NotAllowed), (2, Unverifiable)],
                GateReason::Unverifiable,
            ),
            (&[Bad], &[(1, NotAllowed)], GateReason::NotAllowed),
            (
                &[],
                &[(1, NotAdmitted), (2, NotAdmitted)],
                GateReason::NotAdmitted,
            ),
            // The ACL never widens access.
            (
                &[],
                &[(1, NotAdmitted), (2, NotAllowed)],
                GateReason::NotAllowed,
            ),
            (&[Bad], &[(1, NotAdmitted)], GateReason::NotAdmitted),
        ];
        for (rejected, verdicts, expected) in cases {
            let peer = PeerCharacters::new(|_| true, RETRY);
            let now = Instant::now();
            // One off the ACL isn't looked up.
            let looked_up = verdicts
                .iter()
                .filter(|(_, v)| *v != NotAdmitted)
                .map(|(id, v)| (*id, check(*v)))
                .collect();
            let verified = verdicts.iter().map(|(id, _)| (*id, now)).collect();
            assert_eq!(
                peer.handshake(rejected, verified, &looked_up),
                Err(expected)
            );
            let answer = peer.registered();
            assert_eq!(reason(&answer), Some(expected));
            assert_eq!(shown(&answer), verdicts);
        }
    }

    #[test]
    fn a_character_taken_off_the_acl_during_the_handshake_does_not_pass() {
        // #433
        let (acl, peer) = shaken([(BEE, Verdict::Passes), (CEE, Verdict::Passes)]);
        acl.take_off(CEE);
        let answer = peer.registered();
        assert_eq!(passing(&answer), [BEE]);
        assert_eq!(
            shown(&answer),
            [(BEE, Verdict::Passes), (CEE, Verdict::NotAdmitted)]
        );

        let (acl, peer) = shaken([(BEE, Verdict::Passes)]);
        acl.take_off(BEE);
        let answer = peer.registered();
        assert_eq!(reason(&answer), Some(GateReason::NotAdmitted));
        assert_eq!(shown(&answer), [(BEE, Verdict::NotAdmitted)]);
    }

    #[test]
    fn a_peer_left_with_a_character_outside_the_policy_is_refused_as_not_allowed() {
        let (acl, peer) = shaken([(BEE, Verdict::NotAllowed), (CEE, Verdict::Passes)]);
        acl.take_off(CEE);
        assert_eq!(reason(&peer.registered()), Some(GateReason::NotAllowed));
    }

    #[test]
    fn a_character_taken_off_the_acl_during_its_lookup_does_not_pass() {
        // #434
        for verdict in [Verdict::Passes, Verdict::NotAllowed, Verdict::Unverifiable] {
            let (acl, peer) = live([BEE]);
            let looked_up = token(&peer, CEE, verdict);
            acl.take_off(CEE);
            let answer = peer.token_checked(looked_up);
            assert_eq!(passing(&answer), [BEE]);
            assert_eq!(
                shown(&answer),
                [(BEE, Verdict::Passes), (CEE, Verdict::NotAdmitted)]
            );
            assert_eq!(peer.next_retry(), None);
        }
    }

    #[test]
    fn a_character_off_the_acl_is_not_looked_up_nor_let_in_by_that_check_later() {
        let (acl, peer) = live([BEE]);
        acl.take_off(CEE);
        assert_eq!(peer.lookup(CEE), Lookup::NotAdmitted);
        let checked = token(&peer, CEE, Verdict::Passes);
        acl.put_back(CEE);
        let answer = peer.token_checked(checked);
        assert_eq!(passing(&answer), [BEE], "nobody looked CEE up");
        assert_eq!(answer.shown[&CEE].verdict, Verdict::NotAdmitted);
    }

    #[test]
    fn a_new_acl_counts_in_the_very_next_answer() {
        let (acl, peer) = live([BEE, CEE]);
        acl.take_off(BEE);
        let answer = peer.now();
        assert!(answer.changed);
        assert_eq!(passing(&answer), [CEE]);
        assert_eq!(answer.shown[&BEE].verdict, Verdict::NotAdmitted);
        assert!(!peer.now().changed);

        // Also when the event is about another character.
        let (acl, peer) = live([BEE, CEE]);
        let renewal = token(&peer, CEE, Verdict::Passes);
        acl.take_off(BEE);
        assert_eq!(passing(&peer.token_checked(renewal)), [CEE]);
    }

    #[test]
    fn a_lookup_says_nothing_of_a_character_switched_off_since_it_began() {
        // #451
        for verdict in [Verdict::Passes, Verdict::NotAllowed, Verdict::Unverifiable] {
            let (_acl, peer) = live([BEE]);
            let stale = token(&peer, CEE, verdict);
            peer.switched_off(CEE);
            let again = token(&peer, CEE, Verdict::Passes);
            let answer = peer.token_checked(stale);
            assert_eq!(passing(&answer), [BEE]);
            assert_eq!(shown(&answer), [(BEE, Verdict::Passes)]);
            assert_eq!(peer.next_retry(), None);
            // Switched on again: that check does count.
            assert_eq!(passing(&peer.token_checked(again)), [BEE, CEE]);
        }
    }

    #[test]
    fn a_recheck_says_nothing_of_a_character_switched_off_since_it_began() {
        let (_acl, peer) = live([BEE, CEE]);
        let started = peer.check_started();
        peer.switched_off(CEE);
        let result = checks([(BEE, Verdict::Passes), (CEE, Verdict::Passes)]);
        let answer = peer.rechecked(Some(&started), &result);
        assert_eq!(shown(&answer), [(BEE, Verdict::Passes)], "CEE stays off");

        // Nor if it was switched on again and passes.
        let started = peer.check_started();
        peer.switched_off(CEE);
        peer.token_checked(token(&peer, CEE, Verdict::Passes));
        let result = checks([(CEE, Verdict::NotAllowed)]);
        let answer = peer.rechecked(Some(&started), &result);
        assert_eq!(passing(&answer), [BEE, CEE]);
        // One that begins now does count.
        let started = peer.check_started();
        let answer = peer.rechecked(Some(&started), &result);
        assert_eq!(passing(&answer), [BEE]);
    }

    #[test]
    fn a_renewal_does_not_bring_back_a_character_a_recheck_took_out_meanwhile() {
        let (_acl, peer) = live([BEE, CEE]);
        let renewal = token(&peer, CEE, Verdict::Passes);
        let result = checks([(CEE, Verdict::NotAllowed)]);
        assert_eq!(passing(&peer.rechecked(None, &result)), [BEE]);
        let answer = peer.token_checked(renewal);
        assert_eq!(passing(&answer), [BEE]);
        assert_eq!(answer.shown[&CEE].verdict, Verdict::NotAllowed);
        assert_eq!(peer.next_retry(), None);
        // Nor does a new lookup, until its last token has lapsed.
        let answer = peer.token_checked(token(&peer, CEE, Verdict::Passes));
        assert_eq!(passing(&answer), [BEE]);
    }

    #[test]
    fn a_recheck_leaves_alone_a_character_it_did_not_check() {
        let (_acl, peer) = live([BEE, CEE]);
        let answer = peer.rechecked(None, &checks([(BEE, Verdict::NotAllowed)]));
        assert_eq!(passing(&answer), [CEE]);
        assert_eq!(answer.gone, None);
    }

    #[test]
    fn a_recheck_that_drops_a_peer_off_the_acl_drops_it_for_the_acl() {
        // #452: only a peer dropped for the ACL is forgotten at once.
        let (acl, peer) = live([BEE]);
        acl.take_off(BEE);
        let answer = peer.rechecked(None, &checks([(BEE, Verdict::NotAllowed)]));
        assert_eq!(reason(&answer), Some(GateReason::NotAdmitted));
        assert_eq!(shown(&answer), [(BEE, Verdict::NotAdmitted)]);
    }

    #[test]
    fn a_dropped_peer_is_remembered_by_the_characters_that_failed() {
        let fresh_until = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let failed = |fresh_for| Checked {
            affiliation: Some(crate::CachedAffiliation {
                corporation_id: 1,
                alliance_id: None,
                checked_at: SystemTime::UNIX_EPOCH,
                fresh_until: fresh_until + Duration::from_secs(fresh_for),
            }),
            ..check(Verdict::NotAllowed)
        };
        let (_acl, peer) = live([BEE, CEE]);
        let answer = peer.rechecked(None, &[(BEE, failed(60)), (CEE, failed(0))].into());
        assert_eq!(
            answer.dropped(),
            Some(&Dropped {
                reason: GateReason::NotAllowed,
                characters: vec![BEE, CEE],
                fresh_until: Some(fresh_until),
            })
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_token_that_lapses_with_no_replacement_takes_its_character_out() {
        let (_acl, peer) = live([BEE, CEE]);
        tokio::time::advance(TOKEN_LIFETIME / 2).await;
        assert!(!peer.lapse().changed);
        assert!(
            !peer
                .token_checked(token(&peer, BEE, Verdict::Passes))
                .changed
        );

        tokio::time::advance(TOKEN_LIFETIME / 2).await;
        assert_eq!(peer.next_lapse(), Some(Instant::now()));
        let answer = peer.lapse();
        assert_eq!(passing(&answer), [BEE]);
        assert_eq!(shown(&answer), [(BEE, Verdict::Passes)]);

        tokio::time::advance(TOKEN_LIFETIME / 2).await;
        let answer = peer.lapse();
        assert_eq!(reason(&answer), Some(GateReason::BadToken));
        assert_eq!(peer.next_lapse(), None, "nothing left to wait for");
    }

    #[tokio::test(start_paused = true)]
    async fn a_character_whose_token_lapses_during_its_renewal_is_looked_up_at_once() {
        for taken_out in [false, true] {
            let (_acl, peer) = live([BEE, CEE]);
            tokio::time::advance(TOKEN_LIFETIME / 2).await;
            peer.token_checked(token(&peer, BEE, Verdict::Passes));
            let renewal = token(&peer, CEE, Verdict::Passes);
            if taken_out {
                peer.rechecked(None, &checks([(CEE, Verdict::NotAllowed)]));
            }
            tokio::time::advance(TOKEN_LIFETIME / 2).await;
            assert_eq!(passing(&peer.lapse()), [BEE]);

            // Nobody has looked CEE up since, so it can't pass on that.
            let answer = peer.token_checked(renewal);
            assert_eq!(shown(&answer), [(BEE, Verdict::Passes)]);
            assert_eq!(peer.due_retries(), ["token of 2"]);
            let answer = peer.token_checked(token(&peer, CEE, Verdict::Passes));
            assert_eq!(passing(&answer), [BEE, CEE]);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_unverifiable_character_is_checked_again_until_it_is_switched_off() {
        let (_acl, peer) = live([BEE]);
        let answer = peer.token_checked(token(&peer, CEE, Verdict::Unverifiable));
        assert_eq!(passing(&answer), [BEE]);
        assert_eq!(answer.shown[&CEE].verdict, Verdict::Unverifiable);
        assert_eq!(peer.next_retry(), Some(Instant::now() + RETRY));
        assert!(peer.due_retries().is_empty());
        tokio::time::advance(RETRY).await;
        assert_eq!(peer.due_retries(), ["token of 2"]);
        assert_eq!(peer.next_retry(), None);

        peer.token_checked(token(&peer, CEE, Verdict::Unverifiable));
        peer.switched_off(CEE);
        assert_eq!(peer.next_retry(), None);
    }

    #[test]
    fn switching_the_last_character_off_is_not_a_drop() {
        let (acl, peer) = live([BEE, CEE]);
        assert_eq!(peer.switched_off(CEE).gone, None);
        let answer = peer.switched_off(BEE);
        assert_eq!(answer.gone, Some(Gone::SwitchedOff));
        assert_eq!(shown(&answer), []);
        // Nor does anything after it make it one.
        acl.take_off(BEE);
        for verdict in [Verdict::Passes, Verdict::NotAllowed] {
            let answer = peer.rechecked(None, &checks([(BEE, verdict)]));
            assert_eq!(answer.gone, Some(Gone::SwitchedOff));
            assert_eq!(shown(&answer), []);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_reason_for_a_drop_stands_whatever_comes_after() {
        type Step = fn(&Acl, &PeerCharacters) -> Answer;
        // CEE is passing too, but goes the same way as BEE.
        let causes: [(GateReason, Step); 4] = [
            (GateReason::NotAdmitted, |acl, peer| {
                acl.take_off(BEE);
                acl.take_off(CEE);
                peer.now()
            }),
            (GateReason::NotAllowed, |_, peer| {
                let failed = [(BEE, Verdict::NotAllowed), (CEE, Verdict::NotAllowed)];
                peer.rechecked(None, &checks(failed))
            }),
            (GateReason::Unverifiable, |_, peer| {
                let failed = [(BEE, Verdict::Unverifiable), (CEE, Verdict::Unverifiable)];
                peer.rechecked(None, &checks(failed))
            }),
            (GateReason::BadToken, |_, peer| peer.lapse()),
        ];
        let later: [Step; 11] = [
            |_, peer| peer.now(),
            |_, peer| peer.registered(),
            |acl, peer| {
                acl.take_off(BEE);
                acl.take_off(CEE);
                peer.now()
            },
            |acl, peer| {
                acl.put_back(BEE);
                acl.put_back(CEE);
                peer.now()
            },
            |_, peer| peer.token_checked(token(peer, BEE, Verdict::Passes)),
            |acl, peer| {
                acl.put_back(3);
                peer.token_checked(token(peer, 3, Verdict::Passes))
            },
            |_, peer| peer.token_checked(token(peer, 3, Verdict::Unverifiable)),
            |_, peer| peer.rechecked(None, &checks([(BEE, Verdict::Passes)])),
            |_, peer| {
                let failed = [(BEE, Verdict::NotAllowed), (CEE, Verdict::Unverifiable)];
                peer.rechecked(None, &checks(failed))
            },
            |_, peer| peer.lapse(),
            |_, peer| {
                peer.switched_off(BEE);
                peer.switched_off(CEE)
            },
        ];
        for (expected, cause) in causes {
            for (n, then) in later.iter().enumerate() {
                let (acl, peer) = live([BEE, CEE]);
                // So that a lapse has something to take out.
                tokio::time::advance(TOKEN_LIFETIME).await;
                // Checks that began before the drop and end after it.
                let renewal = token(&peer, BEE, Verdict::Passes);
                let lookup = token(&peer, 3, Verdict::Passes);
                let started = peer.check_started();
                let dropped = cause(&acl, &peer);
                assert_eq!(reason(&dropped), Some(expected));
                assert!(dropped.changed);
                let after = then(&acl, &peer);
                let unchanged = Answer {
                    changed: false,
                    ..dropped
                };
                assert_eq!(after, unchanged, "{expected:?}, then event {n}");
                assert_eq!(peer.token_checked(renewal), unchanged);
                assert_eq!(peer.token_checked(lookup), unchanged);
                let result = checks([(BEE, Verdict::Passes)]);
                assert_eq!(peer.rechecked(Some(&started), &result), unchanged);
                assert_eq!((peer.next_lapse(), peer.next_retry()), (None, None));
            }
        }
    }
}
