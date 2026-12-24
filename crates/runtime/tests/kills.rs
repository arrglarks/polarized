//! Each map's recent kills (spec #382 §3): what the installation reads
//! from the feed, for which maps, and what a map holds of it. The feed is
//! scripted here; the real one is tested in `polarized-zkillboard`, and
//! both together in `polarized-app`.

mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::{Dirs, ScriptedFeed, timestamp};
use polarized_core::{Kill, KillmailId, MapName, SystemId};
use polarized_runtime::kill_feed::{FeedState, KillFeed, Start};
use polarized_runtime::{Installation, KillReader, MAX_KILLS, Member, Offline};

const J150625: SystemId = SystemId(31_001_827);
const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(3600);

/// 2026-12-24T12:00:00Z.
fn noon() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_798_113_600)
}

/// Kill `id` in J150625 at `killed_at`.
fn kill(id: u64, killed_at: SystemTime) -> Kill {
    Kill {
        id: KillmailId(id),
        system: J150625,
        killed_at: timestamp(killed_at),
        ship_type: 587,
        npc_only: false,
        isk: None,
    }
}

/// One offline installation with a reader of a scripted feed.
struct Reading {
    installation: Installation,
    feed: ScriptedFeed,
    reader: KillReader,
    _dirs: Dirs,
}

impl Reading {
    async fn new() -> Self {
        let dirs = Dirs::new();
        let installation = Installation::open(dirs.path("a"), Offline).await.unwrap();
        let feed = ScriptedFeed::default();
        Self {
            installation,
            reader: KillReader::new(feed.clone()),
            feed,
            _dirs: dirs,
        }
    }

    async fn map(&self, name: &str) -> Member {
        let name = MapName::new(name.into()).unwrap();
        self.installation.create_map(name).await.unwrap()
    }

    /// Reads everything published, as at `at`.
    async fn read_all(&self, at: SystemTime) {
        self.feed
            .read_all(&self.reader, &self.installation, at)
            .await;
    }
}

/// The IDs of the kills `member`'s map holds, newest first.
fn held(member: &Member) -> Vec<u64> {
    member.kills().borrow().iter().map(|k| k.id.0).collect()
}

#[tokio::test]
async fn a_kill_read_reaches_every_map_of_the_installation_and_those_to_come() {
    let reading = Reading::new().await;
    let first = reading.map("First").await;
    let second = reading.map("Second").await;
    reading.feed.publish(kill(1, noon() - 5 * MINUTE), noon());
    reading.feed.publish(kill(2, noon() - MINUTE), noon());

    reading.read_all(noon()).await;

    assert_eq!(held(&first), [2, 1]);
    assert_eq!(held(&second), [2, 1]);
    let later = reading.map("Later").await;
    assert_eq!(held(&later), [2, 1]);
    assert_eq!(reading.feed.starts(), [Start::Recent], "read once");
}

#[tokio::test]
async fn whether_a_kill_is_recent_goes_by_its_upload_time_not_the_clock_here() {
    let reading = Reading::new().await;
    let map = reading.map("Home").await;
    reading.feed.publish(kill(1, noon() - 3 * HOUR), noon());
    let too_old = noon() - 3 * HOUR - Duration::from_secs(1);
    reading.feed.publish(kill(2, too_old), noon());

    // The clock here is a day behind, then a day ahead.
    reading.read_all(noon() - 24 * HOUR).await;
    assert_eq!(held(&map), [1]);

    reading.feed.publish(kill(3, noon() - HOUR), noon());
    reading.read_all(noon() + 24 * HOUR).await;
    assert_eq!(held(&map), [3, 1]);
}

#[tokio::test]
async fn a_kill_published_again_counts_once_as_it_was_published_last() {
    let reading = Reading::new().await;
    let map = reading.map("Home").await;
    let first = kill(1, noon() - HOUR);
    let corrected = Kill {
        isk: Some(1_000_000),
        ..first
    };
    reading.feed.publish(first, noon());
    reading.feed.publish(first, noon());
    reading.read_all(noon()).await;
    assert_eq!(held(&map), [1]);

    reading.feed.publish(corrected, noon());
    reading.read_all(noon()).await;

    let kills: Vec<Kill> = map.kills().borrow().iter().copied().collect();
    assert_eq!(kills, [corrected]);
}

#[tokio::test]
async fn a_kill_goes_from_every_map_three_hours_after_its_own_time() {
    let reading = Reading::new().await;
    let map = reading.map("Home").await;
    // The first arrived two hours late.
    reading.feed.publish(kill(1, noon() - 2 * HOUR), noon());
    reading.feed.publish(kill(2, noon()), noon());
    reading.read_all(noon()).await;

    reading.installation.age_out_kills(noon() + HOUR);
    assert_eq!(held(&map), [2, 1]);

    let after = noon() + HOUR + Duration::from_secs(1);
    reading.installation.age_out_kills(after);
    assert_eq!(held(&map), [2]);
    let later = reading.map("Later").await;
    assert_eq!(held(&later), [2]);
}

#[tokio::test]
async fn a_map_holds_the_5000_newest_kills() {
    let reading = Reading::new().await;
    let map = reading.map("Home").await;
    // The newest is read first, and then ever older ones.
    let most = MAX_KILLS as u64;
    for id in 1..=most + 2 {
        let killed_at = noon() - Duration::from_secs(id);
        reading.feed.publish(kill(id, killed_at), noon());
    }
    reading.read_all(noon()).await;
    assert_eq!(held(&map), (1..=most).collect::<Vec<_>>());

    reading.feed.publish(kill(0, noon()), noon());
    reading.read_all(noon()).await;

    assert_eq!(held(&map), (0..most).collect::<Vec<_>>());
    assert_eq!(MAX_KILLS, 5000);
}

#[tokio::test]
async fn nothing_is_read_without_a_map_and_reading_goes_on_where_it_was() {
    let reading = Reading::new().await;
    reading.feed.publish(kill(1, noon()), noon());
    reading.reader.step(&reading.installation, noon()).await;
    assert_eq!(reading.feed.starts(), []);

    let map = reading.map("Home").await;
    reading.read_all(noon()).await;
    assert_eq!(reading.feed.starts(), [Start::Recent]);
    assert_eq!(held(&map), [1]);

    // Its only map is left.
    reading.installation.leave(map.map_id()).await.unwrap();
    reading.reader.step(&reading.installation, noon()).await;
    assert_eq!(reading.feed.state(), FeedState::Stopped);

    // Within 3 hours it goes on with the next number.
    let map = reading.map("Next").await;
    let soon = noon() + 2 * HOUR;
    reading.feed.publish(kill(2, soon), soon);
    reading.read_all(soon).await;
    assert_eq!(reading.feed.starts(), [Start::Recent, Start::At(2)]);
    assert_eq!(held(&map), [2, 1]);

    // After more than that, only the last 3 hours matter, and the next
    // number's file may be gone.
    reading.installation.leave(map.map_id()).await.unwrap();
    reading.reader.step(&reading.installation, soon).await;
    reading.map("Last").await;
    let much_later = soon + 3 * HOUR + Duration::from_secs(1);
    reading.reader.step(&reading.installation, much_later).await;
    assert_eq!(reading.feed.starts().last(), Some(&Start::Recent));
}
