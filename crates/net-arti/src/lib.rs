//! Polarized's real transport: one onion service per map over one embedded
//! Arti Tor client (ADR 0003).
//!
//! An installation opens one [`ArtiTransport`] on `<data_dir>/tor/`. Arti
//! keeps its state (including every map's onion service keys, under the
//! map's nickname) in `tor/state/` and its directory cache in `tor/cache/`,
//! so each map's address survives restarts (security invariant 4).
//!
//! Opening the transport touches neither the network nor the disk, and
//! can't fail. Tor starts only when [`ArtiTransport::bootstrap`] is called:
//! it creates the Tor client and connects, retrying both with backoff, and
//! nothing waits on it (offline first). So a Tor directory Arti refuses
//! (say, for its permissions) shows up as [`TorStatus::Failed`], not as an
//! app that won't start. Until then, [`Transport::listen`]
//! already returns the map's address (its key is created or loaded at once)
//! and the service goes up as soon as Tor is ready; dials fail with
//! [`io::ErrorKind::NotConnected`].
//!
//! Dialing takes an [`OnionAddr`] and goes through Tor only: there's no
//! other path (security invariant 1). Now and then a dial gets stuck, and
//! Arti alone would wait for minutes. So if it has neither connected nor
//! failed after 20 s, a second attempt over other circuits starts alongside
//! the first, and the first to connect wins. A dial that hasn't connected
//! after 90 s fails with [`io::ErrorKind::TimedOut`]; the next one starts
//! afresh.

mod dialer;

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime};

use arti_client::config::onion_service::{OnionServiceConfig, OnionServiceConfigBuilder};
use arti_client::config::{BoolOrAuto, TorClientConfigBuilder};
use arti_client::status::BootstrapStatus;
use arti_client::{BootstrapBehavior, StreamPrefs, TorClient, TorClientConfig};
use futures::StreamExt;
use polarized_core::MapId;
use polarized_net::{BoxFuture, BoxedStream, Listener, OnionAddr, Transport};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use tor_cell::relaycell::msg::{Connected, End, EndReason};
use tor_hsservice::{HsNickname, StreamRequest};
use tor_keymgr::KeystoreSelector;
use tor_proto::stream::IncomingStreamRequest;
use tor_rtcompat::PreferredRuntime;

use crate::dialer::Dialer;

/// The virtual port every map's onion service listens on and every dial
/// asks for. Requests for any other port are turned away like Tor does.
pub const SERVICE_PORT: u16 = 80;

/// Incoming streams waiting to be accepted per service; more are dropped.
const BACKLOG: usize = 16;
/// First wait after a failed bootstrap; doubles up to [`MAX_RETRY`].
pub const FIRST_RETRY: Duration = Duration::from_secs(5);
/// Longest wait between bootstrap attempts.
pub const MAX_RETRY: Duration = Duration::from_secs(5 * 60);

/// How far the Tor client has got, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TorStatus {
    /// Not bootstrapped yet; `percent` is Arti's estimate (0 before
    /// [`ArtiTransport::bootstrap`] is called).
    Bootstrapping { percent: u8 },
    /// Ready for traffic: services are going up and dials can be made.
    Ready,
    /// The last attempt failed; the next starts at `retrying_at`.
    Failed { retrying_at: SystemTime },
}

/// The Arti transport: one Tor client for the installation, one onion
/// service per map. Cheap to share behind an `Arc<dyn Transport>`.
pub struct ArtiTransport {
    /// Created by the first bootstrap attempt that manages to.
    client: Arc<OnceLock<Arc<TorClient<PreferredRuntime>>>>,
    tor_dir: PathBuf,
    state_dir: PathBuf,
    status: watch::Sender<TorStatus>,
    services: Mutex<HashMap<String, Service>>,
    dialer: Dialer,
    bootstrap_task: Mutex<Option<JoinHandle<()>>>,
}

/// A map's service task. Dropping `stop` takes the service down.
struct Service {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
    /// Closed once the map's [`Listener`] is dropped.
    incoming: mpsc::Sender<BoxedStream>,
}

impl ArtiTransport {
    /// The transport for the Tor directory `tor_dir` (`<data_dir>/tor`).
    /// Touches nothing yet: [`bootstrap`](Self::bootstrap) creates the Tor
    /// client there and connects.
    ///
    /// Installs ring as rustls' process-wide crypto provider unless one is
    /// already installed.
    pub fn open(tor_dir: &Path) -> Self {
        // Err means another provider is already installed, which is fine.
        // ring, not aws-lc-rs: no CMake or NASM needed in CI. rustls flags
        // it for lacking post-quantum key exchange; that only affects Tor's
        // relay links, not the onion services' own end-to-end encryption.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();

        let (status, _) = watch::channel(TorStatus::Bootstrapping { percent: 0 });
        ArtiTransport {
            client: Arc::default(),
            tor_dir: tor_dir.to_owned(),
            state_dir: tor_dir.join("state"),
            status,
            services: Mutex::default(),
            dialer: Dialer::default(),
            bootstrap_task: Mutex::default(),
        }
    }

    /// The Tor client's progress; [`TorStatus::Ready`] once bootstrapped.
    pub fn status(&self) -> watch::Receiver<TorStatus> {
        self.status.subscribe()
    }

    /// Starts bootstrapping Tor in the background: creates the Tor client
    /// and connects, retrying with backoff until both succeed. Returns at
    /// once; calling it again does nothing. Must run inside a Tokio runtime.
    pub fn bootstrap(&self) {
        let mut task = lock(&self.bootstrap_task);
        if task.is_none() {
            *task = Some(tokio::spawn(bootstrap_until_ready(
                self.tor_dir.clone(),
                self.client.clone(),
                self.status.clone(),
            )));
        }
    }

    /// The Tor client's configuration: its state and cache directories.
    fn config(&self) -> io::Result<TorClientConfig> {
        config(&self.tor_dir)
    }

    fn running(&self) -> bool {
        *self.status.borrow() == TorStatus::Ready
    }
}

impl Drop for ArtiTransport {
    fn drop(&mut self) {
        if let Some(task) = lock(&self.bootstrap_task).take() {
            task.abort();
        }
        // The services' `stop` senders drop with the map, ending their tasks.
    }
}

fn config(tor_dir: &Path) -> io::Result<TorClientConfig> {
    TorClientConfigBuilder::from_directories(tor_dir.join("state"), tor_dir.join("cache"))
        .build()
        .map_err(io::Error::other)
}

/// Creates the Tor client in `tor_dir` without connecting it. Fails if Arti
/// can't use the directory, say because of its permissions.
async fn create_client(tor_dir: &Path) -> io::Result<Arc<TorClient<PreferredRuntime>>> {
    TorClient::builder()
        .config(config(tor_dir)?)
        .bootstrap_behavior(BootstrapBehavior::Manual)
        .create_unbootstrapped_async()
        .await
        .map_err(io::Error::other)
}

async fn bootstrap_until_ready(
    tor_dir: PathBuf,
    client: Arc<OnceLock<Arc<TorClient<PreferredRuntime>>>>,
    status: watch::Sender<TorStatus>,
) {
    let mut delay = FIRST_RETRY;
    loop {
        let result = match client.get() {
            Some(client) => bootstrap_once(client, &status).await,
            None => match create_client(&tor_dir).await {
                Ok(created) => {
                    let created = client.get_or_init(|| created);
                    bootstrap_once(created, &status).await
                }
                Err(e) => Err(e),
            },
        };
        match result {
            Ok(()) => {
                status.send_replace(TorStatus::Ready);
                return;
            }
            Err(_) => {
                status.send_replace(TorStatus::Failed {
                    retrying_at: SystemTime::now() + delay,
                });
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(MAX_RETRY);
            }
        }
    }
}

/// One attempt to connect `client`, reporting progress to `status`.
async fn bootstrap_once(
    client: &TorClient<PreferredRuntime>,
    status: &watch::Sender<TorStatus>,
) -> io::Result<()> {
    let mut events = client.bootstrap_events();
    let attempt = client.bootstrap();
    tokio::pin!(attempt);
    loop {
        tokio::select! {
            result = &mut attempt => return result.map_err(io::Error::other),
            Some(event) = events.next() => {
                status.send_replace(progress(&event));
            }
        }
    }
}

fn progress(event: &BootstrapStatus) -> TorStatus {
    if event.ready_for_traffic() {
        TorStatus::Ready
    } else {
        let percent = (event.as_frac().clamp(0.0, 1.0) * 100.0) as u8;
        TorStatus::Bootstrapping {
            percent: percent.min(99),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn nickname(nickname: &str) -> io::Result<HsNickname> {
    HsNickname::new(nickname.to_owned()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))
}

impl Transport for ArtiTransport {
    fn listen<'a>(&'a self, _map: MapId, nick: &'a str) -> BoxFuture<'a, io::Result<Listener>> {
        Box::pin(async move {
            let hs_nickname = nickname(nick)?;
            let mut services = lock(&self.services);
            if services.get(nick).is_some_and(|s| !s.incoming.is_closed()) {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "the service is already running",
                ));
            }
            let svc_config = OnionServiceConfigBuilder::default()
                .nickname(hs_nickname)
                .build()
                .map_err(io::Error::other)?;
            // Loads the service's identity key, or creates it on first use,
            // without touching the network.
            let service = TorClient::<PreferredRuntime>::create_onion_service(
                &self.config()?,
                svc_config.clone(),
            )
            .map_err(io::Error::other)?;
            let hs_id = service
                .generate_identity_key(KeystoreSelector::Primary)
                .map_err(io::Error::other)?;
            let addr = OnionAddr::from_public_key(hs_id.into());

            let (tx, rx) = mpsc::channel(BACKLOG);
            let (stop, stopped) = oneshot::channel();
            let task = tokio::spawn(run_service(
                self.client.clone(),
                self.status.subscribe(),
                svc_config,
                tx.clone(),
                stopped,
            ));
            // Replacing a slot whose listener was dropped stops its task.
            services.insert(
                nick.to_owned(),
                Service {
                    stop,
                    task,
                    incoming: tx,
                },
            );
            Ok(Listener::new(addr, rx))
        })
    }

    fn dial<'a>(&'a self, map: MapId, to: &'a OnionAddr) -> BoxFuture<'a, io::Result<BoxedStream>> {
        Box::pin(async move {
            if !self.running() {
                return Err(io::Error::new(
                    io::ErrorKind::NotConnected,
                    "Tor isn't bootstrapped yet",
                ));
            }
            let Some(client) = self.client.get() else {
                return Err(io::Error::new(
                    io::ErrorKind::NotConnected,
                    "Tor isn't bootstrapped yet",
                ));
            };
            let attempt = |token| {
                let mut prefs = StreamPrefs::new();
                prefs
                    .connect_to_onion_services(BoolOrAuto::Explicit(true))
                    .set_isolation(token);
                async move {
                    client
                        .connect_with_prefs((to.as_str(), SERVICE_PORT), &prefs)
                        .await
                        .map_err(|e| io::Error::new(io::ErrorKind::ConnectionRefused, e))
                }
            };
            let stream = self.dialer.dial(map, attempt).await?;
            Ok(Box::new(stream) as BoxedStream)
        })
    }

    fn forget<'a>(&'a self, map: MapId, nick: &'a str) -> BoxFuture<'a, io::Result<()>> {
        Box::pin(async move {
            nickname(nick)?;
            let service = lock(&self.services).remove(nick);
            if let Some(Service { stop, task, .. }) = service {
                drop(stop);
                let _ = task.await;
            }
            self.dialer.forget(map);
            let dirs = service_dirs(&self.state_dir, nick);
            tokio::task::spawn_blocking(move || {
                for dir in dirs {
                    match std::fs::remove_dir_all(&dir) {
                        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                        _ => {}
                    }
                }
                Ok(())
            })
            .await
            .map_err(io::Error::other)?
        })
    }
}

/// Where Arti keeps a service's keys (`keystore/hss/<nickname>`) and its
/// other state (`hss/<nickname>`: replay logs, introduction points).
fn service_dirs(state_dir: &Path, nick: &str) -> [PathBuf; 2] {
    [
        state_dir.join("keystore").join("hss").join(nick),
        state_dir.join("hss").join(nick),
    ]
}

/// Brings the service up once Tor is ready and hands its streams to the
/// [`Listener`], until the listener is dropped or the map is forgotten.
async fn run_service(
    client: Arc<OnceLock<Arc<TorClient<PreferredRuntime>>>>,
    mut status: watch::Receiver<TorStatus>,
    config: OnionServiceConfig,
    incoming: mpsc::Sender<BoxedStream>,
    mut stopped: oneshot::Receiver<()>,
) {
    let launch = async {
        status.wait_for(|s| *s == TorStatus::Ready).await.ok()?;
        // Ready means the client exists.
        client.get()?.launch_onion_service(config).ok().flatten()
    };
    let (_running, requests) = tokio::select! {
        launched = launch => match launched {
            Some(launched) => launched,
            None => return,
        },
        _ = incoming.closed() => return,
        _ = &mut stopped => return,
    };
    let requests = tor_hsservice::handle_rend_requests(requests);
    tokio::pin!(requests);
    loop {
        tokio::select! {
            request = requests.next() => match request {
                Some(request) => {
                    tokio::spawn(answer(request, incoming.clone()));
                }
                None => return,
            },
            _ = incoming.closed() => return,
            _ = &mut stopped => return,
        }
    }
    // `_running` drops here: the service stops publishing.
}

/// Accepts a `BEGIN` to [`SERVICE_PORT`] and passes the stream on; turns
/// anything else away the way other onion services do.
async fn answer(request: StreamRequest, incoming: mpsc::Sender<BoxedStream>) {
    let wanted = matches!(
        request.request(),
        IncomingStreamRequest::Begin(begin) if begin.port().get() == SERVICE_PORT
    );
    if !wanted || incoming.capacity() == 0 {
        let _ = request.reject(End::new_with_reason(EndReason::DONE)).await;
        return;
    }
    if let Ok(stream) = request.accept(Connected::new_empty()).await {
        let _ = incoming.try_send(Box::new(stream));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arti_client::config::vanguards::VanguardConfig;

    /// Vanguards make it harder for an attacker to find the relay through
    /// which an installation enters Tor. Without its `vanguards` feature,
    /// `arti-client` switches them off and says nothing.
    #[test]
    fn onion_connections_use_light_vanguards() {
        let data = tempfile::tempdir().unwrap();
        let transport = ArtiTransport::open(&data.path().join("tor"));

        let config = transport.config().unwrap();

        let vanguards: &VanguardConfig = config.as_ref();
        assert_eq!(vanguards.mode().to_string(), "lite");
    }
}
