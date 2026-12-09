//! A test network between app processes on one machine, instead of Tor.
//!
//! Each map's "onion service" is a TCP listener on 127.0.0.1. Its address is
//! made up from its nickname (as `MemoryNetwork` does) and its port is
//! written to `<network dir>/<address>`, where other processes given the
//! same directory find it to dial. Only for the end-to-end tests: it has no
//! privacy at all.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use polarized_runtime::{
    BoxFuture, BoxedStream, Listener, MapId, MemoryNetwork, OnionAddr, Transport,
};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// Streams waiting to be accepted per service.
const BACKLOG: usize = 16;

pub struct LocalTransport {
    dir: PathBuf,
    /// Each running service's accept loop, by nickname.
    services: Mutex<HashMap<String, JoinHandle<()>>>,
}

impl LocalTransport {
    /// A transport on the network kept in `dir`, created if needed.
    pub fn new(dir: PathBuf) -> io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        Ok(Self {
            dir,
            services: Mutex::default(),
        })
    }

    fn port_file(&self, addr: &OnionAddr) -> PathBuf {
        self.dir.join(addr.as_str())
    }

    fn stop(&self, nickname: &str) {
        let mut services = self.services.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(task) = services.remove(nickname) {
            task.abort();
        }
        let _ = std::fs::remove_file(self.port_file(&MemoryNetwork::address_of(nickname)));
    }
}

fn refused() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionRefused, "service unreachable")
}

/// Writes `port` to `file` atomically, so a reader never sees half of it.
fn write_port(file: &Path, port: u16) -> io::Result<()> {
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, port.to_string())?;
    std::fs::rename(tmp, file)
}

impl Transport for LocalTransport {
    fn listen<'a>(&'a self, _map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<Listener>> {
        Box::pin(async move {
            self.stop(nickname);
            let addr = MemoryNetwork::address_of(nickname);
            let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
            let file = self.port_file(&addr);
            write_port(&file, listener.local_addr()?.port())?;
            let (tx, rx) = mpsc::channel::<BoxedStream>(BACKLOG);
            let task = tokio::spawn(async move {
                loop {
                    tokio::select! {
                        accepted = listener.accept() => {
                            if let Ok((stream, _)) = accepted
                                && tx.send(Box::new(stream)).await.is_err()
                            {
                                break;
                            }
                        }
                        () = tx.closed() => break,
                    }
                }
                // The Listener was dropped: the service is down.
                let _ = std::fs::remove_file(file);
            });
            self.services
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(nickname.to_owned(), task);
            Ok(Listener::new(addr, rx))
        })
    }

    fn dial<'a>(
        &'a self,
        _map: MapId,
        to: &'a OnionAddr,
    ) -> BoxFuture<'a, io::Result<BoxedStream>> {
        Box::pin(async move {
            let port: u16 = std::fs::read_to_string(self.port_file(to))
                .map_err(|_| refused())?
                .trim()
                .parse()
                .map_err(|_| refused())?;
            let stream = TcpStream::connect(("127.0.0.1", port))
                .await
                .map_err(|_| refused())?;
            Ok(Box::new(stream) as BoxedStream)
        })
    }

    fn forget<'a>(&'a self, _map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<()>> {
        Box::pin(async move {
            self.stop(nickname);
            Ok(())
        })
    }
}
