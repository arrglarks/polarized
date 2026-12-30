//! A test transport: the in-memory transport, with control over the
//! connections an installation dials.

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use polarized_core::MapId;
use polarized_runtime::{
    BoxFuture, BoxedStream, Listener, MemoryNetwork, MemoryTransport, OnionAddr, Transport,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream, ReadBuf};
use tokio::sync::{Barrier, mpsc};
use tokio::task::JoinHandle;
use tokio::time::Instant;

/// One installation's transport on a [`MemoryNetwork`]. Clones share their
/// controls, so a test keeps one and gives the installation another.
#[derive(Clone)]
pub struct TestTransport {
    inner: MemoryTransport,
    ctl: Arc<Ctl>,
}

#[derive(Default)]
struct Ctl {
    /// Refuse every dial.
    blocked: AtomicBool,
    /// No dial ever finishes.
    held: AtomicBool,
    /// The next dial waits here first, so two installations can dial each
    /// other at the same moment.
    gate: Mutex<Option<Arc<Barrier>>>,
    /// The next service waits here before it comes up.
    listen_gate: Mutex<Option<Arc<Barrier>>>,
    /// One task per dialed connection, relaying it; aborting one cuts it.
    relays: Mutex<Vec<JoinHandle<()>>>,
    /// Bytes this installation wrote on connections it dialed.
    sent: Arc<AtomicU64>,
    /// Dials tried, including those that failed.
    dials: AtomicU64,
    /// Whom each of them was to, and when.
    dialed: Mutex<Vec<(OnionAddr, Instant)>>,
    /// Writes on connections it dialed never finish.
    stalled: Arc<AtomicBool>,
    /// Reads on connections it dialed never finish.
    reads_stalled: Arc<AtomicBool>,
    /// How long bytes take on connections it dials.
    latency_ms: AtomicU64,
    /// Each direction of each connection it dialed.
    frames: Mutex<Vec<FrameTimes>>,
}

impl TestTransport {
    pub fn new(network: &MemoryNetwork) -> Self {
        Self {
            inner: network.transport(),
            ctl: Arc::default(),
        }
    }

    /// Cuts every connection this installation dialed, as if the network
    /// dropped them. Both ends see the stream close.
    pub fn cut(&self) {
        for relay in self.ctl.relays.lock().unwrap().drain(..) {
            relay.abort();
        }
    }

    /// While blocked, every dial fails as if the peer were unreachable.
    pub fn set_blocked(&self, blocked: bool) {
        self.ctl.blocked.store(blocked, Ordering::SeqCst);
    }

    /// From now on, no dial finishes, as over Tor to a service that is slow
    /// to answer.
    pub fn hold_dials(&self) {
        self.ctl.held.store(true, Ordering::SeqCst);
    }

    /// From now on, writes on connections this installation dialed never
    /// finish, as if the peer had stopped reading. Reads still work.
    pub fn stall_writes(&self) {
        self.ctl.stalled.store(true, Ordering::SeqCst);
    }

    /// From now on, reads on connections this installation dialed never
    /// finish, not even once the connection is cut.
    pub fn stall_reads(&self) {
        self.ctl.reads_stalled.store(true, Ordering::SeqCst);
    }

    /// Makes the next dial wait at `barrier` before connecting.
    pub fn gate_next_dial(&self, barrier: Arc<Barrier>) {
        *self.ctl.gate.lock().unwrap() = Some(barrier);
    }

    /// Makes the next onion service wait at `barrier` before it comes up.
    pub fn gate_next_listen(&self, barrier: Arc<Barrier>) {
        *self.ctl.listen_gate.lock().unwrap() = Some(barrier);
    }

    /// How many connections this installation dialed are still open.
    pub fn open_dialed(&self) -> usize {
        let mut relays = self.ctl.relays.lock().unwrap();
        relays.retain(|r| !r.is_finished());
        relays.len()
    }

    /// How many dials this installation has tried, including those that
    /// failed.
    pub fn dials(&self) -> u64 {
        self.ctl.dials.load(Ordering::SeqCst)
    }

    /// Whom this installation has dialed and when, in order, also in vain.
    pub fn dialed(&self) -> Vec<(OnionAddr, Instant)> {
        self.ctl.dialed.lock().unwrap().clone()
    }

    /// How many of its [`dials`](Self::dials) were to `addr`.
    pub fn dials_to(&self, addr: &OnionAddr) -> usize {
        let dialed = self.ctl.dialed.lock().unwrap();
        dialed.iter().filter(|(to, _)| to == addr).count()
    }

    /// From now on, bytes on connections this installation dials take
    /// `latency` to arrive, either way.
    pub fn set_latency(&self, latency: Duration) {
        let ms = latency.as_millis().try_into().unwrap();
        self.ctl.latency_ms.store(ms, Ordering::SeqCst);
    }

    /// When each frame was sent on the connections this installation
    /// dialed, the handshakes' included: one list per connection and
    /// direction.
    pub fn frames(&self) -> Vec<Vec<Instant>> {
        let frames = self.ctl.frames.lock().unwrap();
        frames.iter().map(|f| f.lock().unwrap().clone()).collect()
    }

    /// Bytes written on connections this installation dialed.
    pub fn bytes_sent(&self) -> u64 {
        self.ctl.sent.load(Ordering::SeqCst)
    }
}

impl Transport for TestTransport {
    fn listen<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<Listener>> {
        Box::pin(async move {
            let gate = self.ctl.listen_gate.lock().unwrap().take();
            if let Some(gate) = gate {
                gate.wait().await;
            }
            self.inner.listen(map, nickname).await
        })
    }

    fn dial<'a>(&'a self, map: MapId, to: &'a OnionAddr) -> BoxFuture<'a, io::Result<BoxedStream>> {
        Box::pin(async move {
            self.ctl.dials.fetch_add(1, Ordering::SeqCst);
            let dial = (to.clone(), Instant::now());
            self.ctl.dialed.lock().unwrap().push(dial);
            if self.ctl.blocked.load(Ordering::SeqCst) {
                return Err(io::ErrorKind::ConnectionRefused.into());
            }
            if self.ctl.held.load(Ordering::SeqCst) {
                std::future::pending::<()>().await;
            }
            let gate = self.ctl.gate.lock().unwrap().take();
            if let Some(gate) = gate {
                gate.wait().await;
            }
            let real = self.inner.dial(map, to).await?;
            let (ours, relay_end) = tokio::io::duplex(64 * 1024);
            let latency = Duration::from_millis(self.ctl.latency_ms.load(Ordering::SeqCst));
            let (sent, received) = (FrameTimes::default(), FrameTimes::default());
            self.ctl
                .frames
                .lock()
                .unwrap()
                .extend([sent.clone(), received.clone()]);
            let relay = tokio::spawn(async move {
                let (real_read, real_write) = tokio::io::split(real);
                let (our_read, our_write) = tokio::io::split(relay_end);
                tokio::join!(
                    forward(our_read, real_write, latency, sent),
                    forward(real_read, our_write, latency, received),
                );
            });
            self.ctl.relays.lock().unwrap().push(relay);
            Ok(Box::new(Counted {
                inner: ours,
                sent: self.ctl.sent.clone(),
                stalled: self.ctl.stalled.clone(),
                reads_stalled: self.ctl.reads_stalled.clone(),
            }) as BoxedStream)
        })
    }

    fn forget<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<()>> {
        self.inner.forget(map, nickname)
    }
}

/// When each frame of one direction of a connection was sent.
type FrameTimes = Arc<Mutex<Vec<Instant>>>;

/// Moves bytes from `from` to `to`, each arriving `latency` after it was
/// sent, and notes when each frame began in `frames`.
async fn forward(
    mut from: impl AsyncRead + Unpin,
    mut to: impl AsyncWrite + Unpin,
    latency: Duration,
    frames: FrameTimes,
) {
    let (tx, mut rx) = mpsc::channel::<(Instant, Vec<u8>)>(1024);
    let read = async move {
        let mut header = Vec::new();
        let mut body_left = 0;
        loop {
            let mut bytes = Vec::with_capacity(16 * 1024);
            if !matches!(from.read_buf(&mut bytes).await, Ok(1..)) {
                return;
            }
            let now = Instant::now();
            let mut rest = bytes.as_slice();
            while !rest.is_empty() {
                if body_left > 0 {
                    let here = body_left.min(rest.len());
                    body_left -= here;
                    rest = &rest[here..];
                    continue;
                }
                if header.is_empty() {
                    frames.lock().unwrap().push(now);
                }
                header.push(rest[0]);
                rest = &rest[1..];
                if let Ok(len) = <[u8; 4]>::try_from(header.as_slice()) {
                    body_left = u32::from_be_bytes(len) as usize;
                    header.clear();
                }
            }
            if tx.send((now + latency, bytes)).await.is_err() {
                return;
            }
        }
    };
    let write = async move {
        while let Some((at, bytes)) = rx.recv().await {
            tokio::time::sleep_until(at).await;
            if to.write_all(&bytes).await.is_err() {
                return;
            }
        }
        let _ = to.shutdown().await;
    };
    tokio::join!(read, write);
}

/// A stream that counts the bytes written to it, and can stall.
struct Counted {
    inner: DuplexStream,
    sent: Arc<AtomicU64>,
    stalled: Arc<AtomicBool>,
    reads_stalled: Arc<AtomicBool>,
}

impl AsyncRead for Counted {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.reads_stalled.load(Ordering::SeqCst) {
            // Never woken: a stall doesn't end.
            return Poll::Pending;
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for Counted {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.stalled.load(Ordering::SeqCst) {
            // Never woken: a stall doesn't end.
            return Poll::Pending;
        }
        let written = Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = written {
            self.sent.fetch_add(n as u64, Ordering::SeqCst);
        }
        written
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
