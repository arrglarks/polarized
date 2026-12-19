//! The EVE-Scout feed against the fake server: what one installation
//! fetches, when, what a good copy holds, and how fresh it is.

use std::time::{Duration, SystemTime};

use polarized_core::{HoleType, SigId, SystemId, Timestamp};
use polarized_esi::USER_AGENT;
use polarized_eve_scout::fake::{FakeAnswer, FakeEntry, FakeEveScout, THERA};
use polarized_eve_scout::{
    EntryId, Feed, Freshness, PEER_GRACE, POLL_INTERVAL, PollFailure, Polled,
};
use polarized_sde::Sde;
use serde_json::json;

/// J150625, a C4.
const J150625: u32 = 31_001_827;

fn now() -> SystemTime {
    // Whole seconds, as `Expires` carries.
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

fn millis(at: SystemTime) -> Timestamp {
    Timestamp(
        at.duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64,
    )
}

async fn feed() -> (FakeEveScout, Feed) {
    let fake = FakeEveScout::start().await;
    let feed = Feed::new(fake.config(), Sde::embedded());
    (fake, feed)
}

#[tokio::test]
async fn a_good_fetch_gives_a_copy_of_the_entries_generated_300_s_before_it_expires() {
    let (fake, feed) = feed().await;
    let at = now();
    let generated = at - Duration::from_secs(600);
    let listed = FakeEntry::new(80341, J150625, at);
    fake.list(std::slice::from_ref(&listed), generated);

    feed.poll(at).await;

    let copy = feed.latest().expect("a good copy");
    assert_eq!(copy.generated_at, millis(generated));
    assert_eq!(copy.entries.len(), 1);
    let entry = &copy.entries[0];
    assert_eq!(entry.id, EntryId(80341));
    assert_eq!(entry.hub, SystemId(THERA));
    assert_eq!(entry.hub_sig, SigId::parse("ABC-341").unwrap());
    assert_eq!(entry.far, SystemId(J150625));
    assert_eq!(entry.far_sig, SigId::parse("XYZ-341").unwrap());
    assert_eq!(entry.wh_type, HoleType::parse("E587").unwrap());
    assert!(entry.exits_outward);
    assert_eq!(entry.created_at, listed.created_at);
    assert_eq!(entry.updated_at, listed.updated_at);
    assert_eq!(entry.expires_at, listed.expires_at);
    // E587 lives 16 h in the static data.
    assert_eq!(entry.lifetime, Duration::from_secs(16 * 3600));
    assert_eq!(feed.freshness(), Freshness::Fresh { fetched_at: at });

    let requests = fake.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].target, "/v2/public/signatures");
    assert_eq!(requests[0].user_agent.as_deref(), Some(USER_AGENT));
}

#[tokio::test]
async fn the_feed_is_fetched_once_every_5_minutes_however_often_it_is_polled() {
    let (fake, feed) = feed().await;
    let start = now();
    fake.list(&[FakeEntry::new(1, J150625, start)], start);

    for second in 0..=(2 * POLL_INTERVAL.as_secs()) {
        feed.poll(start + Duration::from_secs(second)).await;
    }

    // At 0, 5 and 10 minutes.
    assert_eq!(fake.requests().len(), 3);
}

#[tokio::test]
async fn a_failed_poll_is_retried_only_on_the_next_tick() {
    let (fake, feed) = feed().await;
    let start = now();
    fake.answer(FakeAnswer::Status(503));

    feed.poll(start).await;
    feed.poll(start + Duration::from_secs(60)).await;
    feed.poll(start + POLL_INTERVAL).await;

    assert_eq!(fake.requests().len(), 2);
}

/// Polls once with the fake set up by `set_up`, and checks the poll failed
/// with `expected` and gave no copy.
async fn fails_with(set_up: impl FnOnce(&FakeEveScout), expected: PollFailure) {
    let (fake, feed) = feed().await;
    set_up(&fake);

    let polled = feed.poll(now()).await;

    assert_eq!(polled, Polled::Failed(expected.clone()));
    assert_eq!(feed.latest(), None);
    assert_eq!(
        feed.freshness(),
        Freshness::NotReached { failure: expected }
    );
}

#[tokio::test]
async fn a_timeout_is_a_failed_poll() {
    fails_with(|fake| fake.answer(FakeAnswer::Hang), PollFailure::TimedOut).await;
}

#[tokio::test]
async fn a_server_that_cant_be_reached_is_a_failed_poll() {
    let fake = FakeEveScout::start().await;
    let mut config = fake.config();
    // Nothing listens on the discard port.
    config.base_url.set_port(Some(9)).unwrap();
    // Windows retries a refused connection for about 2 s before giving up,
    // so the fake's short timeout would fire first and report `TimedOut`.
    // Wait well past that, as the real feed's 30 s does.
    config.timeout = Duration::from_secs(10);
    let feed = Feed::new(config, Sde::embedded());

    let polled = feed.poll(now()).await;

    assert_eq!(polled, Polled::Failed(PollFailure::Unreachable));
    assert_eq!(feed.latest(), None);
}

#[tokio::test]
async fn a_non_2xx_status_is_a_failed_poll() {
    fails_with(
        |fake| fake.answer(FakeAnswer::Status(503)),
        PollFailure::Status(503),
    )
    .await;
}

#[tokio::test]
async fn a_body_that_isnt_the_entry_list_is_a_failed_poll() {
    fails_with(
        |fake| {
            fake.answer(FakeAnswer::Body {
                body: "<html>maintenance</html>".into(),
                expires: Some(now()),
            })
        },
        PollFailure::Junk,
    )
    .await;
    fails_with(
        |fake| fake.list_json(&json!({"entries": []}), Some(now())),
        PollFailure::Junk,
    )
    .await;
}

#[tokio::test]
async fn a_list_without_expires_is_a_failed_poll() {
    let entry = FakeEntry::new(1, J150625, now()).to_json();
    fails_with(
        |fake| fake.list_json(&json!([entry]), None),
        PollFailure::Junk,
    )
    .await;
}

#[tokio::test]
async fn an_empty_list_is_a_failed_poll() {
    fails_with(|fake| fake.list(&[], now()), PollFailure::Empty).await;
}

#[tokio::test]
async fn a_failed_poll_keeps_the_last_good_copy() {
    let (fake, feed) = feed().await;
    let start = now();
    fake.list(&[FakeEntry::new(1, J150625, start)], start);
    feed.poll(start).await;
    let good = feed.latest().unwrap();

    fake.list(&[], start);
    feed.poll(start + POLL_INTERVAL).await;

    assert_eq!(feed.latest(), Some(good));
}

#[tokio::test]
async fn malformed_and_expired_entries_are_dropped_and_valid_ones_kept() {
    let (fake, feed) = feed().await;
    let at = now();
    let mut listed = vec![
        FakeEntry::new(1, J150625, at),
        FakeEntry {
            wh_type: "K162".into(),
            ..FakeEntry::new(2, J150625, at)
        },
        FakeEntry {
            wh_type: "Q999".into(),
            ..FakeEntry::new(3, J150625, at)
        },
        // Not a system.
        FakeEntry::new(4, 12_345, at),
        // Abyssal deadspace.
        FakeEntry::new(5, 32_000_001, at),
        // Thera on both sides.
        FakeEntry::new(6, THERA, at),
        FakeEntry {
            in_signature: "XYZ-12".into(),
            ..FakeEntry::new(7, J150625, at)
        },
        FakeEntry {
            out_signature: "".into(),
            ..FakeEntry::new(8, J150625, at)
        },
        FakeEntry {
            id: "eighty".into(),
            ..FakeEntry::new(9, J150625, at)
        },
    ];
    listed.push(FakeEntry {
        expires_at: millis(at - Duration::from_secs(1)),
        ..FakeEntry::new(10, J150625, at)
    });
    let mut body: Vec<_> = listed.iter().map(FakeEntry::to_json).collect();
    // A field missing altogether.
    let mut no_far_system = FakeEntry::new(11, J150625, at).to_json();
    no_far_system
        .as_object_mut()
        .unwrap()
        .remove("in_system_id");
    body.push(no_far_system);
    fake.list_json(&json!(body), Some(at + Duration::from_secs(300)));

    feed.poll(at).await;

    let copy = feed.latest().expect("a good copy");
    let ids: Vec<_> = copy.entries.iter().map(|e| e.id).collect();
    assert_eq!(ids, [EntryId(1)]);
}

#[tokio::test]
async fn ids_are_numbers_whether_sent_as_strings_or_numbers() {
    let (fake, feed) = feed().await;
    let at = now();
    let mut as_number = FakeEntry::new(9, J150625, at).to_json();
    as_number["id"] = json!(100);
    let as_string = FakeEntry::new(80341, J150625, at).to_json();
    fake.list_json(&json!([as_number, as_string]), Some(at));

    feed.poll(at).await;

    let ids: Vec<_> = feed
        .latest()
        .unwrap()
        .entries
        .iter()
        .map(|e| e.id)
        .collect();
    assert_eq!(ids, [EntryId(100), EntryId(80341)]);
    // Numerically, not as text.
    assert!(EntryId(100) < EntryId(80341));
}

#[tokio::test]
async fn freshness_turns_stale_after_2_missed_polls_and_recovers_on_a_good_fetch() {
    let (fake, feed) = feed().await;
    let start = now();
    assert_eq!(feed.freshness(), Freshness::Checking);

    fake.list(&[FakeEntry::new(1, J150625, start)], start);
    feed.poll(start).await;
    assert_eq!(feed.freshness(), Freshness::Fresh { fetched_at: start });

    fake.answer(FakeAnswer::Hang);
    feed.poll(start + POLL_INTERVAL).await;
    // One missed poll is still fresh.
    assert_eq!(feed.freshness(), Freshness::Fresh { fetched_at: start });

    fake.answer(FakeAnswer::Status(500));
    feed.poll(start + 2 * POLL_INTERVAL).await;
    assert_eq!(
        feed.freshness(),
        Freshness::Stale {
            fetched_at: start,
            failure: PollFailure::Status(500),
        }
    );

    let later = start + 3 * POLL_INTERVAL;
    fake.list(&[FakeEntry::new(1, J150625, later)], later);
    feed.poll(later).await;
    assert_eq!(feed.freshness(), Freshness::Fresh { fetched_at: later });
}

#[tokio::test]
async fn a_good_fetch_after_a_failed_first_one_is_fresh() {
    let (fake, feed) = feed().await;
    let start = now();
    // The fake starts with an empty list.
    feed.poll(start).await;
    assert_eq!(
        feed.freshness(),
        Freshness::NotReached {
            failure: PollFailure::Empty
        }
    );

    let later = start + POLL_INTERVAL;
    fake.list(&[FakeEntry::new(1, J150625, later)], later);
    feed.poll(later).await;

    assert_eq!(feed.freshness(), Freshness::Fresh { fetched_at: later });
}

#[tokio::test]
async fn no_fetch_while_another_member_fetched_within_the_interval_and_grace() {
    let (fake, feed) = feed().await;
    let start = now();
    fake.list(&[FakeEntry::new(1, J150625, start)], start);
    let peer = start - Duration::from_secs(60);
    feed.peers_fetched(Some(peer));

    for second in 0..(POLL_INTERVAL + PEER_GRACE - Duration::from_secs(60)).as_secs() {
        assert_eq!(
            feed.poll(start + Duration::from_secs(second)).await,
            Polled::NotDue
        );
    }
    assert!(fake.requests().is_empty());
    // The peer's fetch is as good as our own for the Network menu.
    assert_eq!(feed.freshness(), Freshness::Fresh { fetched_at: peer });

    // The member stopped fetching: this installation takes over.
    let due = peer + POLL_INTERVAL + PEER_GRACE;
    assert!(matches!(feed.poll(due).await, Polled::Fetched(_)));
    assert_eq!(fake.requests().len(), 1);
    assert_eq!(feed.freshness(), Freshness::Fresh { fetched_at: due });
}

#[tokio::test]
async fn a_fetch_older_than_our_own_holds_nothing_back() {
    let (fake, feed) = feed().await;
    let start = now();
    fake.list(&[FakeEntry::new(1, J150625, start)], start);
    feed.poll(start).await;
    // Our own fetch, as the map notes it, or an older one by another member.
    feed.peers_fetched(Some(start));

    feed.poll(start + POLL_INTERVAL).await;

    assert_eq!(fake.requests().len(), 2);
}

#[tokio::test]
async fn while_one_map_notes_no_fetch_this_installation_fetches() {
    let (fake, feed) = feed().await;
    let start = now();
    fake.list(&[FakeEntry::new(1, J150625, start)], start);
    feed.peers_fetched(None);

    feed.poll(start).await;

    assert_eq!(fake.requests().len(), 1);
}

#[tokio::test]
async fn a_newer_fetch_by_another_member_defers_our_next_one() {
    let (fake, feed) = feed().await;
    let start = now();
    fake.list(&[FakeEntry::new(1, J150625, start)], start);
    feed.poll(start).await;
    let peer = start + Duration::from_secs(10);
    feed.peers_fetched(Some(peer));

    feed.poll(start + POLL_INTERVAL).await;
    assert_eq!(fake.requests().len(), 1);

    feed.poll(peer + POLL_INTERVAL + PEER_GRACE).await;
    assert_eq!(fake.requests().len(), 2);
}

#[tokio::test]
async fn misses_before_another_members_fetch_dont_make_it_stale() {
    let (fake, feed) = feed().await;
    let start = now();
    fake.answer(FakeAnswer::Status(500));
    feed.poll(start).await;
    feed.poll(start + POLL_INTERVAL).await;
    assert_eq!(
        feed.freshness(),
        Freshness::NotReached {
            failure: PollFailure::Status(500)
        }
    );

    let peer = start + POLL_INTERVAL + Duration::from_secs(30);
    feed.peers_fetched(Some(peer));
    assert_eq!(feed.freshness(), Freshness::Fresh { fetched_at: peer });

    // That member stops; ours fail again: one miss since its fetch is still
    // fresh, two are stale.
    let mut at = peer + POLL_INTERVAL + PEER_GRACE;
    feed.poll(at).await;
    assert_eq!(feed.freshness(), Freshness::Fresh { fetched_at: peer });
    at += POLL_INTERVAL;
    feed.poll(at).await;
    assert_eq!(
        feed.freshness(),
        Freshness::Stale {
            fetched_at: peer,
            failure: PollFailure::Status(500),
        }
    );
}
