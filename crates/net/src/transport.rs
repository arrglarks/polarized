//! The transport trait and the in-memory transport.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::task::{Context, Poll};

use polarized_core::MapId;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream, ReadBuf};
use tokio::sync::mpsc;

use crate::OnionAddr;

/// A byte stream to or from a peer.
pub trait PeerStream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}

impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> PeerStream for T {}

/// A boxed [`PeerStream`], as transports hand them out.
pub type BoxedStream = Box<dyn PeerStream>;

/// A boxed `Send` future, so [`Transport`] can be used as `dyn Transport`.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// How an installation reaches peers: one onion service per map (ADR 0003).
///
/// Implemented by [`MemoryTransport`] for tests and by `ArtiTransport` (in
/// `polarized-net-arti`) over Tor. Object safe: `runtime` holds an `Arc<dyn Transport>`.
///
/// A map is named by its map ID and the random **nickname** its onion service
/// runs under (stored in `map.json`), so its address stays the same across
/// restarts.
pub trait Transport: Send + Sync + 'static {
    /// Brings up the map's onion service and returns its incoming streams.
    /// Dropping the [`Listener`] takes the service down.
    fn listen<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<Listener>>;

    /// Opens a stream to a peer's onion service. Each map's dials use their
    /// own isolation, so no circuit is shared between maps.
    fn dial<'a>(&'a self, map: MapId, to: &'a OnionAddr) -> BoxFuture<'a, io::Result<BoxedStream>>;

    /// Takes the map's service down and deletes whatever the transport keeps
    /// for it (its keys), so the address is gone for good. Used by leave.
    fn forget<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<()>>;
}

/// A shared transport, so its owner can keep a handle (say, for Tor status)
/// while an installation uses it.
impl<T: Transport + ?Sized> Transport for Arc<T> {
    fn listen<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<Listener>> {
        (**self).listen(map, nickname)
    }

    fn dial<'a>(&'a self, map: MapId, to: &'a OnionAddr) -> BoxFuture<'a, io::Result<BoxedStream>> {
        (**self).dial(map, to)
    }

    fn forget<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<()>> {
        (**self).forget(map, nickname)
    }
}

/// A map's running onion service: its address and its incoming streams.
#[derive(Debug)]
pub struct Listener {
    onion_addr: OnionAddr,
    incoming: mpsc::Receiver<BoxedStream>,
}

impl Listener {
    /// For transports: the service's address and the channel its accepted
    /// streams arrive on. The service should go down once the receiver is
    /// dropped.
    pub fn new(onion_addr: OnionAddr, incoming: mpsc::Receiver<BoxedStream>) -> Self {
        Listener {
            onion_addr,
            incoming,
        }
    }

    /// This member's address in the map.
    pub fn onion_addr(&self) -> &OnionAddr {
        &self.onion_addr
    }

    /// The next incoming stream, or `None` once the service is down.
    /// Cancel safe.
    pub async fn accept(&mut self) -> Option<BoxedStream> {
        self.incoming.recv().await
    }
}

impl std::fmt::Debug for dyn PeerStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PeerStream")
    }
}

/// Streams waiting to be accepted per service before dials are refused.
const BACKLOG: usize = 16;
/// Bytes buffered in each direction of an in-memory stream.
const PIPE_BUFFER: usize = 64 * 1024;

/// A pretend Tor network inside one process, shared by several
/// installations' [`MemoryTransport`]s. Nothing leaves the process.
#[derive(Debug, Clone, Default)]
pub struct MemoryNetwork {
    services: Arc<Mutex<HashMap<OnionAddr, mpsc::Sender<BoxedStream>>>>,
    /// Both directions of every stream that is still open.
    directions: Arc<Mutex<Vec<Weak<Direction>>>>,
    /// The bytes ever sent.
    sent: Arc<AtomicU64>,
    /// Who can't dial whom: see [`keep_apart`](Self::keep_apart).
    apart: Arc<Mutex<HashSet<(OnionAddr, OnionAddr)>>>,
}

impl MemoryNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    /// A transport for one installation on this network.
    pub fn transport(&self) -> MemoryTransport {
        MemoryTransport {
            network: self.clone(),
            own: Arc::default(),
        }
    }

    /// From now on, the members at `a` and `b` can't dial each other. A
    /// stream they already have stays open. For tests in which two members
    /// must stay strangers: those in one map find each other otherwise.
    pub fn keep_apart(&self, a: &OnionAddr, b: &OnionAddr) {
        let both_ways = [(a.clone(), b.clone()), (b.clone(), a.clone())];
        lock(&self.apart).extend(both_ways);
    }

    /// The address a service with this nickname gets: derived from the
    /// nickname alone, so it survives restarts like a real onion key would.
    pub fn address_of(nickname: &str) -> OnionAddr {
        let mut h = Sha256::new();
        h.update(b"polarized/memory-transport/v1\0");
        h.update(nickname.as_bytes());
        OnionAddr::from_public_key(h.finalize().into())
    }

    /// Whether everything sent so far has been dealt with: each reader has
    /// read all there was and come back for more, or hung up. For tests that
    /// let messages arrive before their simulated time moves on.
    ///
    /// What a reader does without holding up its next read doesn't count,
    /// such as waking another task that then sends something: see
    /// [`bytes_sent`](Self::bytes_sent) for that.
    pub fn is_quiet(&self) -> bool {
        let directions = self.directions();
        let mut open = directions.iter().filter_map(Weak::upgrade);
        open.all(|direction| direction.lock().is_quiet())
    }

    /// How many bytes were ever sent, on all streams together. For tests: if
    /// it stays the same for a while, nobody had anything to send.
    pub fn bytes_sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    /// A new stream's two ends.
    fn stream(&self) -> (MemoryStream, MemoryStream) {
        let (ours, theirs) = tokio::io::duplex(PIPE_BUFFER);
        let (there, back) = (Arc::<Direction>::default(), Arc::<Direction>::default());
        let mut directions = self.directions();
        directions.retain(|direction| direction.strong_count() > 0);
        directions.extend([&there, &back].map(Arc::downgrade));
        let ours = MemoryStream {
            inner: ours,
            sent: there.clone(),
            received: back.clone(),
            all_sent: self.sent.clone(),
        };
        let theirs = MemoryStream {
            inner: theirs,
            sent: back,
            received: there,
            all_sent: self.sent.clone(),
        };
        (ours, theirs)
    }

    fn services(&self) -> MutexGuard<'_, HashMap<OnionAddr, mpsc::Sender<BoxedStream>>> {
        lock(&self.services)
    }

    fn directions(&self) -> MutexGuard<'_, Vec<Weak<Direction>>> {
        lock(&self.directions)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// One direction of an in-memory stream.
#[derive(Debug, Default)]
struct Direction(Mutex<Traffic>);

/// What became of the bytes sent in one direction.
#[derive(Debug, Default)]
struct Traffic {
    unread: usize,
    /// The reader has taken some and not asked for more since.
    busy: bool,
    /// The reader has hung up.
    over: bool,
}

impl Direction {
    fn lock(&self) -> MutexGuard<'_, Traffic> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Traffic {
    fn is_quiet(&self) -> bool {
        self.over || (self.unread == 0 && !self.busy)
    }
}

/// One end of an in-memory stream, which keeps count for
/// the network.
#[derive(Debug)]
struct MemoryStream {
    inner: DuplexStream,
    sent: Arc<Direction>,
    received: Arc<Direction>,
    /// [`MemoryNetwork::bytes_sent`].
    all_sent: Arc<AtomicU64>,
}

impl AsyncRead for MemoryStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        // Held meanwhile, so bytes count as sent before they count as read.
        let mut traffic = this.received.lock();
        let before = buf.filled().len();
        let read = Pin::new(&mut this.inner).poll_read(cx, buf);
        let taken = buf.filled().len() - before;
        traffic.unread -= taken;
        traffic.busy = taken > 0;
        read
    }
}

impl AsyncWrite for MemoryStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let mut traffic = this.sent.lock();
        let written = Pin::new(&mut this.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(count)) = written {
            traffic.unread += count;
            this.all_sent.fetch_add(count as u64, Ordering::Relaxed);
        }
        written
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().inner).poll_shutdown(cx)
    }
}

impl Drop for MemoryStream {
    fn drop(&mut self) {
        self.received.lock().over = true;
    }
}

/// One installation's handle on a [`MemoryNetwork`].
#[derive(Debug, Clone)]
pub struct MemoryTransport {
    network: MemoryNetwork,
    /// Its own address in each map it has listened in.
    own: Arc<Mutex<HashMap<MapId, OnionAddr>>>,
}

fn refused() -> io::Error {
    io::Error::new(
        io::ErrorKind::ConnectionRefused,
        "onion service unreachable",
    )
}

impl Transport for MemoryTransport {
    fn listen<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<Listener>> {
        Box::pin(async move {
            let addr = MemoryNetwork::address_of(nickname);
            let mut services = self.network.services();
            if services.get(&addr).is_some_and(|tx| !tx.is_closed()) {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "the service is already running",
                ));
            }
            let (tx, rx) = mpsc::channel(BACKLOG);
            services.insert(addr.clone(), tx);
            lock(&self.own).insert(map, addr.clone());
            Ok(Listener::new(addr, rx))
        })
    }

    fn dial<'a>(&'a self, map: MapId, to: &'a OnionAddr) -> BoxFuture<'a, io::Result<BoxedStream>> {
        Box::pin(async move {
            let own = lock(&self.own).get(&map).cloned();
            if own.is_some_and(|own| lock(&self.network.apart).contains(&(own, to.clone()))) {
                return Err(refused());
            }
            let mut services = self.network.services();
            let tx = services.get(to).ok_or_else(refused)?;
            let (ours, theirs) = self.network.stream();
            match tx.try_send(Box::new(theirs)) {
                Ok(()) => Ok(Box::new(ours) as BoxedStream),
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    services.remove(to);
                    Err(refused())
                }
                Err(mpsc::error::TrySendError::Full(_)) => Err(refused()),
            }
        })
    }

    fn forget<'a>(&'a self, _map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<()>> {
        Box::pin(async move {
            self.network
                .services()
                .remove(&MemoryNetwork::address_of(nickname));
            Ok(())
        })
    }
}
