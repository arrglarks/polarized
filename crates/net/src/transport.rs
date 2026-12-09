//! The transport trait and the in-memory transport.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use polarized_core::MapId;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncWrite};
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
}

impl MemoryNetwork {
    pub fn new() -> Self {
        Self::default()
    }

    /// A transport for one installation on this network.
    pub fn transport(&self) -> MemoryTransport {
        MemoryTransport {
            network: self.clone(),
        }
    }

    /// The address a service with this nickname gets: derived from the
    /// nickname alone, so it survives restarts like a real onion key would.
    pub fn address_of(nickname: &str) -> OnionAddr {
        let mut h = Sha256::new();
        h.update(b"polarized/memory-transport/v1\0");
        h.update(nickname.as_bytes());
        OnionAddr::from_public_key(h.finalize().into())
    }

    fn services(&self) -> std::sync::MutexGuard<'_, HashMap<OnionAddr, mpsc::Sender<BoxedStream>>> {
        self.services.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// One installation's handle on a [`MemoryNetwork`].
#[derive(Debug, Clone)]
pub struct MemoryTransport {
    network: MemoryNetwork,
}

fn refused() -> io::Error {
    io::Error::new(
        io::ErrorKind::ConnectionRefused,
        "onion service unreachable",
    )
}

impl Transport for MemoryTransport {
    fn listen<'a>(&'a self, _map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<Listener>> {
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
            Ok(Listener::new(addr, rx))
        })
    }

    fn dial<'a>(
        &'a self,
        _map: MapId,
        to: &'a OnionAddr,
    ) -> BoxFuture<'a, io::Result<BoxedStream>> {
        Box::pin(async move {
            let mut services = self.network.services();
            let tx = services.get(to).ok_or_else(refused)?;
            let (ours, theirs) = tokio::io::duplex(PIPE_BUFFER);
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
