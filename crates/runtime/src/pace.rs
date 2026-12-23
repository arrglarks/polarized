//! How fast a session takes its peer's messages (#28).

use std::time::Duration;

use tokio::time::Instant;

/// Past a burst of [`MESSAGE_BURST`], a session takes one message from its
/// peer per this long, of whatever type: 20 a second. The next one waits,
/// and the transport's flow control holds the peer back.
pub const MESSAGE_INTERVAL: Duration = Duration::from_millis(50);
/// How many messages a session takes from its peer back to back before
/// [`MESSAGE_INTERVAL`] applies.
pub const MESSAGE_BURST: u32 = 100;

/// When one session may take its peer's next message.
#[derive(Debug, Default)]
pub(crate) struct Pace {
    /// Each message taken moves this one interval on (never from before
    /// then).
    busy_until: Option<Instant>,
}

impl Pace {
    /// A message was taken.
    pub fn took_one(&mut self) {
        let now = Instant::now();
        let busy_until = self.busy_until.map_or(now, |t| t.max(now));
        self.busy_until = Some(busy_until + MESSAGE_INTERVAL);
    }

    /// Until when the next message has to wait, if it does.
    pub fn wait_until(&self) -> Option<Instant> {
        let now = Instant::now();
        // The next message must still fit in the burst.
        let ahead = MESSAGE_INTERVAL * (MESSAGE_BURST - 1);
        let wait = self.busy_until?.saturating_duration_since(now + ahead);
        (!wait.is_zero()).then(|| now + wait)
    }
}
