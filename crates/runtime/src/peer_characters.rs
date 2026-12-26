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
//! - A check says nothing of a character switched off since it began, and
//!   doesn't bring back one a re-check or a new ACL took out since, though
//!   its token still counts as that one's last.
//! - A character that was taken out is checked again with its last token,
//!   until that lapses: at once when the ACL admits it again, and every
//!   retry interval while it is `Unverifiable`. One that is `NotAllowed`
//!   waits for its next token.
//! - Switching the last character off is no drop: the peer is
//!   disconnecting.
//!
//! It only decides, and tells the session when a check is due
//! ([`retry_due`](PeerCharacters::retry_due)). Tokens are verified and
//! characters looked up outside, by
//! [`TheirTokens`](crate::gate::TheirTokens) and
//! [`MapGate`](crate::gate::MapGate), and the network task carries the
//! answers out.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, SystemTime};

use polarized_net::GateReason;
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::affiliation::{Checked, Verdict};
use crate::gate::{GATE_CHECK_TIMEOUT, TokenRejected};

/// One peer's gate characters, shared by its session and the map's network
/// task. No character passes before [`registered`](Self::registered).
#[derive(Clone)]
pub(crate) struct PeerCharacters {
    state: Arc<Mutex<State>>,
    /// Told when [`next_retry`](Self::next_retry) changes.
    retry_changed: Arc<Notify>,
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

/// A check of some of the peer's characters that is running: what has
/// happened to them since it began.
#[derive(Debug, Clone, Default)]
pub(crate) struct CheckStarted(Arc<Mutex<BTreeMap<u64, Since>>>);

/// What happened to a character since a check began.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Since {
    /// The check says nothing of it (#451).
    SwitchedOff,
    /// A re-check or a new ACL took it out: the check doesn't bring it
    /// back.
    TakenOut,
}

/// A gate token that verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token {
    pub token: String,
    pub lapses: Instant,
}

/// A token that verified during the session.
#[derive(Debug, Clone)]
pub(crate) struct TokenChecked {
    pub id: u64,
    pub token: Token,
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

/// When a character's token is checked again.
struct Retry {
    at: Instant,
    /// The token to check, unless [`State::tokens`] has the character's
    /// last one.
    token: String,
}

struct State {
    /// Whether the ACL in force admits a character.
    admits: Box<dyn Fn(u64) -> bool + Send>,
    /// How long until an `Unverifiable` character is checked again.
    retry: Duration,
    passing: BTreeSet<u64>,
    shown: BTreeMap<u64, Checked>,
    /// The last token of each character that passes, and of each that was
    /// taken out: it passes no more, or the ACL stopped admitting it while
    /// it was checked.
    tokens: BTreeMap<u64, Token>,
    /// Characters whose tokens are checked again: their lookup came out
    /// `Unverifiable`, or they need one after all. One that was taken out
    /// stays here while it is checked, in case that gives no result.
    retries: BTreeMap<u64, Retry>,
    /// The checks still running or not taken in yet.
    checks: Vec<Weak<Mutex<BTreeMap<u64, Since>>>>,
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
                tokens: BTreeMap::new(),
                retries: BTreeMap::new(),
                checks: Vec::new(),
                gone: None,
            })),
            retry_changed: Arc::default(),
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
    /// `verified` did, and `looked_up` are the checks of those that needed
    /// one.
    ///
    /// Returns the characters that passed, or why the peer is refused. An
    /// ACL that changed during the lookup only counts once the peer is
    /// [`registered`](Self::registered): it can be sent that ACL then.
    pub fn handshake(
        &self,
        rejected: &[TokenRejected],
        verified: BTreeMap<u64, Token>,
        looked_up: &BTreeMap<u64, Checked>,
    ) -> Result<Vec<u64>, GateReason> {
        let mut state = lock(&self.state);
        state.shown = verified
            .keys()
            .map(|id| (*id, looked_up.get(id).copied().unwrap_or_else(not_admitted)))
            .collect();
        state.tokens = verified;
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
            // Only those that passed the handshake can be taken out.
            let shown = &state.shown;
            state
                .tokens
                .retain(|id, _| shown.get(id).is_some_and(|c| c.verdict == Verdict::Passes));
            for (id, check) in &mut state.shown {
                if check.verdict == Verdict::Passes && !(state.admits)(*id) {
                    *check = not_admitted();
                }
            }
            match decide(&[], &state.shown) {
                Ok(passing) => state.passing = passing.into_iter().collect(),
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
    /// or adds one that passes: one just switched on, or one that was taken
    /// out before the check began. One that is `Unverifiable` is checked
    /// again later ([`due_retries`](Self::due_retries)), not only when its
    /// token is renewed.
    pub fn token_checked(&self, checked: TokenChecked) -> Answer {
        let TokenChecked {
            id,
            token,
            check,
            started,
        } = checked;
        self.take_in(|state| {
            let now = Instant::now();
            if token.lapses <= now {
                return;
            }
            let since = lock(&started.0).get(&id).copied();
            let check = match since {
                Some(Since::SwitchedOff) => return,
                // Nobody has looked it up since.
                Some(Since::TakenOut) => None,
                None => check,
            };
            // Whether it passes, or was taken out and its token hasn't
            // lapsed.
            let held = state.tokens.contains_key(&id);
            let verdict = check.map(|c| c.verdict);
            if !(state.admits)(id) {
                // One off the ACL since its token came waits for its next
                // token; the ACL took any other out.
                if held || verdict != Some(Verdict::NotAdmitted) {
                    state.renew(id, token);
                }
                state.retries.remove(&id);
                // If it passed until now, that ends below.
                state.shown.insert(id, not_admitted());
                return;
            }
            if held {
                state.renew(id, token.clone());
            }
            if state.passing.contains(&id) {
                return;
            }
            match check {
                Some(check) if check.verdict == Verdict::Passes => {
                    state.renew(id, token);
                    state.retries.remove(&id);
                    state.passing.insert(id);
                    state.shown.insert(id, check);
                }
                Some(check) if check.verdict == Verdict::Unverifiable => {
                    let at = (now + state.retry).min(token.lapses);
                    state.shown.insert(id, check);
                    let token = token.token;
                    state.retries.insert(id, Retry { at, token });
                }
                // (If it is `NotAdmitted`, the ACL has changed since: it is
                // looked up below if it was taken out.)
                Some(check) => {
                    state.retries.remove(&id);
                    state.shown.insert(id, check);
                }
                // What took it out says when it is checked again.
                None if held => {}
                // It passed when its check began, but its last token has
                // lapsed since: it must be looked up like a new one.
                None => {
                    let (at, token) = (now, token.token);
                    state.retries.insert(id, Retry { at, token });
                }
            }
        })
    }

    /// A re-check of the map's characters ended. `started` is from before
    /// it, if this session was live then. Characters not in `checked`
    /// (switched on meanwhile) keep passing.
    ///
    /// It still counts for one that was taken out and passes again since:
    /// if it failed, the map's cache has that answer, newer than the one it
    /// passed on.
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
                let since = started.and_then(|started| lock(&started.0).get(id).copied());
                if since == Some(Since::SwitchedOff) {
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
        let state = lock(&self.state);
        state.tokens.values().map(|token| token.lapses).min()
    }

    /// Takes out the characters whose tokens have lapsed with no
    /// replacement: they fail `BadToken`, and aren't shown any more. Those
    /// taken out already aren't shown nor checked again either.
    pub fn lapse(&self) -> Answer {
        self.take_in(|state| {
            let now = Instant::now();
            let lapsed: Vec<u64> = state
                .tokens
                .iter()
                .filter(|(_, token)| token.lapses <= now)
                .map(|(id, _)| *id)
                .collect();
            for id in &lapsed {
                state.tokens.remove(id);
                state.retries.remove(id);
                state.shown.remove(id);
            }
            state.take_out(lapsed.into_iter().map(|id| (id, None)).collect());
        })
    }

    /// When a token is next checked again.
    fn next_retry(&self) -> Option<Instant> {
        lock(&self.state).next_retry()
    }

    /// Waits until a token is due to be checked again, also if that changes
    /// meanwhile: the network task takes in new ACLs and re-checks.
    pub async fn retry_due(&self) {
        loop {
            let changed = self.retry_changed.notified();
            match self.next_retry() {
                Some(at) => tokio::select! {
                    () = tokio::time::sleep_until(at) => return,
                    () = changed => {}
                },
                None => changed.await,
            }
        }
    }

    /// The tokens due to be checked again.
    ///
    /// A character that was taken out stays due after the retry interval,
    /// in case this check gives no result.
    pub fn due_retries(&self) -> Vec<String> {
        let now = Instant::now();
        let mut state = lock(&self.state);
        let State {
            retries,
            tokens,
            retry,
            ..
        } = &mut *state;
        // By then this check has ended, so they don't pile up.
        let again = now + (*retry).max(GATE_CHECK_TIMEOUT);
        let mut due = Vec::new();
        retries.retain(|id, retry| {
            if retry.at > now {
                return true;
            }
            let last = tokens.get(id).map(|last| &last.token);
            due.push(last.unwrap_or(&retry.token).clone());
            retry.at = again;
            last.is_some()
        });
        due
    }

    /// The peer switched `id` off. If the ACL in force had left it none, that
    /// is a drop: it may have switched off for that ACL (#562).
    pub fn switched_off(&self, id: u64) -> Answer {
        self.take_in(|state| {
            state.take_out(BTreeMap::new());
            if state.gone.is_some() {
                return;
            }
            for check in &state.checks {
                if let Some(check) = check.upgrade() {
                    lock(&check).insert(id, Since::SwitchedOff);
                }
            }
            state.retries.remove(&id);
            state.tokens.remove(&id);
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
        let retry_before = state.next_retry();
        if state.gone.is_none() {
            event(&mut state);
            state.take_out(BTreeMap::new());
            state.check_admitted_again();
        }
        if state.next_retry() != retry_before {
            self.retry_changed.notify_one();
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
        for running in self.checks.iter().filter_map(Weak::upgrade) {
            let mut since = lock(&running);
            for id in checks.keys() {
                since.entry(*id).or_insert(Since::TakenOut);
            }
        }
        let retry_at = Instant::now() + self.retry;
        for (id, check) in &checks {
            if check.verdict == Verdict::Unverifiable
                && let Some(token) = self.tokens.get(id)
            {
                let token = token.token.clone();
                self.retries.insert(
                    *id,
                    Retry {
                        at: retry_at,
                        token,
                    },
                );
            }
        }
        if self.passing.is_empty() {
            let reason = decide(&[], &checks).expect_err("none of them pass");
            self.drop_peer(reason, &checks);
        }
    }

    /// Has the characters that are out because the ACL didn't admit them
    /// checked at once if the one in force does, and not before.
    fn check_admitted_again(&mut self) {
        for (id, token) in &self.tokens {
            let verdict = self.shown.get(id).map(|c| c.verdict);
            if verdict != Some(Verdict::NotAdmitted) {
                continue;
            }
            if (self.admits)(*id) {
                // One already waiting, or being checked, stays as it is.
                self.retries.entry(*id).or_insert_with(|| Retry {
                    at: Instant::now(),
                    token: token.token.clone(),
                });
            } else {
                self.retries.remove(id);
            }
        }
    }

    /// `token` is `id`'s last one, unless it lapses before the one it has.
    fn renew(&mut self, id: u64, token: Token) {
        if let Some(last) = self.tokens.get(&id)
            && last.lapses >= token.lapses
        {
            return;
        }
        self.tokens.insert(id, token);
    }

    fn next_retry(&self) -> Option<Instant> {
        self.retries.values().map(|retry| retry.at).min()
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
        self.tokens.clear();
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
        let verified = verdicts.map(|(id, _)| (id, token_of(id))).into();
        let _ = peer.handshake(&[], verified, &checks(verdicts));
        (acl, peer)
    }

    /// A peer in a session, whose `characters` all pass.
    fn live<const N: usize>(characters: [u64; N]) -> (Acl, PeerCharacters) {
        let (acl, peer) = shaken(characters.map(|id| (id, Verdict::Passes)));
        assert_eq!(passing(&peer.registered()), characters);
        (acl, peer)
    }

    /// A token of `id`'s handed out now.
    fn token_of(id: u64) -> Token {
        Token {
            token: format!("token of {id}"),
            lapses: Instant::now() + TOKEN_LIFETIME,
        }
    }

    /// A check of `id`'s token that begins now, and looks it up if needed.
    fn token(peer: &PeerCharacters, id: u64, verdict: Verdict) -> TokenChecked {
        TokenChecked {
            id,
            token: token_of(id),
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
            // One off the ACL isn't looked up.
            let looked_up = verdicts
                .iter()
                .filter(|(_, v)| *v != NotAdmitted)
                .map(|(id, v)| (*id, check(*v)))
                .collect();
            let verified = verdicts
                .iter()
                .map(|(id, _)| (*id, token_of(*id)))
                .collect();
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
        // A new lookup does.
        let answer = peer.token_checked(token(&peer, CEE, Verdict::Passes));
        assert_eq!(passing(&answer), [BEE, CEE]);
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

    /// CEE is taken off the ACL and put back, and both are taken in.
    fn cee_off_and_on_the_acl(acl: &Acl, peer: &PeerCharacters) {
        acl.take_off(CEE);
        peer.now();
        acl.put_back(CEE);
        peer.now();
    }

    /// BEE and CEE pass, then CEE is taken off the ACL.
    fn cee_off_the_acl() -> (Acl, PeerCharacters) {
        let (acl, peer) = live([BEE, CEE]);
        acl.take_off(CEE);
        assert_eq!(passing(&peer.now()), [BEE]);
        assert_eq!(peer.next_retry(), None);
        (acl, peer)
    }

    /// BEE and CEE pass, then a re-check finds CEE `verdict`.
    fn cee_fails_a_recheck(verdict: Verdict) -> (Acl, PeerCharacters) {
        let (acl, peer) = live([BEE, CEE]);
        let answer = peer.rechecked(None, &checks([(CEE, verdict)]));
        assert_eq!(
            shown(&answer),
            [(BEE, Verdict::Passes), (CEE, verdict)],
            "taken out"
        );
        (acl, peer)
    }

    #[tokio::test(start_paused = true)]
    async fn a_character_the_acl_admits_again_is_looked_up_at_once() {
        // #463
        let (acl, peer) = cee_off_the_acl();
        acl.put_back(CEE);
        let answer = peer.now();
        assert_eq!(passing(&answer), [BEE], "not before it is looked up");
        assert_eq!(peer.due_retries(), ["token of 2"]);
        peer.now();
        assert!(peer.due_retries().is_empty(), "one lookup at a time");
        let answer = peer.token_checked(token(&peer, CEE, Verdict::Passes));
        assert!(answer.changed);
        assert_eq!(
            shown(&answer),
            [(BEE, Verdict::Passes), (CEE, Verdict::Passes)]
        );
        assert_eq!(peer.next_retry(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_character_taken_off_the_acl_before_it_ever_passed_is_looked_up_once_back_on() {
        // During the handshake.
        let (acl, peer) = shaken([(BEE, Verdict::Passes), (CEE, Verdict::Passes)]);
        acl.take_off(CEE);
        peer.registered();
        acl.put_back(CEE);
        peer.now();
        assert_eq!(peer.due_retries(), ["token of 2"]);

        // During its lookup.
        let (acl, peer) = live([BEE]);
        let looked_up = token(&peer, CEE, Verdict::Passes);
        acl.take_off(CEE);
        peer.token_checked(looked_up);
        acl.put_back(CEE);
        assert_eq!(passing(&peer.now()), [BEE]);
        assert_eq!(peer.due_retries(), ["token of 2"]);

        // One off it when its token came waits for its next token.
        let (acl, peer) = live([BEE]);
        acl.take_off(CEE);
        peer.token_checked(token(&peer, CEE, Verdict::Passes));
        acl.put_back(CEE);
        peer.now();
        assert_eq!(peer.next_retry(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn an_acl_that_changes_again_during_the_lookup_counts() {
        // Taken off again: the lookup doesn't let it in, and the next ACL
        // with it has it looked up again.
        let (acl, peer) = cee_off_the_acl();
        acl.put_back(CEE);
        peer.now();
        peer.due_retries();
        let looked_up = token(&peer, CEE, Verdict::Passes);
        acl.take_off(CEE);
        assert_eq!(passing(&peer.token_checked(looked_up)), [BEE]);
        assert_eq!(peer.next_retry(), None);
        acl.put_back(CEE);
        peer.now();
        assert_eq!(peer.due_retries(), ["token of 2"]);

        // A check that found it off the ACL, and ends once it is back on.
        acl.take_off(CEE);
        let not_looked_up = token(&peer, CEE, Verdict::Passes);
        acl.put_back(CEE);
        assert_eq!(passing(&peer.token_checked(not_looked_up)), [BEE]);
        assert_eq!(peer.due_retries(), ["token of 2"]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_character_a_recheck_could_not_check_is_checked_again_until_it_passes() {
        // #463
        let (_acl, peer) = cee_fails_a_recheck(Verdict::Unverifiable);
        for _ in 0..2 {
            assert_eq!(peer.next_retry(), Some(Instant::now() + RETRY));
            tokio::time::advance(RETRY).await;
            assert_eq!(peer.due_retries(), ["token of 2"]);
            let answer = peer.token_checked(token(&peer, CEE, Verdict::Unverifiable));
            assert_eq!(answer.shown[&CEE].verdict, Verdict::Unverifiable);
        }
        // Also after a check that gave no result, such as one that took
        // too long.
        tokio::time::advance(RETRY).await;
        assert_eq!(peer.due_retries(), ["token of 2"]);
        assert_eq!(peer.next_retry(), Some(Instant::now() + RETRY));

        let answer = peer.token_checked(token(&peer, CEE, Verdict::Passes));
        assert_eq!(passing(&answer), [BEE, CEE]);
        assert_eq!(peer.next_retry(), None);
    }

    #[test]
    fn a_character_outside_the_policy_waits_for_its_next_token() {
        let (acl, peer) = cee_fails_a_recheck(Verdict::NotAllowed);
        assert_eq!(peer.next_retry(), None);
        // Nor does the ACL change that.
        cee_off_and_on_the_acl(&acl, &peer);
        assert_eq!(peer.next_retry(), None);
        // Still outside it, then back in.
        let answer = peer.token_checked(token(&peer, CEE, Verdict::NotAllowed));
        assert_eq!(answer.shown[&CEE].verdict, Verdict::NotAllowed);
        assert_eq!(peer.next_retry(), None);
        let answer = peer.token_checked(token(&peer, CEE, Verdict::Passes));
        assert_eq!(passing(&answer), [BEE, CEE]);
    }

    #[test]
    fn a_check_from_before_a_character_was_taken_out_does_not_bring_it_back() {
        for verdict in [
            Verdict::NotAdmitted,
            Verdict::NotAllowed,
            Verdict::Unverifiable,
        ] {
            let (acl, peer) = live([BEE, CEE]);
            let recheck = peer.check_started();
            let started = peer.check_started();
            if verdict == Verdict::NotAdmitted {
                cee_off_and_on_the_acl(&acl, &peer);
            } else {
                peer.rechecked(None, &checks([(CEE, verdict)]));
            }
            let retry = peer.next_retry();
            // Its token took so long to verify that CEE was looked up.
            let stale = TokenChecked {
                started,
                ..token(&peer, CEE, Verdict::Passes)
            };
            assert!(stale.check.is_some());
            let answer = peer.token_checked(stale);
            assert_eq!(passing(&answer), [BEE]);
            assert_eq!(answer.shown[&CEE].verdict, verdict);
            let result = checks([(BEE, Verdict::Passes), (CEE, Verdict::Passes)]);
            let answer = peer.rechecked(Some(&recheck), &result);
            assert_eq!(passing(&answer), [BEE]);
            assert_eq!(peer.next_retry(), retry, "its own check still comes");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_character_taken_out_is_checked_again_with_its_newest_token() {
        let (acl, peer) = live([BEE, CEE]);
        tokio::time::advance(TOKEN_LIFETIME / 2).await;
        peer.token_checked(token(&peer, BEE, Verdict::Passes));
        // One renewal began before CEE was taken out, the other while it
        // is off the ACL.
        let during = token(&peer, CEE, Verdict::Passes);
        acl.take_off(CEE);
        peer.now();
        for (renewal, name) in [
            (during, "during"),
            (token(&peer, CEE, Verdict::Passes), "after"),
        ] {
            tokio::time::advance(Duration::from_secs(1)).await;
            let lapses = Instant::now() + TOKEN_LIFETIME;
            let token = Token {
                token: name.into(),
                lapses,
            };
            let answer = peer.token_checked(TokenChecked { token, ..renewal });
            assert_eq!(answer.shown[&CEE].verdict, Verdict::NotAdmitted);
            acl.put_back(CEE);
            peer.now();
            assert_eq!(peer.due_retries(), [name]);
            acl.take_off(CEE);
            peer.now();
        }

        // So it is still shown when its first token would have lapsed.
        tokio::time::advance(TOKEN_LIFETIME / 2).await;
        assert!(peer.lapse().shown.contains_key(&CEE));

        // One already waiting for its check takes the newer token too.
        let (_acl, peer) = live([BEE, CEE]);
        tokio::time::advance(Duration::from_secs(1)).await;
        let mut renewal = token(&peer, CEE, Verdict::Passes);
        renewal.token.token = "newer".into();
        peer.rechecked(None, &checks([(CEE, Verdict::Unverifiable)]));
        let retry = peer.next_retry();
        peer.token_checked(renewal);
        assert_eq!(peer.next_retry(), retry);
        tokio::time::advance(RETRY).await;
        assert_eq!(peer.due_retries(), ["newer"]);
    }

    #[tokio::test(start_paused = true)]
    async fn an_older_token_checked_last_does_not_replace_a_newer_one() {
        let (_acl, peer) = cee_fails_a_recheck(Verdict::Unverifiable);
        let older = token(&peer, CEE, Verdict::Passes);
        tokio::time::advance(TOKEN_LIFETIME / 2).await;
        peer.token_checked(token(&peer, BEE, Verdict::Passes));
        peer.token_checked(token(&peer, CEE, Verdict::Passes));
        peer.token_checked(older);
        tokio::time::advance(TOKEN_LIFETIME / 2).await;
        assert_eq!(passing(&peer.lapse()), [BEE, CEE]);
    }

    /// Ways for CEE to be waiting for a check, or being checked.
    fn cee_waiting() -> [(Acl, PeerCharacters); 2] {
        let (acl, peer) = cee_off_the_acl();
        acl.put_back(CEE);
        peer.now();
        [(acl, peer), cee_fails_a_recheck(Verdict::Unverifiable)]
    }

    #[tokio::test(start_paused = true)]
    async fn a_character_switched_off_while_a_check_waits_is_not_checked_again() {
        for (acl, peer) in cee_waiting() {
            assert!(peer.next_retry().is_some());
            let running = token(&peer, CEE, Verdict::Passes);
            peer.switched_off(CEE);
            assert_eq!(peer.next_retry(), None);
            let answer = peer.token_checked(running);
            assert_eq!(shown(&answer), [(BEE, Verdict::Passes)]);
            cee_off_and_on_the_acl(&acl, &peer);
            assert_eq!(peer.next_retry(), None);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_peer_dropped_while_a_check_waits_is_not_checked_again() {
        for (_acl, peer) in cee_waiting() {
            let running = token(&peer, CEE, Verdict::Passes);
            let dropped = peer.rechecked(None, &checks([(BEE, Verdict::NotAllowed)]));
            assert_eq!(reason(&dropped), Some(GateReason::NotAllowed));
            assert_eq!(peer.next_retry(), None);
            let answer = peer.token_checked(running);
            assert_eq!(answer.gone, dropped.gone);
            assert_eq!(passing(&answer), [0; 0]);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_character_whose_token_lapses_while_a_check_waits_is_not_checked_again() {
        for (acl, peer) in cee_waiting() {
            tokio::time::advance(TOKEN_LIFETIME / 2).await;
            peer.token_checked(token(&peer, BEE, Verdict::Passes));
            // Its last token, being checked when it lapses.
            let mut running = token(&peer, CEE, Verdict::Passes);
            running.token.lapses -= TOKEN_LIFETIME / 2;
            tokio::time::advance(TOKEN_LIFETIME / 2).await;
            assert_eq!(shown(&peer.lapse()), [(BEE, Verdict::Passes)]);
            assert_eq!(peer.next_retry(), None);
            let answer = peer.token_checked(running);
            assert_eq!(shown(&answer), [(BEE, Verdict::Passes)]);
            cee_off_and_on_the_acl(&acl, &peer);
            assert_eq!(peer.next_retry(), None);
            // A new token has it looked up as usual.
            let answer = peer.token_checked(token(&peer, CEE, Verdict::Passes));
            assert_eq!(passing(&answer), [BEE, CEE]);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn waiting_for_a_check_notices_one_that_comes_due_meanwhile() {
        // As the session waits, while the network task takes in a new ACL.
        let (acl, peer) = cee_off_the_acl();
        let session = peer.clone();
        let start = Instant::now();
        let waiting = tokio::spawn(async move {
            session.retry_due().await;
            Instant::now()
        });
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!waiting.is_finished());
        acl.put_back(CEE);
        peer.now();
        let noticed = tokio::time::timeout(RETRY, waiting).await;
        let noticed = noticed.expect("it is noticed").unwrap();
        assert_eq!(noticed, start + Duration::from_secs(1));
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

    #[test]
    fn switching_the_last_character_off_once_the_acl_took_it_off_is_a_drop() {
        // The network task hasn't taken the new ACL in yet (#562).
        let (acl, peer) = live([BEE]);
        acl.take_off(BEE);
        let answer = peer.switched_off(BEE);
        assert!(answer.changed);
        assert_eq!(reason(&answer), Some(GateReason::NotAdmitted));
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
