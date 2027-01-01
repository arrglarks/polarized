//! When to dial with which isolation token, apart from Arti so that tests
//! can do without Tor.

use std::collections::HashMap;
use std::io;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use arti_client::IsolationToken;
use futures::future::select_ok;
use polarized_core::MapId;
use tokio::time::{Instant, timeout, timeout_at};

use crate::lock;

/// How long a dial's first attempt has to itself. Most take 1 to 4 s, and
/// of 192 timed ones 13 took over 20 s (#788).
const SECOND_ATTEMPT_AFTER: Duration = Duration::from_secs(20);

/// How long a dial may take in all. Arti can wait over 8 minutes for a
/// service that has given up, and the redial schedule doesn't start before
/// the dial ends. Second attempts took up to 63 s when they worked (#788).
const DIAL_LIMIT: Duration = Duration::from_secs(90);

/// Keeps each map's isolation token and dials with it. Maps never share one.
///
/// Arti connects in a task of its own, which goes on after the dial is
/// dropped, and a new dial to the same service with the same token joins it.
/// So the only way past a stuck attempt is another token.
#[derive(Default)]
pub(crate) struct Dialer {
    /// A dial holds on to its map's token and replaces it there. Once the
    /// map is forgotten, that no longer reaches the token of a later dial.
    tokens: Mutex<HashMap<MapId, Arc<Mutex<IsolationToken>>>>,
}

impl Dialer {
    /// Dials for `map`; `attempt` makes one attempt with the given token.
    ///
    /// If the first attempt is slow, a second one with a new token races it,
    /// and the first to connect wins. The first goes on because it is
    /// sometimes the faster one after all. Fails with
    /// [`io::ErrorKind::TimedOut`] after [`DIAL_LIMIT`].
    pub(crate) async fn dial<S, A>(
        &self,
        map: MapId,
        attempt: impl Fn(IsolationToken) -> A,
    ) -> io::Result<S>
    where
        A: Future<Output = io::Result<S>>,
    {
        let maps_token = self.token_of(map);
        let token = *lock(&maps_token);
        let deadline = Instant::now() + DIAL_LIMIT;
        let mut first = pin!(attempt(token));
        if let Ok(ended) = timeout(SECOND_ATTEMPT_AFTER, &mut first).await {
            return ended;
        }
        let new_token = IsolationToken::new();
        *lock(&maps_token) = new_token;
        let second = pin!(attempt(new_token));
        match timeout_at(deadline, select_ok([first, second])).await {
            Ok(ended) => ended.map(|(stream, _)| stream),
            Err(_) => {
                // The next dial would join the second attempt, unless another
                // dial has replaced the token since.
                let mut current = lock(&maps_token);
                if *current == new_token {
                    *current = IsolationToken::new();
                }
                Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the onion service took too long to answer",
                ))
            }
        }
    }

    /// The map's token, a new one if it has none.
    fn token_of(&self, map: MapId) -> Arc<Mutex<IsolationToken>> {
        lock(&self.tokens)
            .entry(map)
            .or_insert_with(|| Arc::new(Mutex::new(IsolationToken::new())))
            .clone()
    }

    /// Drops the map's token. A dial under way doesn't bring it back.
    pub(crate) fn forget(&self, map: MapId) {
        lock(&self.tokens).remove(&map);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::pending;
    use tokio::time::sleep;

    const MAP: MapId = MapId([1; 16]);
    const OTHER_MAP: MapId = MapId([2; 16]);

    /// How an attempt goes, and how many seconds after it started.
    #[derive(Clone, Copy)]
    enum Goes {
        Connects(u64),
        Fails(u64),
        Stuck,
    }
    use Goes::*;

    /// What a dial came to.
    #[derive(Debug)]
    struct Dialed {
        /// Which attempt connected, counted from 1, or how the dial failed.
        result: Result<usize, io::ErrorKind>,
        /// How many seconds it took.
        took: u64,
        /// The attempts' tokens, in the order the attempts started.
        tokens: Vec<IsolationToken>,
    }

    /// Dials for `map`. The attempts go as in `script`; there must be no more.
    async fn dial(dialer: &Dialer, map: MapId, script: &[Goes]) -> Dialed {
        let started = Instant::now();
        let tokens = Mutex::new(Vec::new());
        let attempt = |token| {
            lock(&tokens).push(token);
            let number = lock(&tokens).len();
            let goes = script[number - 1];
            async move {
                match goes {
                    Connects(after) => {
                        sleep(Duration::from_secs(after)).await;
                        Ok(number)
                    }
                    Fails(after) => {
                        sleep(Duration::from_secs(after)).await;
                        Err(io::ErrorKind::ConnectionRefused.into())
                    }
                    Stuck => pending().await,
                }
            }
        };
        let result = timeout(Duration::from_secs(600), dialer.dial(map, attempt))
            .await
            .expect("the dial never ended");
        Dialed {
            result: result.map_err(|e| e.kind()),
            took: started.elapsed().as_secs(),
            tokens: tokens.into_inner().unwrap(),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_attempt_that_connects_soon_is_the_only_one() {
        let dialed = dial(&Dialer::default(), MAP, &[Connects(19)]).await;

        assert_eq!(dialed.result, Ok(1));
        assert_eq!(dialed.took, 19);
    }

    #[tokio::test(start_paused = true)]
    async fn an_attempt_that_fails_soon_is_the_only_one() {
        let dialed = dial(&Dialer::default(), MAP, &[Fails(19)]).await;

        assert_eq!(dialed.result, Err(io::ErrorKind::ConnectionRefused));
        assert_eq!(dialed.took, 19);
    }

    #[tokio::test(start_paused = true)]
    async fn each_map_keeps_a_token_of_its_own() {
        let dialer = Dialer::default();

        let first = dial(&dialer, MAP, &[Connects(1)]).await;
        let other = dial(&dialer, OTHER_MAP, &[Connects(1)]).await;
        let again = dial(&dialer, MAP, &[Connects(1)]).await;

        assert_eq!(again.tokens, first.tokens);
        assert_ne!(other.tokens, first.tokens);
    }

    #[tokio::test(start_paused = true)]
    async fn a_stuck_attempt_is_raced_by_one_with_a_new_token() {
        let dialed = dial(&Dialer::default(), MAP, &[Stuck, Connects(2)]).await;

        assert_eq!(dialed.result, Ok(2));
        assert_eq!(dialed.took, 22);
        assert_ne!(dialed.tokens[0], dialed.tokens[1]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_first_attempt_still_wins_if_it_connects_first() {
        let dialed = dial(&Dialer::default(), MAP, &[Connects(25), Connects(10)]).await;

        assert_eq!(dialed.result, Ok(1));
        assert_eq!(dialed.took, 25);
    }

    #[tokio::test(start_paused = true)]
    async fn if_one_of_two_attempts_fails_the_other_goes_on() {
        let dialer = Dialer::default();

        let first_fails = dial(&dialer, MAP, &[Fails(25), Connects(10)]).await;
        let second_fails = dial(&dialer, MAP, &[Connects(40), Fails(10)]).await;

        assert_eq!((first_fails.result, first_fails.took), (Ok(2), 30));
        assert_eq!((second_fails.result, second_fails.took), (Ok(1), 40));
    }

    #[tokio::test(start_paused = true)]
    async fn a_dial_fails_once_both_attempts_have() {
        let dialed = dial(&Dialer::default(), MAP, &[Fails(40), Fails(10)]).await;

        assert_eq!(dialed.result, Err(io::ErrorKind::ConnectionRefused));
        assert_eq!(dialed.took, 40);
    }

    #[tokio::test(start_paused = true)]
    async fn a_dial_with_two_stuck_attempts_times_out() {
        let dialed = dial(&Dialer::default(), MAP, &[Stuck, Stuck]).await;

        assert_eq!(dialed.result, Err(io::ErrorKind::TimedOut));
        assert_eq!(dialed.took, 90);
    }

    #[tokio::test(start_paused = true)]
    async fn later_dials_for_the_map_use_the_second_attempts_token() {
        let dialer = Dialer::default();
        let other_before = dial(&dialer, OTHER_MAP, &[Connects(1)]).await;

        let slow = dial(&dialer, MAP, &[Stuck, Connects(2)]).await;
        let later = dial(&dialer, MAP, &[Connects(1)]).await;
        let other_after = dial(&dialer, OTHER_MAP, &[Connects(1)]).await;

        assert_eq!(later.tokens, [slow.tokens[1]]);
        assert_eq!(other_after.tokens, other_before.tokens);
    }

    #[tokio::test(start_paused = true)]
    async fn a_dial_during_the_second_attempt_uses_its_token() {
        let dialer = Dialer::default();

        let (slow, meanwhile) = tokio::join!(dial(&dialer, MAP, &[Stuck, Connects(20)]), async {
            sleep(Duration::from_secs(30)).await;
            dial(&dialer, MAP, &[Connects(1)]).await
        });

        assert_eq!(meanwhile.tokens, [slow.tokens[1]]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_dial_after_one_that_timed_out_joins_neither_of_its_attempts() {
        let dialer = Dialer::default();

        let timed_out = dial(&dialer, MAP, &[Stuck, Stuck]).await;
        let next = dial(&dialer, MAP, &[Connects(1)]).await;

        assert_eq!(timed_out.tokens.len(), 2);
        assert!(!timed_out.tokens.contains(&next.tokens[0]));
    }

    /// The other dial's second attempt may have begun later, and be fine.
    #[tokio::test(start_paused = true)]
    async fn a_dial_that_times_out_leaves_another_dials_new_token() {
        let dialer = Dialer::default();

        let (_timed_out, other) = tokio::join!(dial(&dialer, MAP, &[Stuck, Stuck]), async {
            sleep(Duration::from_secs(10)).await;
            dial(&dialer, MAP, &[Stuck, Connects(2)]).await
        });
        let next = dial(&dialer, MAP, &[Connects(1)]).await;

        assert_eq!(next.tokens, [other.tokens[1]]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_dial_doesnt_bring_back_the_token_of_a_forgotten_map() {
        for script in [[Stuck, Connects(2)], [Stuck, Stuck]] {
            let dialer = Dialer::default();

            let (under_way, rejoined) = tokio::join!(dial(&dialer, MAP, &script), async {
                sleep(Duration::from_secs(5)).await;
                dialer.forget(MAP);
                dial(&dialer, MAP, &[Connects(1)]).await
            });
            let next = dial(&dialer, MAP, &[Connects(1)]).await;

            assert!(!under_way.tokens.contains(&rejoined.tokens[0]));
            assert_eq!(next.tokens, rejoined.tokens);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_map_forgotten_during_a_dial_has_no_token_afterwards() {
        for script in [[Stuck, Connects(2)], [Stuck, Stuck]] {
            let dialer = Dialer::default();

            let (under_way, ()) = tokio::join!(dial(&dialer, MAP, &script), async {
                sleep(Duration::from_secs(5)).await;
                dialer.forget(MAP);
            });
            let next = dial(&dialer, MAP, &[Connects(1)]).await;

            assert!(!under_way.tokens.contains(&next.tokens[0]));
        }
    }
}
