//! zKillboard's kills (spec #382, ADR 0020) on a member with no UI: it
//! reads the feed when it is its turn, by the same rules as the app, and
//! drops kills as they get too old. Holding them and passing them on is
//! the runtime's, whether or not this member reads. It shows no kills,
//! warns about none and logs none.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use polarized_runtime::{Installation, KillReader};
use polarized_zkillboard::{Feed, ZkillboardConfig};

/// How often kills are checked for having got too old.
const AGE_TICK: Duration = Duration::from_secs(1);

/// Reads the feed at `zkillboard`, if there is one, for `installation`'s
/// maps, and drops the kills that are too old, until aborted.
pub(crate) async fn share(installation: Arc<Installation>, zkillboard: Option<ZkillboardConfig>) {
    let ageing = async {
        loop {
            installation.age_out_kills(SystemTime::now());
            tokio::time::sleep(AGE_TICK).await;
        }
    };
    // Beside it, as a request can take a while.
    let reading = async {
        let Some(config) = zkillboard else { return };
        let reader = KillReader::new(Feed::new(config));
        loop {
            reader.step(&installation, SystemTime::now()).await;
            tokio::time::sleep(reader.wait(SystemTime::now())).await;
        }
    };
    tokio::join!(ageing, reading);
}

#[cfg(test)]
mod tests {
    use polarized_runtime::{MapName, Member, MemoryNetwork};
    use polarized_zkillboard::fake::{FakeKill, FakeZkillboard};

    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    /// An installation with a map nobody else is in, so its feed is this
    /// installation's to read.
    async fn alone(dir: &tempfile::TempDir) -> (Arc<Installation>, Member) {
        let installation = Installation::open(dir.path(), MemoryNetwork::new().transport())
            .await
            .unwrap();
        let name = MapName::new("Chain".into()).unwrap();
        let map = installation.create_map(name).await.unwrap();
        (Arc::new(installation), map)
    }

    /// Publishes a kill that was recent when zKillboard got it, 2 hours
    /// ago, and isn't any more. So a reader takes it, and only time drops
    /// it. Gives its number.
    fn publish_one_too_old_by_now(zkillboard: &FakeZkillboard) -> u64 {
        let mut kill = FakeKill::new(1, 31_001_827, SystemTime::now() - 2 * HOUR);
        kill.killed_at = SystemTime::now() - 4 * HOUR;
        zkillboard.publish(kill)
    }

    fn held(map: &Member) -> usize {
        map.kills().borrow().iter().count()
    }

    async fn within_seconds(what: &str, check: impl Fn() -> bool) {
        tokio::time::timeout(Duration::from_secs(20), async {
            while !check() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
    }

    #[tokio::test]
    async fn kills_get_too_old_without_the_feed() {
        let dir = tempfile::tempdir().unwrap();
        let zkillboard = FakeZkillboard::start().await;
        let number = publish_one_too_old_by_now(&zkillboard);
        let (installation, map) = alone(&dir).await;
        // Any way of getting one that is about to be too old will do.
        let reader = KillReader::new(Feed::new(zkillboard.config()));
        let mut at = SystemTime::now();
        for _ in 0..100 {
            reader.step(&installation, at).await;
            at += Duration::from_millis(250);
        }
        assert_eq!(map.kills().borrow().number(), Some(number));
        assert_eq!(held(&map), 1);
        let requests = zkillboard.requests().len();

        let sharing = tokio::spawn(share(installation.clone(), None));
        within_seconds("the kill to go", || held(&map) == 0).await;

        assert_eq!(zkillboard.requests().len(), requests);
        sharing.abort();
    }

    #[tokio::test]
    async fn kills_get_too_old_while_the_feed_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let zkillboard = FakeZkillboard::start().await;
        let number = publish_one_too_old_by_now(&zkillboard);
        let (installation, map) = alone(&dir).await;

        let sharing = tokio::spawn(share(installation.clone(), Some(zkillboard.config())));
        within_seconds("the kill to be read", || {
            map.kills().borrow().number() == Some(number)
        })
        .await;
        within_seconds("the kill to go", || held(&map) == 0).await;

        sharing.abort();
    }
}
