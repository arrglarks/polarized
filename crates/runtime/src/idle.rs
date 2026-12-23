//! When a session gives up on a peer it hears nothing from (#28).

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, ReadBuf};
use tokio::time::Instant;

/// A session closes after this long without a byte from its peer: two
/// missed heartbeats plus 30 s, the same as
/// [`PRESENCE_STALE_AFTER`](crate::PRESENCE_STALE_AFTER). Time in
/// which the session isn't reading, to slow the peer down, doesn't count.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(150);

/// A peer's stream that remembers when bytes last arrived on it, whole
/// messages or not: a big one can take minutes over Tor, and hold up the
/// heartbeats behind it.
pub(crate) struct IdleReader<R> {
    inner: R,
    at: Instant,
}

impl<R> IdleReader<R> {
    /// The peer counts as heard from now.
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            at: Instant::now(),
        }
    }

    /// When the session closes if no more bytes arrive, having been reading
    /// since `reading_since`.
    pub fn idle_at(&self, reading_since: Instant) -> Instant {
        self.at.max(reading_since) + IDLE_TIMEOUT
    }
}

impl<R: AsyncRead + Unpin> IdleReader<R> {
    /// Drops whatever still arrives, until the session is to close: the
    /// peer has hung up, or has been silent for too long.
    pub async fn until_silent(&mut self, reading_since: Instant) {
        let mut dropped = vec![0; 8 * 1024];
        loop {
            let idle_at = self.idle_at(reading_since);
            match tokio::time::timeout_at(idle_at, self.read(&mut dropped)).await {
                Ok(Ok(1..)) => {}
                Ok(Ok(0) | Err(_)) | Err(_) => return,
            }
        }
    }
}

impl<R: AsyncRead + Unpin> AsyncRead for IdleReader<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let read = Pin::new(&mut self.inner).poll_read(cx, buf);
        if buf.filled().len() > before {
            self.at = Instant::now();
        }
        read
    }
}
