//! The zKillboard feed against the fake server: what one reader asks for,
//! when, what it makes of the files, and how it says the reading is going.

use std::time::{Duration, SystemTime};

use polarized_core::{Kill, KillmailId, SystemId, Timestamp};
use polarized_esi::USER_AGENT;
use polarized_zkillboard::fake::{
    ALLIANCE, CORPORATION, FakeAnswer, FakeKill, FakeZkillboard, PILOT,
};
use polarized_zkillboard::{
    Failure, Feed, FeedState, KillFeed, Polled, ReadKill, Start, ZkillboardConfig,
};
use serde_json::json;

/// J150625, a C4.
const J150625: u32 = 31_001_827;

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);

/// 2026-12-24T12:00:00Z.
fn noon() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_113_600)
}

async fn feed() -> (FakeZkillboard, Feed) {
    let fake = FakeZkillboard::start().await;
    let feed = Feed::new(fake.config());
    (fake, feed)
}

/// Polls every `step` from `from` until `length` after it, and gives what
/// each poll that asked zKillboard for something did, and when.
async fn poll_for(
    feed: &Feed,
    from: SystemTime,
    length: Duration,
    step: Duration,
) -> Vec<(Duration, Polled)> {
    let mut seen = Vec::new();
    let mut after = Duration::ZERO;
    while after <= length {
        match feed.poll(from + after).await {
            Polled::NotDue => {}
            polled => seen.push((after, polled)),
        }
        after += step;
    }
    seen
}

/// The numbers of the files asked for, in order.
fn numbers(fake: &FakeZkillboard) -> Vec<u64> {
    fake.requests().iter().filter_map(|r| r.number()).collect()
}

#[tokio::test]
async fn a_file_is_read_as_a_kill_with_its_upload_time() {
    let (fake, feed) = feed().await;
    let at = noon();
    let mut published = FakeKill::new(138_006_538, J150625, at - 10 * SECOND);
    published.killed_at = at - 130 * SECOND;
    published.ship_type = 670;
    published.npc = Some(true);
    published.total_value = Some(406_987.95);
    let number = fake.publish(published);
    feed.start(Start::At(number));

    let polled = feed.poll(at).await;

    let expected = ReadKill {
        number,
        kill: Kill {
            id: KillmailId(138_006_538),
            system: SystemId(J150625),
            killed_at: Timestamp(1_798_113_470_000),
            ship_type: 670,
            npc_only: true,
            isk: Some(406_988),
        },
        uploaded_at: Timestamp(1_798_113_590_000),
    };
    assert_eq!(polled, Polled::Read(expected));

    let requests = fake.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].target, format!("/ephemeral/{number}.json"));
    assert_eq!(requests[0].user_agent.as_deref(), Some(USER_AGENT));

    // The file named them; nothing read from it does.
    let kept = format!("{polled:?}");
    for id in [PILOT, CORPORATION, ALLIANCE] {
        assert!(!kept.contains(&id.to_string()), "{kept}");
    }
}

/// Reads the one file `file` published as number 7.
async fn read(file: serde_json::Value) -> Polled {
    let (fake, feed) = feed().await;
    fake.answer_number(7, FakeAnswer::Body(file.to_string()));
    feed.start(Start::At(7));
    feed.poll(noon()).await
}

fn published() -> serde_json::Value {
    FakeKill::new(1, J150625, noon()).to_json(7)
}

#[tokio::test]
async fn a_missing_value_stays_missing_and_a_missing_npc_mark_is_not_npc_only() {
    let mut without_marks = published();
    without_marks["zkb"] = json!({});
    let mut null_marks = published();
    null_marks["zkb"] = json!({ "npc": null, "totalValue": null });
    let mut no_zkb = published();
    no_zkb.as_object_mut().unwrap().remove("zkb");

    for file in [without_marks, null_marks, no_zkb] {
        let Polled::Read(read) = read(file).await else {
            panic!("not read");
        };
        assert_eq!(read.kill.isk, None);
        assert!(!read.kill.npc_only);
    }
}

#[tokio::test]
async fn a_value_without_a_fraction_is_read_too() {
    let mut file = published();
    file["zkb"]["totalValue"] = json!(10000);

    let Polled::Read(read) = read(file).await else {
        panic!("not read");
    };
    assert_eq!(read.kill.isk, Some(10_000));
}

#[tokio::test]
async fn a_file_whose_kill_cant_be_used_is_skipped_and_reading_goes_on() {
    let mut no_time = published();
    no_time["esi"]["killmail_time"] = json!("yesterday");
    let mut no_system = published();
    no_system["esi"]["solar_system_id"] = json!(null);
    let mut no_ship = published();
    no_ship["esi"]["victim"] = json!({});
    let mut no_upload_time = published();
    no_upload_time
        .as_object_mut()
        .unwrap()
        .remove("uploaded_at");

    for file in [no_time, no_system, no_ship, no_upload_time] {
        let (fake, feed) = feed().await;
        fake.answer_number(7, FakeAnswer::Body(file.to_string()));
        feed.start(Start::At(7));

        assert_eq!(
            feed.poll(noon()).await,
            Polled::Skipped { number: 7 },
            "{file}"
        );
        feed.poll(noon() + SECOND).await;

        assert_eq!(numbers(&fake), [7, 8]);
    }
}

#[tokio::test]
async fn files_are_read_in_order_and_never_more_than_5_a_second() {
    let (fake, feed) = feed().await;
    let at = noon();
    for id in 0..30 {
        fake.publish(FakeKill::new(id, J150625, at));
    }
    feed.start(Start::At(1001));

    let seen = poll_for(&feed, at, 3 * SECOND, Duration::from_millis(10)).await;

    let read: Vec<u64> = seen
        .iter()
        .map(|(_, polled)| match polled {
            Polled::Read(read) => read.number,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(read, (1001..=1016).collect::<Vec<_>>());
    assert_eq!(numbers(&fake), read);
    for six in seen.windows(6) {
        assert!(six[5].0 - six[0].0 >= SECOND);
    }
}

#[tokio::test]
async fn due_says_when_the_next_file_may_be_asked_for() {
    let (fake, feed) = feed().await;
    let at = noon();
    fake.publish(FakeKill::new(1, J150625, at));
    fake.publish(FakeKill::new(2, J150625, at));
    assert_eq!(feed.due(), None, "it isn't reading");
    feed.start(Start::At(1001));
    assert!(feed.due().unwrap() <= at);

    feed.poll(at).await;
    let due = feed.due().unwrap();

    assert_eq!(due, at + Duration::from_millis(200));
    assert!(matches!(feed.poll(due).await, Polled::Read(_)));
}

#[tokio::test]
async fn a_number_with_no_file_yet_is_asked_for_again_after_6_seconds() {
    let (fake, feed) = feed().await;
    let at = noon();
    feed.start(Start::At(1001));

    assert_eq!(feed.poll(at).await, Polled::NoFile);
    assert_eq!(feed.poll(at + 6 * SECOND).await, Polled::NotDue);
    assert_eq!(feed.poll(at + 7 * SECOND).await, Polled::NoFile);
    fake.publish(FakeKill::new(1, J150625, at + 8 * SECOND));
    let polled = feed.poll(at + 14 * SECOND).await;

    assert!(matches!(polled, Polled::Read(_)), "{polled:?}");
    assert_eq!(numbers(&fake), [1001, 1001, 1001]);
    assert_eq!(feed.state(), FeedState::Reading);
}

#[tokio::test]
async fn up_to_2_seconds_are_added_to_the_wait_after_a_404_anew_each_time() {
    let fake = FakeZkillboard::start().await;
    let feed = Feed::new(ZkillboardConfig {
        no_file_spread: None,
        ..fake.config()
    });
    feed.start(Start::At(1001));

    let mut at = noon();
    let mut waits = Vec::new();
    for _ in 0..40 {
        assert_eq!(feed.poll(at).await, Polled::NoFile);
        let due = feed.due().unwrap();
        waits.push(due.duration_since(at).unwrap());
        at = due;
    }

    waits.sort();
    let (shortest, longest) = (waits[0], waits[39]);
    assert!(shortest >= 6 * SECOND, "{waits:?}");
    // And however long the request itself took.
    assert!(longest <= 8 * SECOND + fake.config().timeout, "{waits:?}");
    assert!(longest - shortest > SECOND, "{waits:?}");
}

/// Polls once with the fake set up by `set_up`, and checks that it failed
/// with `expected`.
async fn fails_with(set_up: impl FnOnce(&FakeZkillboard), expected: Failure) {
    let (fake, feed) = feed().await;
    set_up(&fake);
    feed.start(Start::At(1001));

    let polled = feed.poll(noon()).await;

    assert_eq!(polled, Polled::Failed(expected.clone()));
    let FeedState::Failing { failure, retry_at } = feed.state() else {
        panic!("{:?}", feed.state());
    };
    assert_eq!(failure, expected);
    assert_eq!(Some(retry_at), feed.due());
    assert!(retry_at >= noon() + 6 * SECOND);
}

#[tokio::test]
async fn a_failure_is_reported_with_when_it_tries_again() {
    fails_with(|fake| fake.answer(FakeAnswer::Hang), Failure::TimedOut).await;
    fails_with(
        |fake| fake.answer(FakeAnswer::Status(503)),
        Failure::Status(503),
    )
    .await;
    for junk in ["<html>Log in to the Wi-Fi</html>", "{}", "[]", ""] {
        fails_with(
            |fake| fake.answer(FakeAnswer::Body(junk.into())),
            Failure::Junk,
        )
        .await;
    }
    // Another number's file.
    let other = FakeKill::new(1, J150625, noon()).to_json(1002).to_string();
    fails_with(|fake| fake.answer(FakeAnswer::Body(other)), Failure::Junk).await;
}

#[tokio::test]
async fn the_wait_counts_from_the_answer_not_from_the_request() {
    let (fake, feed) = feed().await;
    fake.answer(FakeAnswer::Hang);
    feed.start(Start::At(1001));

    feed.poll(noon()).await;

    // The fake's requests time out after half a second.
    let wait = feed.due().unwrap().duration_since(noon()).unwrap();
    assert!(wait >= Duration::from_millis(6500), "{wait:?}");
}

#[tokio::test]
async fn a_server_that_cant_be_reached_is_a_failure() {
    let fake = FakeZkillboard::start().await;
    let mut config = fake.config();
    // Nothing listens on the discard port.
    config.base_url.set_port(Some(9)).unwrap();
    // Windows takes about 2 s to give up on a refused connection.
    config.timeout = Duration::from_secs(10);
    let feed = Feed::new(config);
    feed.start(Start::At(1001));

    assert_eq!(
        feed.poll(noon()).await,
        Polled::Failed(Failure::Unreachable)
    );
}

#[tokio::test]
async fn failures_in_a_row_back_off_from_6_seconds_to_a_minute() {
    let (fake, feed) = feed().await;
    fake.answer(FakeAnswer::Status(503));
    feed.start(Start::At(1001));

    let mut at = noon();
    let mut waits = Vec::new();
    for _ in 0..7 {
        assert!(matches!(feed.poll(at).await, Polled::Failed(_)));
        let due = feed.due().unwrap();
        waits.push(due.duration_since(at).unwrap().as_secs());
        at = due;
    }
    assert_eq!(waits, [6, 12, 24, 48, 60, 60, 60]);

    // One answer ends the row, and it goes on where it was.
    fake.recover();
    assert_eq!(feed.poll(at).await, Polled::NoFile);
    assert_eq!(feed.state(), FeedState::Reading);
    fake.answer(FakeAnswer::Status(503));
    at = feed.due().unwrap();
    feed.poll(at).await;
    let wait = feed.due().unwrap().duration_since(at).unwrap();
    assert_eq!(wait.as_secs(), 6);
    assert!(numbers(&fake).iter().all(|n| *n == 1001));
}

#[tokio::test]
async fn when_blocked_it_waits_as_long_as_zkillboard_says() {
    for status in [429, 403] {
        let (fake, feed) = feed().await;
        let at = noon();
        fake.answer(FakeAnswer::Blocked {
            status,
            retry_after: "600".into(),
        });
        feed.start(Start::At(1001));

        assert_eq!(
            feed.poll(at).await,
            Polled::Failed(Failure::Blocked(status))
        );
        let FeedState::Blocked { until, asked } = feed.state() else {
            panic!("{:?}", feed.state());
        };
        assert!(asked, "zKillboard named the wait");
        assert!(until >= at + 10 * MINUTE && until < at + 11 * MINUTE);

        fake.recover();
        // Not even a restart gets round it.
        feed.stop();
        feed.start(Start::At(1001));
        let seen = poll_for(&feed, at, 10 * MINUTE - SECOND, SECOND).await;
        assert_eq!(seen, []);
        assert_eq!(fake.requests().len(), 1);
        assert_eq!(feed.poll(until).await, Polled::NoFile);
    }
}

/// How many seconds a block with this `Retry-After` lasts, and whether
/// zKillboard asked for that. zKillboard's clock is 5 minutes ahead.
async fn blocked_for(answer: FakeAnswer) -> (u64, bool) {
    let (fake, feed) = feed().await;
    fake.set_clock(noon() + 5 * MINUTE);
    fake.answer(answer);
    feed.start(Start::At(1001));
    feed.poll(noon()).await;
    let FeedState::Blocked { until, asked } = feed.state() else {
        panic!("{:?}", feed.state());
    };
    (until.duration_since(noon()).unwrap().as_secs(), asked)
}

#[tokio::test]
async fn a_block_with_no_usable_retry_after_lasts_an_hour_of_polarizeds_own_choosing() {
    let hour = (3600, false);
    assert_eq!(blocked_for(FakeAnswer::Status(403)).await, hour);
    assert_eq!(blocked_for(FakeAnswer::Status(429)).await, hour);
    let retry_after = "soon".into();
    let status = 403;
    let unusable = FakeAnswer::Blocked {
        status,
        retry_after,
    };
    assert_eq!(blocked_for(unusable).await, hour);
}

#[tokio::test]
async fn a_block_can_last_until_a_date_and_never_ends_sooner_than_a_failure() {
    let until = |retry_after: String| {
        blocked_for(FakeAnswer::Blocked {
            status: 429,
            retry_after,
        })
    };
    // 10 minutes off by zKillboard's own clock.
    let date = httpdate::fmt_http_date(noon() + 15 * MINUTE);
    assert_eq!(until(date).await, (600, true));
    assert_eq!(until("0".into()).await, (6, true));
    // A nonsensical one doesn't bring it down.
    assert!(until(u64::MAX.to_string()).await.0 >= 24 * 3600);
}

#[tokio::test]
async fn a_clock_set_back_doesnt_hold_reading_up() {
    let (fake, feed) = feed().await;
    let at = noon();
    feed.start(Start::At(1001));
    feed.poll(at).await;

    let earlier = at - 5 * 60 * MINUTE;
    let seen = poll_for(&feed, earlier, 10 * SECOND, SECOND).await;

    assert_eq!(seen.len(), 1);
    assert!(seen[0].0 >= 6 * SECOND);
    assert_eq!(numbers(&fake), [1001, 1001]);
}

#[tokio::test]
async fn once_stopped_it_asks_for_nothing_until_started_again() {
    let (fake, feed) = feed().await;
    let at = noon();
    for id in 0..5 {
        fake.publish(FakeKill::new(id, J150625, at));
    }
    assert_eq!(feed.poll(at).await, Polled::NotDue);
    feed.start(Start::At(1001));
    feed.poll(at + SECOND).await;
    feed.stop();
    assert_eq!(feed.state(), FeedState::Stopped);
    assert_eq!(feed.poll(at + MINUTE).await, Polled::NotDue);
    feed.start(Start::At(1004));
    feed.poll(at + 2 * MINUTE).await;

    assert_eq!(numbers(&fake), [1001, 1004]);
}

#[tokio::test]
async fn an_answer_that_comes_after_reading_was_moved_is_dropped() {
    let (fake, feed) = feed().await;
    let at = noon();
    fake.answer(FakeAnswer::Hang);
    feed.start(Start::At(1001));

    let (polled, ()) = tokio::join!(feed.poll(at), async {
        while fake.requests().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        feed.start(Start::At(1005));
    });

    assert_eq!(polled, Polled::NotDue);
    fake.recover();
    feed.poll(at + MINUTE).await;
    assert_eq!(numbers(&fake), [1001, 1005]);
}

const HOUR: Duration = Duration::from_secs(3600);

/// Polls whenever a request is due, from `at` on, until one gives
/// something other than a step of the search. Gives that, and when.
async fn found(feed: &Feed, mut at: SystemTime) -> (SystemTime, Polled) {
    for _ in 0..100 {
        match feed.poll(at).await {
            Polled::NotDue | Polled::Searching => at = at.max(feed.due().expect("reading")),
            polled => return (at, polled),
        }
    }
    panic!("the search doesn't end");
}

fn pointer_reads(fake: &FakeZkillboard) -> usize {
    let requests = fake.requests();
    let pointer = |target: &str| target == "/ephemeral/sequence.json";
    requests.iter().filter(|r| pointer(&r.target)).count()
}

fn number_read(polled: &Polled) -> u64 {
    match polled {
        Polled::Read(read) => read.number,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn it_can_start_from_the_first_file_uploaded_in_the_last_3_hours() {
    let (fake, feed) = feed().await;
    let at = noon();
    for ago in [200, 181, 179, 60, 1] {
        fake.publish(FakeKill::new(ago, J150625, at - ago as u32 * MINUTE));
    }
    feed.start(Start::Recent);
    assert_eq!(feed.state(), FeedState::Starting);

    let (at, polled) = found(&feed, at).await;

    assert_eq!(number_read(&polled), 1003);
    let seen = poll_for(&feed, at + SECOND, 2 * SECOND, SECOND).await;
    let read: Vec<u64> = seen
        .iter()
        .take(2)
        .map(|(_, polled)| number_read(polled))
        .collect();
    assert_eq!(read, [1004, 1005]);
    assert_eq!(fake.requests()[0].target, "/ephemeral/sequence.json");
    assert_eq!(pointer_reads(&fake), 1);
}

#[tokio::test]
async fn the_3_hour_mark_is_found_among_thousands_of_files_in_a_handful_of_requests() {
    // How many seconds apart files come, by the hour: steady, and with a
    // busy evening and a quiet night.
    let steady = [7; 8];
    let uneven = [3, 40, 2, 9, 60, 4, 15, 5];
    for pace in [steady, uneven] {
        let (fake, feed) = feed().await;
        let at = noon();
        let mut ago = 8 * 3600;
        let mut first_recent = None;
        while ago > 0 {
            let number = fake.publish(FakeKill::new(ago, J150625, at - ago as u32 * SECOND));
            if ago < 3 * 3600 {
                first_recent.get_or_insert(number);
            }
            ago = ago.saturating_sub(pace[(ago as usize - 1) / 3600]);
        }
        feed.start(Start::Recent);

        let (_, polled) = found(&feed, at).await;

        assert_eq!(Some(number_read(&polled)), first_recent);
        let requests = fake.requests().len();
        assert!(requests <= 15, "{requests} requests");
    }
}

#[tokio::test]
async fn with_nothing_uploaded_in_3_hours_it_waits_for_the_next_file() {
    let (fake, feed) = feed().await;
    let at = noon();
    let number = fake.publish(FakeKill::new(1, J150625, at - 4 * HOUR));
    feed.start(Start::Recent);

    let (_, polled) = found(&feed, at).await;

    assert_eq!(polled, Polled::NoFile);
    assert_eq!(numbers(&fake), [number, number + 1]);
    assert_eq!(feed.state(), FeedState::Reading);
}

#[tokio::test]
async fn files_already_deleted_count_as_older_than_the_mark() {
    let (fake, feed) = feed().await;
    let at = noon();
    for ago in [100, 50, 1] {
        fake.publish(FakeKill::new(ago, J150625, at - ago as u32 * MINUTE));
    }
    fake.expire_below(1001);
    feed.start(Start::Recent);

    let (_, polled) = found(&feed, at).await;

    assert_eq!(number_read(&polled), 1001);
    // Each 404 holds the search up for 6 s.
    assert!(fake.requests().len() <= 15);
}

#[tokio::test]
async fn the_mark_goes_by_zkillboards_clock_not_this_computers() {
    for wrong in [noon() - 9 * HOUR, noon() + 9 * HOUR] {
        let (fake, feed) = feed().await;
        fake.set_clock(noon());
        for ago in [200, 170, 1] {
            fake.publish(FakeKill::new(ago, J150625, noon() - ago as u32 * MINUTE));
        }
        feed.start(Start::Recent);

        let (_, polled) = found(&feed, wrong).await;

        assert_eq!(number_read(&polled), 1002);
        let to_go = 170 * MINUTE;
        assert_eq!(feed.state(), FeedState::CatchingUp { to_go });
    }
}

#[tokio::test]
async fn a_search_goes_on_where_it_was_after_a_failure() {
    let (fake, feed) = feed().await;
    let at = noon();
    for ago in [200, 170, 1] {
        fake.publish(FakeKill::new(ago, J150625, at - ago as u32 * MINUTE));
    }
    feed.start(Start::Recent);
    assert_eq!(feed.poll(at).await, Polled::Searching);
    fake.answer(FakeAnswer::Status(503));
    let at = feed.due().unwrap();
    assert_eq!(feed.poll(at).await, Polled::Failed(Failure::Status(503)));
    fake.recover();

    let (_, polled) = found(&feed, feed.due().unwrap()).await;

    assert_eq!(number_read(&polled), 1002);
    assert_eq!(pointer_reads(&fake), 1);
}

#[tokio::test]
async fn a_pointer_that_cant_be_read_is_a_failure() {
    let (fake, feed) = feed().await;
    feed.start(Start::Recent);
    let mut at = noon();
    for (answer, expected) in [
        (FakeAnswer::Status(404), Failure::Status(404)),
        (FakeAnswer::Body("{}".into()), Failure::Junk),
    ] {
        fake.answer_pointer(answer);
        assert_eq!(feed.poll(at).await, Polled::Failed(expected));
        at = feed.due().unwrap();
    }
    assert!(numbers(&fake).is_empty());
}

#[tokio::test]
async fn it_says_how_far_behind_it_is_until_it_has_caught_up() {
    let (fake, feed) = feed().await;
    let at = noon();
    for ago in [100, 30, 1] {
        fake.publish(FakeKill::new(ago, J150625, at - ago as u32 * MINUTE));
    }
    feed.start(Start::At(1001));
    let mut states = Vec::new();
    for second in 0..3 {
        feed.poll(at + second * SECOND).await;
        states.push(feed.state());
    }

    assert_eq!(
        states,
        [
            FeedState::CatchingUp {
                to_go: 100 * MINUTE
            },
            FeedState::CatchingUp {
                to_go: 30 * MINUTE + SECOND
            },
            FeedState::Reading,
        ]
    );
    assert_eq!(pointer_reads(&fake), 0);
}

#[tokio::test]
async fn after_a_long_gap_it_skips_to_the_last_3_hours() {
    let (fake, feed) = feed().await;
    let asleep_at = noon();
    fake.publish(FakeKill::new(1, J150625, asleep_at));
    feed.start(Start::At(1001));
    feed.poll(asleep_at).await;
    feed.poll(asleep_at + SECOND).await;
    let before = fake.requests().len();
    assert_eq!(feed.state(), FeedState::Reading);
    // The computer sleeps for 2 days, in which the next files come and go.
    let awake_at = asleep_at + 48 * HOUR;
    for ago in [2000, 1000, 200, 170, 1] {
        fake.publish(FakeKill::new(ago, J150625, awake_at - ago as u32 * MINUTE));
    }

    assert_eq!(feed.poll(awake_at).await, Polled::Searching);
    assert_eq!(feed.state(), FeedState::Starting);
    let (_, polled) = found(&feed, awake_at).await;

    assert_eq!(number_read(&polled), 1005);
    assert_eq!(
        fake.requests()[before].target,
        "/ephemeral/sequence.json",
        "the number it was at may be gone"
    );
    let since: Vec<u64> = numbers(&fake).into_iter().skip(before).collect();
    assert!(since.iter().all(|n| *n > 1001), "{since:?}");
}

#[tokio::test]
async fn a_start_from_an_old_number_skips_to_the_last_3_hours() {
    let (fake, feed) = feed().await;
    let at = noon();
    for ago in [500, 400, 200, 170, 1] {
        fake.publish(FakeKill::new(ago, J150625, at - ago as u32 * MINUTE));
    }
    feed.start(Start::At(1001));
    assert_eq!(number_read(&feed.poll(at).await), 1001);

    let (_, polled) = found(&feed, feed.due().unwrap()).await;

    assert_eq!(number_read(&polled), 1004);
}

#[tokio::test]
async fn a_long_quiet_spell_is_no_reason_to_read_the_pointer_again() {
    let (fake, feed) = feed().await;
    feed.start(Start::At(1001));

    poll_for(&feed, noon(), 5 * HOUR, MINUTE).await;

    assert_eq!(pointer_reads(&fake), 0);
}

#[tokio::test]
async fn starting_after_a_number_checks_its_file_once_and_reads_on_from_there() {
    let (fake, feed) = feed().await;
    let at = noon();
    let heard = fake.publish(FakeKill::new(1, J150625, at - HOUR));
    let next = fake.publish(FakeKill::new(2, J150625, at - MINUTE));

    feed.start(Start::After(heard));
    assert_eq!(feed.poll(at).await, Polled::Searching);
    let Polled::Read(read) = feed.poll(at + SECOND).await else {
        panic!("{:?}", feed.state());
    };

    assert_eq!(read.number, next);
    assert_eq!(numbers(&fake), [heard, next]);
    assert_eq!(pointer_reads(&fake), 0);
}

#[tokio::test]
async fn starting_after_a_number_from_over_3_hours_ago_skips_to_the_last_3_hours() {
    let (fake, feed) = feed().await;
    let at = noon();
    let old = fake.publish(FakeKill::new(1, J150625, at - 5 * HOUR));
    fake.publish(FakeKill::new(2, J150625, at - 4 * HOUR));
    let recent = fake.publish(FakeKill::new(3, J150625, at - HOUR));

    feed.start(Start::After(old));
    let (_, polled) = found(&feed, at).await;

    assert!(matches!(polled, Polled::Read(read) if read.number == recent));
    assert_eq!(pointer_reads(&fake), 1);
}

#[tokio::test]
async fn a_number_with_no_file_is_reported_and_nothing_is_read_after_it() {
    for number in [5_000_000, u64::MAX] {
        let (fake, feed) = feed().await;
        let at = noon();

        feed.start(Start::After(number));
        assert_eq!(feed.poll(at).await, Polled::Missing { number });

        assert_eq!(feed.state(), FeedState::Stopped);
        assert_eq!(feed.poll(at + MINUTE).await, Polled::NotDue);
        assert_eq!(numbers(&fake), [number]);
        // It is a 404 like any other.
        feed.start(Start::At(1001));
        assert_eq!(feed.poll(at + 5 * SECOND).await, Polled::NotDue);
    }
}

#[tokio::test]
async fn a_failure_says_nothing_about_a_number_so_it_is_checked_again() {
    let (fake, feed) = feed().await;
    let at = noon();
    let heard = fake.publish(FakeKill::new(1, J150625, at));
    fake.answer(FakeAnswer::Blocked {
        status: 429,
        retry_after: "600".into(),
    });

    feed.start(Start::After(heard));
    assert_eq!(feed.poll(at).await, Polled::Failed(Failure::Blocked(429)));
    assert!(matches!(feed.state(), FeedState::Blocked { .. }));
    assert_eq!(feed.poll(at + 9 * MINUTE).await, Polled::NotDue);

    fake.recover();
    let later = at + 11 * MINUTE;
    assert_eq!(feed.poll(later).await, Polled::Searching);
    assert_eq!(numbers(&fake), [heard, heard]);
}

#[tokio::test]
async fn the_highest_number_there_can_be_is_no_trouble_if_it_has_a_file() {
    let (fake, feed) = feed().await;
    let at = noon();
    fake.publish_as(u64::MAX, FakeKill::new(1, J150625, at));

    feed.start(Start::After(u64::MAX));
    assert_eq!(feed.poll(at).await, Polled::Searching);
    let polled = feed.poll(at + SECOND).await;

    assert!(matches!(polled, Polled::Read(read) if read.number == u64::MAX));
}
