//! `run`: keeps every map running until told to stop.

use std::fmt;
use std::future::Future;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use polarized_net_arti::TorStatus;
use polarized_runtime::{
    Installation, Member, OpenError, PeerState, RefusalReason, Status, Transport,
};
use tokio::net::UnixListener;
use tokio::sync::{broadcast, watch};
use tokio::task::JoinSet;

use crate::Config;
use crate::command::{self, Mode, state_text};
use crate::control;
use crate::error::{CommandError, ErrorKind};
use crate::gate::{self, Gate};
use crate::{error, info, warn};

/// Opens the installation in `config`'s data directory over `transport` and keeps every
/// map in it running, answering subcommands on the control socket, until
/// `stop` completes. Then compacts every map and stops it
/// ([`Installation::shutdown`], bounded by
/// [`SHUTDOWN_TIMEOUT`](polarized_runtime::SHUTDOWN_TIMEOUT)).
///
/// Gated maps' gate characters use the shared gate services, over EVE
/// SSO and ESI where `config` says. `tor` is the transport's bootstrap progress,
/// logged as it moves.
pub async fn run(
    config: Config,
    transport: impl Transport,
    tor: Option<watch::Receiver<TorStatus>>,
    stop: impl Future<Output = ()>,
) -> Result<(), RunError> {
    let data_dir = config.data_dir.clone();
    crate::data_dir::create(&data_dir).map_err(|e| RunError::Create(data_dir.clone(), e))?;
    let (installation, gate) = gate::open(&config, transport)
        .await
        .map_err(|e| RunError::Open(data_dir.clone(), e))?;
    let installation = Arc::new(installation);
    let mut tasks = JoinSet::new();

    let socket = control::socket_path(&data_dir);
    let listener = bind(&socket).map_err(|e| RunError::Socket(socket.clone(), e))?;

    let members = installation.members();
    info!(
        "running {} map{} from {}",
        members.len(),
        if members.len() == 1 { "" } else { "s" },
        data_dir.display()
    );
    for member in members {
        tasks.spawn(log_status(member, Arc::downgrade(&installation)));
    }
    if let Some(tor) = tor {
        tasks.spawn(log_tor(tor));
    }
    tasks.spawn(serve(listener, installation.clone(), gate));

    stop.await;
    info!("stopping: compacting every map and saying goodbye to peers");
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    let _ = std::fs::remove_file(&socket);
    let result = installation.shutdown().await;
    match result {
        Ok(()) => {
            info!("stopped");
            Ok(())
        }
        Err(e) => Err(RunError::Shutdown(e)),
    }
}

/// Listens on the control socket at `socket`, which only this user (and
/// root) can connect to from the moment it can be connected to at all:
/// it is bound in a directory only this user can enter, made readable and
/// writable by its user only, and only then moved into place. However
/// lax the umask, or the data directory's own mode, there is no moment
/// another user could connect.
fn bind(socket: &Path) -> io::Result<UnixListener> {
    use std::os::unix::fs::DirBuilderExt;
    // We hold the data directory's lock, so a socket file or private
    // directory left here is a crashed run's.
    let private = socket.with_extension("new");
    let _ = std::fs::remove_file(socket);
    let _ = std::fs::remove_dir_all(&private);
    std::fs::DirBuilder::new().mode(0o700).create(&private)?;
    let bound = private.join(control::SOCKET);
    let bind = || {
        let listener = UnixListener::bind(&bound)?;
        std::fs::set_permissions(&bound, std::fs::Permissions::from_mode(0o600))?;
        std::fs::rename(&bound, socket)?;
        Ok(listener)
    };
    let result = bind();
    let _ = std::fs::remove_dir_all(&private);
    result
}

/// Answers the control socket, one task per connection.
async fn serve(listener: UnixListener, installation: Arc<Installation>, gate: Gate) {
    let mut connections = JoinSet::new();
    loop {
        let (mut stream, _) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(e) => {
                warn!("the control socket failed to accept a connection: {e}");
                continue;
            }
        };
        let installation = installation.clone();
        let gate = gate.clone();
        connections.spawn(async move {
            use tokio::io::AsyncWriteExt;
            let result = match control::read_request(&mut stream).await {
                Ok(Some(request)) => {
                    let mut joined = None;
                    let result =
                        command::execute(&installation, &gate, &request, Mode::Live, |m| {
                            joined = Some(m.clone());
                        })
                        .await;
                    if let Some(member) = joined {
                        info!("joined map {}", member.map_id());
                        tokio::spawn(log_status(member, Arc::downgrade(&installation)));
                    }
                    result
                }
                Ok(None) => Err(CommandError::new(
                    ErrorKind::InvalidArgument,
                    "this version of polarized-headless doesn't understand that request",
                )),
                Err(e) => Err(CommandError::new(
                    ErrorKind::ControlSocket,
                    format!("couldn't read the request: {e}"),
                )),
            };
            let _ = stream.write_all(control::answer(&result).as_bytes()).await;
            let _ = stream.shutdown().await;
        });
        while connections.try_join_next().is_some() {}
    }
}

/// Logs a map's peers' state changes, syncs and refusals until it stops,
/// and the gate's outcomes: peers refused or dropped, with why, and this
/// member's own gate characters switched off because a new ACL or a
/// re-check took them off the map (as the app does).
async fn log_status(member: Member, installation: Weak<Installation>) {
    let map = member.map_id();
    let mut status = member.status();
    drop(member);
    let off = |character_id: u64, why: &'static str| {
        let installation = installation.clone();
        async move {
            let member = installation.upgrade().and_then(|i| i.member(map));
            if let Some(member) = member {
                switch_off(&member, character_id, why).await;
            }
        }
    };
    loop {
        match status.recv().await {
            Ok(Status::Peer { peer, state }) => match state {
                PeerState::Refused(reason) => {
                    warn!("map {map}: peer {peer} refused: {reason}");
                }
                state => info!("map {map}: peer {peer} {}", state_text(&state)),
            },
            Ok(Status::Synced { peer, at }) => {
                info!("map {map}: synced with {peer} at {}", command::time(at));
            }
            Ok(Status::PeerDropped { peer, reason }) => {
                let why = RefusalReason::TheirCharactersRefused(reason);
                warn!("map {map}: dropped peer {peer}: {why}");
            }
            Ok(Status::CharacterNotAdmitted { character_id }) => {
                off(character_id, "a new ACL doesn't list it").await;
            }
            Ok(Status::CharacterNotAllowed { character_id }) => {
                let why = "it isn't in a corporation or alliance the map allows any more";
                off(character_id, why).await;
            }
            Ok(Status::EsiUnreachableInGrace { characters }) => warn!(
                "map {map}: ESI can't be reached; characters {characters:?} keep passing on an \
                 earlier check for now"
            ),
            Ok(Status::PeerForgotten { peer }) => info!("map {map}: forgot peer {peer}"),
            Ok(_) => {}
            Err(broadcast::error::RecvError::Lagged(n)) => {
                warn!("map {map}: {n} status updates went unlogged");
            }
            Err(broadcast::error::RecvError::Closed) => return,
        }
    }
}

/// Switches this member's own gate character off for `member`'s map,
/// logging why.
async fn switch_off(member: &Member, character_id: u64, why: &str) {
    let map = member.map_id();
    if !member.is_switched_on(character_id) {
        return;
    }
    match member.set_switch(character_id, false).await {
        Ok(()) => warn!("map {map}: switched character {character_id} off: {why}"),
        Err(e) => error!(
            "map {map}: character {character_id} should be switched off ({why}), but couldn't be: {e}"
        ),
    }
}

/// Logs Tor's bootstrap progress, every 10 % and on each change of state.
async fn log_tor(mut tor: watch::Receiver<TorStatus>) {
    let mut last_logged: Option<TorStatus> = None;
    loop {
        let status = *tor.borrow_and_update();
        let worth_it = match (last_logged, status) {
            (
                Some(TorStatus::Bootstrapping { percent: was }),
                TorStatus::Bootstrapping { percent },
            ) => percent / 10 != was / 10,
            (last, now) => last != Some(now),
        };
        if worth_it {
            match status {
                TorStatus::Bootstrapping { percent } => info!("Tor: bootstrapping, {percent}%"),
                TorStatus::Ready => info!("Tor: ready; onion services are going up"),
                TorStatus::Failed { retrying_at } => error!(
                    "Tor: bootstrap failed; retrying at {}",
                    humantime::format_rfc3339_seconds(retrying_at)
                ),
            }
            last_logged = Some(status);
        }
        if tor.changed().await.is_err() {
            return;
        }
    }
}

/// Error returned by [`run`].
#[derive(Debug)]
pub enum RunError {
    /// The data directory couldn't be created.
    Create(PathBuf, io::Error),
    Open(PathBuf, OpenError),
    /// The control socket couldn't be set up.
    Socket(PathBuf, io::Error),
    /// Some maps didn't stop in time; their latest changes are on disk but
    /// not compacted.
    Shutdown(polarized_runtime::ShutdownError),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(dir, OpenError::Locked) => write!(
                f,
                "another process (polarized-headless or Polarized) has {} open",
                dir.display()
            ),
            Self::Create(dir, e) => write!(f, "couldn't create {}: {e}", dir.display()),
            Self::Open(dir, e) => write!(f, "couldn't open {}: {e}", dir.display()),
            Self::Socket(path, e) => {
                write!(
                    f,
                    "couldn't set up the control socket {}: {e}",
                    path.display()
                )
            }
            Self::Shutdown(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for RunError {}
