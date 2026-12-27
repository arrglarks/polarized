//! What players write stays in the chat logs, whatever happens while they are
//! read (V1, V2 and S112 of #541). The README promises it.
//!
//! The first test plays a session with players' lines wherever the log reader
//! looks, and searches everything that got out: what the UI was pushed, what
//! went to a peer and to ESI, and what is stored. The second runs the first
//! in a process of its own and searches what that wrote to its output, which
//! is the only log the app has.

use std::env;
use std::ffi::OsStr;
use std::fmt;
use std::io;
use std::path::Path;
use std::pin::Pin;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use automerge::Automerge;
use polarized_app::topic::{EsiReason, JumpSource, LogStatus, Notice};
use polarized_app::{Network, OpenOptions, Shell, TorStatus};
use polarized_core::MapId;
use polarized_esi::fake::FakeCharacter;
use polarized_eve_logs::fake::FakeLog;
use polarized_net::{
    BoxFuture, BoxedStream, Listener, MemoryNetwork, MemoryTransport, OnionAddr, Transport,
};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{mpsc, watch};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata};

use crate::common::kill_world::files;
use crate::common::timeline::Timeline;
use crate::common::{Recorder, eventually, invite, offline_login, open_on_network};

const ARR: u64 = 2112625428;
const J123555: u32 = 31000709;
const J105443: u32 = 31000007;
const JITA: u32 = 30000142;

/// A player, whose name and every line have the first of [`SECRETS`] in them.
const PLAYER: &str = "Zed Quibble";

/// What is in the logs, or in their names, and may be nowhere else, in lower
/// case.
const SECRETS: [&str; 5] = [
    "quibble",
    // The system that players name, and its ID.
    "j214534",
    "31000100",
    // The character's name in the header. Its own name comes from its login.
    "somebody",
    // The end of a file's name.
    "_2112625428",
];

/// Set for the process whose output is searched: everything that any crate
/// could log goes there.
const LOUD: &str = "POLARIZED_TEST_LOG_ALL";

/// Fails if one of the [`SECRETS`] is in `bytes`, in UTF-8 or as the client
/// encodes it, or if `expected` isn't: then this wouldn't find them either.
fn assert_private(what: &str, bytes: &[u8], expected: &str) {
    // Without the zero bytes, UTF-16's Latin letters read as UTF-8's.
    let bytes: Vec<u8> = bytes.iter().copied().filter(|byte| *byte != 0).collect();
    let text = String::from_utf8_lossy(&bytes).to_lowercase();
    for secret in SECRETS {
        if let Some(at) = text.find(secret) {
            let around: String = text[..at].chars().rev().take(200).collect();
            let around: String = around.chars().rev().collect();
            panic!("{secret:?} is in {what}, after {around:?}");
        }
    }
    let expected = expected.to_lowercase();
    assert!(text.contains(&expected), "no {expected:?} in {what}");
}

/// Players write in Arr's Local: a message, the client's own sentence, and
/// under a name that only looks like the client's.
fn players_write(time: &Timeline) {
    let sentence = "Channel changed to Local : J214534";
    time.say(ARR, PLAYER, "Quibble is in J214534, o7");
    time.say(ARR, PLAYER, &format!("EVE System > {sentence}"));
    time.say(ARR, "EVE Systems", sentence);
}

/// What Arr's row in the Characters menu says.
fn jump_source(shell: &Shell<Recorder>) -> Option<JumpSource> {
    shell.get_characters().characters[0].jump_source
}

/// S112.
#[tokio::test]
async fn what_players_write_stays_in_the_logs() {
    if env::var_os(LOUD).is_some() {
        tracing::subscriber::set_global_default(LogAll::default()).unwrap();
        tracing::trace!("everything is logged");
    }
    let time = Timeline::new().await;
    let network = MemoryNetwork::new();
    let tapped = Tapped::new(&network);
    let (_, tor) = watch::channel(TorStatus::Ready);
    let options = OpenOptions {
        network: Network {
            transport: Arc::new(tapped.clone()),
            tor,
        },
        ..OpenOptions::default()
    };
    let shell = time.open_with(options).await;
    let home = shell.create_map("Arr's chain".into()).await.unwrap();
    shell.add_home(home.clone(), J123555).await.unwrap();
    let peer_data = tempfile::tempdir().unwrap();
    let peer = open_on_network(peer_data.path(), &network, offline_login()).await;
    peer.join_map(invite(&shell, &home).await).await.unwrap();

    // Before Polarized looks, and in another channel, named after a player.
    time.start_log(ARR);
    players_write(&time);
    time.log(ARR, "J123555");
    players_write(&time);
    let logs = time.eve_logs();
    let private_chat = |secs| {
        let at = time.at(secs);
        let log = FakeLog::start_channel(&logs, ARR, "Somebody", at, PLAYER, "quibble_-7123");
        log.line(at, PLAYER, "Quibble?");
        log
    };
    private_chat(1);
    time.log_in(&shell, ARR, "Arr Glarks", J123555).await;
    time.sso
        .update_character(ARR, |arr| arr.ship_name = "Held up".into());
    time.run_to(&shell, 5).await;
    assert_eq!(jump_source(&shell), Some(JumpSource::Log));

    // Jumps between the lines: one is mapped at once, one is held, and a scan
    // waits for that.
    players_write(&time);
    time.log(ARR, "J105443");
    players_write(&time);
    time.run_to(&shell, 11).await;
    time.log(ARR, "Jita");
    players_write(&time);
    time.run_to(&shell, 12).await;
    let scan = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n";
    let pasted = shell.paste_scan(home.clone(), Some(J105443), scan.into());
    pasted.await.unwrap();
    let notices = shell.sink().all::<Notice>();
    assert!(matches!(notices[..], [Notice::PasteWaiting { .. }]));
    time.sso.set_character(ARR, FakeCharacter::in_space(JITA));
    time.run_to(&shell, 25).await;

    // The log can't be read, nor the start of a new file, each with an error
    // that says all there is in it.
    let private = private_chat(time.secs());
    let locked = [time.log_path(ARR), private.path().to_owned()];
    for file in &locked {
        time.files.lock(file);
    }
    players_write(&time);
    time.run_to(&shell, 40).await;
    let unreadable = EsiReason::Unreadable;
    let esi = |reason| Some(JumpSource::Esi { reason });
    assert_eq!(jump_source(&shell), esi(unreadable));
    for file in &locked {
        time.files.unlock(file);
    }

    // A player's name can be exactly the client's (X10).
    time.say(ARR, "EVE System", "Quibble says o7");
    time.say(ARR, "EVE System", "Channel changed to Local : Quibble");
    time.run_to(&shell, 45).await;
    assert_eq!(jump_source(&shell), esi(EsiReason::NotUnderstood));

    // The folder can't be read, and nor can the one the user picks instead.
    time.files.lock(&logs.join("Chatlogs"));
    time.run_to(&shell, 50).await;
    let status = shell.get_installation().eve_logs.status;
    assert!(matches!(status, Some(LogStatus::CantRead { .. })));
    time.picker.pick(&logs);
    let refused = shell.choose_log_folder().await.unwrap_err();
    let refused = format!("{refused:?} {refused}");
    assert_private("the refusal", refused.as_bytes(), "can't read");

    // The peer has it all: the jumps, and where Arr is.
    eventually("the peer to have both jumps and Arr in Jita", || async {
        let view = peer.get_active_map_view().await.ok()?.map?;
        let presence = peer.get_presence().characters;
        let arr = presence.iter().find(|c| c.character_id.0 == ARR)?;
        (view.connections.len() == 2 && arr.system_id == Some(JITA)).then_some(())
    })
    .await;
    shell.shutdown().await;
    peer.shutdown().await;

    let pushed = [&shell, &peer].map(|shell| shell.sink().json());
    assert_private("our topics and notices", pushed[0].as_bytes(), "J105443");
    assert_private("the peer's topics", pushed[1].as_bytes(), "J105443");
    assert_private("messages to the peer", &tapped.sent(), "Arr Glarks");
    let asked = format!(
        "{:?} {:?}",
        time.sso.esi_requests(),
        time.sso.public_requests()
    );
    assert_private("requests to ESI", asked.as_bytes(), "2112625428");
    // The peer got its map from us, so its files also show what was in the
    // messages that are compressed.
    for (whose, dir) in [
        ("our", time.data()),
        ("the peer's", peer_data.path().into()),
    ] {
        assert_private(&format!("{whose} map"), &map_history(&dir), "Arr's chain");
        let stored: Vec<u8> = (files(&dir).into_iter())
            .flat_map(|(path, content)| [path.display().to_string().into_bytes(), content])
            .flatten()
            .collect();
        assert_private(&format!("{whose} files"), &stored, "map.json");
    }
}

/// S112: the app log, at its most verbose.
#[test]
fn what_players_write_is_never_logged() {
    let output = Command::new(env::current_exe().unwrap())
        .args([
            "--exact",
            "--nocapture",
            "log_privacy::what_players_write_stays_in_the_logs",
        ])
        .env(LOUD, "1")
        .env("RUST_LOG", "trace")
        .output()
        .unwrap();
    let logged = [output.stdout, output.stderr].concat();
    let tail = &logged[logged.len().saturating_sub(4000)..];
    let tail = String::from_utf8_lossy(tail);
    assert!(output.status.success(), "{tail}");
    assert_private("the app log", &logged, "everything is logged");
}

/// Every change ever made to the map stored under `dir`, uncompressed.
pub fn map_history(dir: &Path) -> Vec<u8> {
    let mut map = Automerge::new();
    for (path, content) in files(dir) {
        if path.extension() == Some(OsStr::new("am")) {
            // What Automerge writes starts so. A snapshot has the map's ID
            // before it.
            let start = content.windows(4).position(|b| b == b"\x85\x6f\x4a\x83");
            map.load_incremental(&content[start.unwrap()..]).unwrap();
        }
    }
    let changes = map.get_changes(&[]);
    let changes = changes
        .iter()
        .map(|change| format!("{:?}", change.decode()));
    changes.collect::<String>().into_bytes()
}

/// The in-memory network as one installation uses it, which keeps all that
/// this one sends.
#[derive(Clone)]
pub struct Tapped {
    transport: MemoryTransport,
    sent: Arc<Mutex<Vec<u8>>>,
}

impl Tapped {
    pub fn new(network: &MemoryNetwork) -> Self {
        Self {
            transport: network.transport(),
            sent: Arc::default(),
        }
    }

    pub fn sent(&self) -> Vec<u8> {
        self.sent.lock().unwrap().clone()
    }

    fn tap(&self, stream: BoxedStream) -> BoxedStream {
        Box::new(TappedStream {
            stream,
            sent: self.sent.clone(),
        })
    }
}

impl Transport for Tapped {
    fn listen<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<Listener>> {
        Box::pin(async move {
            let mut listener = self.transport.listen(map, nickname).await?;
            let address = listener.onion_addr().clone();
            let (accepted, incoming) = mpsc::channel(1);
            let tap = self.clone();
            tokio::spawn(async move {
                loop {
                    let stream = tokio::select! {
                        stream = listener.accept() => stream,
                        () = accepted.closed() => None,
                    };
                    let Some(stream) = stream else { break };
                    if accepted.send(tap.tap(stream)).await.is_err() {
                        break;
                    }
                }
            });
            Ok(Listener::new(address, incoming))
        })
    }

    fn dial<'a>(&'a self, map: MapId, to: &'a OnionAddr) -> BoxFuture<'a, io::Result<BoxedStream>> {
        Box::pin(async move { Ok(self.tap(self.transport.dial(map, to).await?)) })
    }

    fn forget<'a>(&'a self, map: MapId, nickname: &'a str) -> BoxFuture<'a, io::Result<()>> {
        self.transport.forget(map, nickname)
    }
}

struct TappedStream {
    stream: BoxedStream,
    sent: Arc<Mutex<Vec<u8>>>,
}

impl AsyncRead for TappedStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for TappedStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        let written = Pin::new(&mut this.stream).poll_write(cx, buf);
        if let Poll::Ready(Ok(count)) = written {
            this.sent.lock().unwrap().extend(&buf[..count]);
        }
        written
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_shutdown(cx)
    }
}

/// Prints whatever any crate traces, down to the lowest level. The app has no
/// such thing: it writes a few lines to its standard error. If it ever gets
/// one, this is what that could show.
#[derive(Default)]
struct LogAll {
    spans: AtomicU64,
}

impl tracing::Subscriber for LogAll {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, span: &Attributes<'_>) -> Id {
        span.record(&mut Printer);
        Id::from_u64(self.spans.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn record(&self, _: &Id, values: &Record<'_>) {
        values.record(&mut Printer);
    }

    fn event(&self, event: &Event<'_>) {
        event.record(&mut Printer);
    }

    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

struct Printer;

impl Visit for Printer {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        eprintln!("{field}: {value:?}");
    }
}
