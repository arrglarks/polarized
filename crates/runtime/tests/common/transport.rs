//! A test transport: the in-memory transport, with control over the
//! connections an installation dials.

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use polarized_core::MapId;
use polarized_runtime::{
    BoxFuture, BoxedStream, Listener, MemoryNetwork, MemoryTransport, OnionAddr, Transport,
};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream, ReadBuf};
use tokio::sync::Barrier;
use tokio::task::JoinHandle;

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
    /// The next dial waits here first, so two installations can dial each
    /// other at the same moment.
    gate: Mutex<Option<Arc<Barrier>>>,
    /// One task per dialed connection, relaying it; aborting one cuts it.
    relays: Mutex<Vec<JoinHandle<()>>>,
    /// Bytes this installation wrote on connections it dialed.
    sent: Arc<AtomicU64>,
    /// Dials tried, including those that failed.
    dials: AtomicU64,
    /// Writes on connections it dialed never finish.
    stalled: Arc<AtomicBool>,
    /// Reads on connections it dialed never finish.
    reads_stalled: Arc<AtomicBool>,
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

    /// Bytes written on connections this installation dialed.
    pub fn bytes_sent(&self) -> u64 {
        self.ctl.sent.load(Ordering::SeqCst)
    }
}

impl Transport for TestTransport {
    fn listen<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<Listener>> {
        self.inner.listen(map, nickname)
    }

    fn dial<'a>(&'a self, map: MapId, to: &'a OnionAddr) -> BoxFuture<'a, io::Result<BoxedStream>> {
        Box::pin(async move {
            self.ctl.dials.fetch_add(1, Ordering::SeqCst);
            if self.ctl.blocked.load(Ordering::SeqCst) {
                return Err(io::ErrorKind::ConnectionRefused.into());
            }
            let gate = self.ctl.gate.lock().unwrap().take();
            if let Some(gate) = gate {
                gate.wait().await;
            }
            let mut real = self.inner.dial(map, to).await?;
            let (ours, mut relay_end) = tokio::io::duplex(64 * 1024);
            let relay = tokio::spawn(async move {
                let _ = tokio::io::copy_bidirectional(&mut real, &mut relay_end).await;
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
