//! How fast a session takes its peer's messages (#28), and how often the
//! map's actor sends the peer sync messages (#472). Kill messages have a
//! pace of their own ([`kill_sharing`](crate::kill_sharing)).

use std::time::Duration;

use tokio::time::Instant;

/// Past a burst of [`MESSAGE_BURST`], a session takes one message from its
/// peer per this long, of whatever type: 20 a second. The next one waits,
/// and the transport's flow control holds the peer back.
pub const MESSAGE_INTERVAL: Duration = Duration::from_millis(50);
/// How many messages a session takes from its peer back to back before
/// [`MESSAGE_INTERVAL`] applies.
pub const MESSAGE_BURST: u32 = 100;

/// Past a burst of [`SYNC_BURST`], a peer is sent one sync message per this
/// long: 5 a second, which leaves room for the other types within what the
/// peer takes ([`MESSAGE_INTERVAL`]). What comes up in between goes together
/// in the next one.
pub const SYNC_INTERVAL: Duration = Duration::from_millis(200);
/// How many sync messages a peer is sent back to back before
/// [`SYNC_INTERVAL`] applies.
pub const SYNC_BURST: u32 = 5;

/// When the next message of one kind may go through a session: one per
/// `interval`, after a burst.
#[derive(Debug)]
pub(crate) struct Pace {
    interval: Duration,
    burst: u32,
    /// Each message moves this one interval on (never from before then).
    busy_until: Option<Instant>,
}

impl Pace {
    /// The pace at which a session takes its peer's messages.
    pub fn of_received() -> Self {
        Self::new(MESSAGE_INTERVAL, MESSAGE_BURST)
    }

    /// The pace at which a peer is sent sync messages.
    pub fn of_sync_sent() -> Self {
        Self::new(SYNC_INTERVAL, SYNC_BURST)
    }

    pub fn new(interval: Duration, burst: u32) -> Self {
        Self {
            interval,
            burst,
            busy_until: None,
        }
    }

    /// Counts a message that went through.
    pub fn count_one(&mut self) {
        let now = Instant::now();
        let busy_until = self.busy_until.map_or(now, |t| t.max(now));
        self.busy_until = Some(busy_until + self.interval);
    }

    /// Until when the next message has to wait, if it does.
    pub fn wait_until(&self) -> Option<Instant> {
        let now = Instant::now();
        // The next message must still fit in the burst.
        let ahead = self.interval * (self.burst - 1);
        let wait = self.busy_until?.saturating_duration_since(now + ahead);
        (!wait.is_zero()).then(|| now + wait)
    }
}

/// Sleeps until `at`, or for ever if it is `None`.
pub(crate) async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}
