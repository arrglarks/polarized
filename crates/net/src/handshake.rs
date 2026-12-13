//! The membership handshake (ADR 0006).
//!
//! ```text
//! D→L  Hello { proto_version, map_id, nonce_D, dialer_onion, dialed_onion }
//! L→D  Challenge { nonce_L, proof_L }          (or Unsupported { min, max })
//! D→L  Proof { proof_D }
//! L→D  Gate { tokens }                          (gated maps only)
//! D→L  Gate { tokens } | Refuse(Gate(reason))   (gated maps only)
//! D→L  Doc { epoch: Option<Epoch> }
//! L→D  Accept { epoch } | Refuse(EpochMismatch { epoch } | NoDocument | Gate(reason))
//! ```
//!
//! `K = HKDF-SHA256(ikm = secret, salt = map ID, info = "polarized/handshake/v1")`
//! and each proof is `HMAC-SHA256(K, role label ‖ transcript)`, where the
//! transcript is the version, the map ID, both nonces and both onion
//! addresses' public keys.
//!
//! A gated map (ADR 0014) speaks [`GATED_PROTO_VERSION`] and binds its
//! access policy into the key: `info = "polarized/handshake/v2/gated" ‖
//! policy bytes`, with the role labels `polarized/handshake/v2/gated/…`. So
//! members holding different policies fail the proofs. A listener answers
//! the other version with `Unsupported`. The listener proves first, and the epoch is only
//! exchanged after both proofs. Frames use the same `u32` length prefix as
//! [`PeerMsg`](crate::PeerMsg)s, capped at [`MAX_HANDSHAKE_FRAME`] bytes.
//!
//! After both proofs, a gated map's members show each other their gate
//! tokens (ADR 0014): the listener first, then the dialer once it has
//! let the listener in. Each side checks the other's through its
//! [`GateStep`], which this crate can't do itself (it never reaches ESI or
//! SSO), and refuses with a [`GateReason`] when none of the peer's
//! characters pass. `Gate` frames are capped at [`MAX_GATE_FRAME`] bytes.
//! A side with no token to show never shows an empty set: it ends the
//! handshake there ([`Refusal::NoGateTokens`] on its side), and the peer
//! sees an ordinary failed handshake.

use std::fmt;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use polarized_core::{AccessPolicy, Epoch, MapId};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};
use tokio::time::Instant;

use crate::framing::{decode_exact, write_frame};
use crate::{BoxFuture, FrameError, MAX_GATE_TOKEN_BYTES, MapSecret, OnionAddr};

/// The protocol version of ungated maps. Invite v1 and `proto_version` 1 go
/// together.
pub const PROTO_VERSION: u32 = 1;
/// The protocol version of gated maps (ADR 0014), which go with invite v2.
/// Revocation takes a later version.
pub const GATED_PROTO_VERSION: u32 = 2;
/// The whole handshake must finish within this, on both sides.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(30);
/// The largest frame body before `Accept`, except for `Gate` frames.
pub const MAX_HANDSHAKE_FRAME: usize = 512;
/// The most characters a member may have switched on for a gated map, each
/// with a gate token in its `Gate` frame. Switching on one more is refused.
pub const MAX_GATE_CHARACTERS: usize = 32;
/// The largest `Gate` frame body: room for a token of up to
/// [`MAX_GATE_TOKEN_BYTES`] for each of [`MAX_GATE_CHARACTERS`] characters.
/// Each token takes its bytes plus a 2-byte length; the message tag and the
/// list's length take at most 16 more.
pub const MAX_GATE_FRAME: usize = 16 + MAX_GATE_CHARACTERS * (2 + MAX_GATE_TOKEN_BYTES);
/// Handshakes a [`Gatekeeper`] runs at once before turning new ones away.
pub const MAX_PENDING_HANDSHAKES: usize = 8;
/// Consecutive failed handshakes a [`Gatekeeper`] allows before backing off.
pub const FAILURES_BEFORE_BACKOFF: u32 = 5;
/// The first backoff; it doubles with every further failure.
pub const FIRST_BACKOFF: Duration = Duration::from_secs(1);
/// The longest a [`Gatekeeper`] backs off for.
pub const MAX_BACKOFF: Duration = Duration::from_secs(60);

const HKDF_INFO: &[u8] = b"polarized/handshake/v1";
const LISTENER_LABEL: &[u8] = b"polarized/handshake/v1/listener";
const DIALER_LABEL: &[u8] = b"polarized/handshake/v1/dialer";
const GATED_HKDF_INFO: &[u8] = b"polarized/handshake/v2/gated";
const GATED_LISTENER_LABEL: &[u8] = b"polarized/handshake/v2/gated/listener";
const GATED_DIALER_LABEL: &[u8] = b"polarized/handshake/v2/gated/dialer";

type Nonce = [u8; 32];
type Proof = [u8; 32];

#[derive(Debug, Serialize, Deserialize)]
struct Hello {
    /// Must stay the first field: a listener reads it before the rest.
    proto_version: u32,
    map_id: MapId,
    nonce: Nonce,
    dialer_onion: OnionAddr,
    dialed_onion: OnionAddr,
}

#[derive(Debug, Serialize, Deserialize)]
enum ListenerMsg {
    Challenge { nonce: Nonce, proof: Proof },
    Unsupported { min: u32, max: u32 },
    Accept { epoch: Epoch },
    Refuse(RefuseReason),
    Gate { tokens: Vec<String> },
}

#[derive(Debug, Serialize, Deserialize)]
enum DialerMsg {
    Proof {
        proof: Proof,
    },
    Doc {
        epoch: Option<Epoch>,
    },
    Gate {
        tokens: Vec<String>,
    },
    /// Only ever `Gate(reason)`.
    Refuse(RefuseReason),
}

#[derive(Debug, Serialize, Deserialize)]
enum RefuseReason {
    /// Carries the listener's epoch so the dialer can tell who is stale.
    EpochMismatch {
        epoch: Epoch,
    },
    NoDocument,
    Gate(GateReason),
}

/// Why a gated map's member refused all of a peer's gate characters
/// (ADR 0014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateReason {
    /// Every gate token failed verification.
    BadToken,
    /// No character is in the map's access policy.
    NotAllowed,
    /// Some character couldn't be checked because ESI or CCP's keys couldn't
    /// be reached, and no recent check applied.
    Unverifiable,
}

impl fmt::Display for GateReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            GateReason::BadToken => "no gate token verified",
            GateReason::NotAllowed => "no character is in an allowed corporation or alliance",
            GateReason::Unverifiable => "the characters couldn't be checked with EVE's servers",
        })
    }
}

/// One side's part in a gated map's gate step, for one handshake: the
/// member's own gate tokens, and the check of the peer's. The runtime
/// implements it on top of ESI and SSO; this crate only moves the tokens.
pub trait GateStep: Send {
    /// This member's gate tokens, one per gate character that could get
    /// one. None ends the handshake with [`Refusal::NoGateTokens`] before
    /// any is shown.
    fn tokens(&mut self) -> BoxFuture<'_, Vec<String>>;

    /// Checks the peer's gate tokens: the IDs of the characters that pass,
    /// or why none does.
    fn check(&mut self, tokens: Vec<String>) -> BoxFuture<'_, Result<Vec<u64>, GateReason>>;
}

/// The gate step of a gated member that was given none: it has no tokens
/// to show and can't check any.
struct NoGate;

impl GateStep for NoGate {
    fn tokens(&mut self) -> BoxFuture<'_, Vec<String>> {
        Box::pin(async { Vec::new() })
    }

    fn check(&mut self, _: Vec<String>) -> BoxFuture<'_, Result<Vec<u64>, GateReason>> {
        Box::pin(async { Err(GateReason::Unverifiable) })
    }
}

/// What one member brings to every handshake in one map: the map ID, the
/// key derived from the map secret (and, for a gated map, its access
/// policy), the protocol version that goes with it, and its own onion
/// address there.
///
/// The secret itself isn't kept. `Debug` doesn't show the key.
#[derive(Clone)]
pub struct Membership {
    map_id: MapId,
    key: [u8; 32],
    proto_version: u32,
    onion_addr: OnionAddr,
}

impl fmt::Debug for Membership {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Membership")
            .field("map_id", &self.map_id)
            .field("proto_version", &self.proto_version)
            .field("onion_addr", &self.onion_addr)
            .finish_non_exhaustive()
    }
}

impl Membership {
    /// A member of an ungated map: [`PROTO_VERSION`] and the v1 key.
    pub fn new(map_id: MapId, secret: &MapSecret, onion_addr: OnionAddr) -> Self {
        Membership {
            map_id,
            key: derive_key(map_id, secret, &[HKDF_INFO]),
            proto_version: PROTO_VERSION,
            onion_addr,
        }
    }

    /// A member of a gated map with `policy`: [`GATED_PROTO_VERSION`] and a
    /// key that binds the policy.
    pub fn gated(
        map_id: MapId,
        secret: &MapSecret,
        policy: &AccessPolicy,
        onion_addr: OnionAddr,
    ) -> Self {
        Membership {
            map_id,
            key: derive_key(map_id, secret, &[GATED_HKDF_INFO, &policy.to_bytes()]),
            proto_version: GATED_PROTO_VERSION,
            onion_addr,
        }
    }

    /// [`Membership::gated`] if `policy` is `Some`, else [`Membership::new`].
    pub fn for_map(
        map_id: MapId,
        secret: &MapSecret,
        policy: Option<&AccessPolicy>,
        onion_addr: OnionAddr,
    ) -> Self {
        match policy {
            Some(policy) => Self::gated(map_id, secret, policy, onion_addr),
            None => Self::new(map_id, secret, onion_addr),
        }
    }

    /// The protocol version this member speaks: [`GATED_PROTO_VERSION`] for
    /// a gated map, else [`PROTO_VERSION`].
    pub fn proto_version(&self) -> u32 {
        self.proto_version
    }

    fn is_gated(&self) -> bool {
        self.proto_version == GATED_PROTO_VERSION
    }

    fn listener_label(&self) -> &'static [u8] {
        if self.is_gated() {
            GATED_LISTENER_LABEL
        } else {
            LISTENER_LABEL
        }
    }

    fn dialer_label(&self) -> &'static [u8] {
        if self.is_gated() {
            GATED_DIALER_LABEL
        } else {
            DIALER_LABEL
        }
    }

    pub fn map_id(&self) -> MapId {
        self.map_id
    }

    /// This member's own address in the map.
    pub fn onion_addr(&self) -> &OnionAddr {
        &self.onion_addr
    }

    fn mac(&self, label: &[u8], t: &Transcript<'_>) -> Hmac<Sha256> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.key)
            .expect("HMAC takes any key length");
        mac.update(label);
        mac.update(&t.version.to_be_bytes());
        mac.update(&t.map_id.0);
        mac.update(t.nonce_d);
        mac.update(t.nonce_l);
        mac.update(&t.dialer.public_key());
        mac.update(&t.dialed.public_key());
        mac
    }

    fn prove(&self, label: &[u8], t: &Transcript<'_>) -> Proof {
        self.mac(label, t).finalize().into_bytes().into()
    }

    /// Constant time.
    fn verify(&self, label: &[u8], t: &Transcript<'_>, proof: &Proof) -> bool {
        self.mac(label, t).verify_slice(proof).is_ok()
    }
}

fn derive_key(map_id: MapId, secret: &MapSecret, info: &[&[u8]]) -> [u8; 32] {
    let mut key = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&map_id.0), &secret.0)
        .expand_multi_info(info, &mut key)
        .expect("32 bytes is a valid HKDF-SHA256 length");
    key
}

struct Transcript<'a> {
    version: u32,
    map_id: MapId,
    nonce_d: &'a Nonce,
    nonce_l: &'a Nonce,
    dialer: &'a OnionAddr,
    /// The address the dialer meant to reach, so a relay can't pass proofs on.
    dialed: &'a OnionAddr,
}

/// A finished handshake: the stream now carries [`PeerMsg`](crate::PeerMsg)s.
#[derive(Debug)]
pub struct Accepted<S> {
    pub stream: S,
    /// The peer's onion address: the one dialed, or the one a dialer claimed
    /// (covered by its proof, but not otherwise verified).
    pub peer: OnionAddr,
    /// The epoch both sides are on now. A side that had none adopts it.
    pub epoch: Epoch,
    /// In a gated map, the peer's gate characters that passed this side's
    /// check (at least one). Empty in an ungated map.
    pub passing: Vec<u64>,
}

/// Why two members who both proved membership won't sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Neither side has a document yet.
    NoDocument,
    /// The two sides are on different epochs.
    EpochMismatch { ours: Epoch, theirs: Epoch },
    /// The peer refused every one of this member's gate characters.
    GateRefusedUs(GateReason),
    /// This member refused every one of the peer's gate characters.
    GateRefusedPeer(GateReason),
    /// This member had no gate token to show, so it ended the handshake
    /// before showing any. The peer isn't told why.
    NoGateTokens,
}

impl Refusal {
    /// True if our epoch is the older one (lower `seq`). Equal `seq` with a
    /// different `id` makes neither side stale (until M4's winner rule).
    pub fn we_are_stale(&self) -> bool {
        matches!(self, Refusal::EpochMismatch { ours, theirs } if ours.seq < theirs.seq)
    }
}

/// Why a handshake didn't end in `Accept`. Either way, drop the stream.
#[derive(Debug)]
pub enum HandshakeError {
    /// Reading or writing a frame failed: the stream broke or closed, a
    /// frame was too large, or a message didn't decode or came out of turn.
    Frame(FrameError),
    /// The handshake didn't finish within [`HANDSHAKE_TIMEOUT`].
    TimedOut,
    /// The [`Gatekeeper`] has too many handshakes running or is backing off.
    Busy,
    /// The peer's proof is wrong: it doesn't hold the map's secret, or a
    /// relay sits in between.
    BadProof,
    /// The dialer asked for another map.
    WrongMap,
    /// The dialer meant to reach another address (a relay forwarded it).
    WrongAddress,
    /// The dialer speaks a protocol version we don't; we told it ours.
    UnsupportedVersion(u32),
    /// The listener doesn't speak our version; it supports `min..=max`.
    Unsupported { min: u32, max: u32 },
    /// Both proved membership, but won't sync.
    Refused { peer: OnionAddr, refusal: Refusal },
}

impl fmt::Display for HandshakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HandshakeError::Frame(e) => e.fmt(f),
            HandshakeError::TimedOut => f.write_str("the handshake timed out"),
            HandshakeError::Busy => f.write_str("too many handshakes; try again later"),
            HandshakeError::BadProof => f.write_str("the peer couldn't prove it's a member"),
            HandshakeError::WrongMap => f.write_str("the peer asked for another map"),
            HandshakeError::WrongAddress => f.write_str("the peer meant to reach another address"),
            HandshakeError::UnsupportedVersion(v) => {
                write!(f, "the peer speaks protocol version {v}, which we don't")
            }
            HandshakeError::Unsupported { min, max } => {
                write!(f, "the peer only speaks protocol versions {min} to {max}")
            }
            HandshakeError::Refused { refusal, .. } => match refusal {
                Refusal::NoDocument => f.write_str("neither side has the map yet"),
                Refusal::EpochMismatch { .. } => f.write_str("the peer is on another epoch"),
                Refusal::GateRefusedUs(reason) => {
                    write!(f, "the peer refused our gate characters: {reason}")
                }
                Refusal::GateRefusedPeer(reason) => {
                    write!(f, "we refused the peer's gate characters: {reason}")
                }
                Refusal::NoGateTokens => f.write_str("we had no gate token to show"),
            },
        }
    }
}

impl std::error::Error for HandshakeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            HandshakeError::Frame(e) => Some(e),
            _ => None,
        }
    }
}

impl From<FrameError> for HandshakeError {
    fn from(e: FrameError) -> Self {
        HandshakeError::Frame(e)
    }
}

fn nonce() -> Nonce {
    let mut n = [0u8; 32];
    getrandom::fill(&mut n).expect("the OS random number generator works");
    n
}

fn unexpected() -> HandshakeError {
    HandshakeError::Frame(FrameError::Malformed)
}

/// Reads one pre-auth frame body, refusing anything over
/// [`MAX_HANDSHAKE_FRAME`] before reading it.
async fn read_small<S: AsyncRead + Unpin>(s: &mut S) -> Result<Vec<u8>, HandshakeError> {
    read_body(s, MAX_HANDSHAKE_FRAME).await
}

/// Reads one frame body, refusing anything over `max` before reading it.
async fn read_body<S: AsyncRead + Unpin>(s: &mut S, max: usize) -> Result<Vec<u8>, HandshakeError> {
    let eof_is_closed = |e: io::Error| match e.kind() {
        io::ErrorKind::UnexpectedEof => FrameError::Closed,
        _ => FrameError::Io(e),
    };
    let mut header = [0u8; 4];
    s.read_exact(&mut header).await.map_err(eof_is_closed)?;
    let len = u32::from_be_bytes(header) as usize;
    if len > max {
        return Err(FrameError::TooLarge { len, max }.into());
    }
    if len == 0 {
        return Err(unexpected());
    }
    let mut body = vec![0u8; len];
    s.read_exact(&mut body).await.map_err(eof_is_closed)?;
    Ok(body)
}

async fn read_msg<S, T>(s: &mut S) -> Result<T, HandshakeError>
where
    S: AsyncRead + Unpin,
    T: for<'de> Deserialize<'de>,
{
    Ok(decode_exact(&read_small(s).await?)?)
}

/// Reads one message that may be a `Gate` frame: only after both proofs.
async fn read_gate_msg<S, T>(s: &mut S) -> Result<T, HandshakeError>
where
    S: AsyncRead + Unpin,
    T: for<'de> Deserialize<'de>,
{
    Ok(decode_exact(&read_body(s, MAX_GATE_FRAME).await?)?)
}

async fn send<S, T>(s: &mut S, msg: &T) -> Result<(), HandshakeError>
where
    S: AsyncWrite + Unpin,
    T: Serialize,
{
    let body = postcard::to_allocvec(msg).map_err(|_| unexpected())?;
    debug_assert!(body.len() <= MAX_HANDSHAKE_FRAME);
    Ok(write_frame(s, &body).await?)
}

/// This member's gate tokens for a handshake with `peer`, or
/// [`Refusal::NoGateTokens`] if it has none to show.
async fn own_tokens(
    gate: &mut dyn GateStep,
    peer: OnionAddr,
) -> Result<Vec<String>, HandshakeError> {
    let tokens = gate.tokens().await;
    if tokens.is_empty() {
        return Err(HandshakeError::Refused {
            peer,
            refusal: Refusal::NoGateTokens,
        });
    }
    Ok(tokens)
}

/// Sends this member's gate tokens. More than [`MAX_GATE_CHARACTERS`]
/// tokens, or a frame over [`MAX_GATE_FRAME`], fails the handshake rather
/// than leave any token out.
async fn send_gate<S, T>(
    s: &mut S,
    tokens: Vec<String>,
    msg: impl Fn(Vec<String>) -> T,
) -> Result<(), HandshakeError>
where
    S: AsyncWrite + Unpin,
    T: Serialize,
{
    if tokens.len() > MAX_GATE_CHARACTERS {
        let (len, max) = (tokens.len(), MAX_GATE_CHARACTERS);
        return Err(FrameError::TooLarge { len, max }.into());
    }
    let body = postcard::to_allocvec(&msg(tokens)).map_err(|_| unexpected())?;
    if body.len() > MAX_GATE_FRAME {
        let (len, max) = (body.len(), MAX_GATE_FRAME);
        return Err(FrameError::TooLarge { len, max }.into());
    }
    Ok(write_frame(s, &body).await?)
}

/// Runs the dialer's side of the handshake on a stream to `peer`, within
/// [`HANDSHAKE_TIMEOUT`]. `epoch` is `None` for a joiner with an empty
/// document.
///
/// For an ungated map; a gated member uses [`dial_gated`]. (Given a gated
/// membership, it has no gate token to show, so it lets no peer in.)
pub async fn dial<S>(
    stream: S,
    me: &Membership,
    peer: &OnionAddr,
    epoch: Option<Epoch>,
) -> Result<Accepted<S>, HandshakeError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    dial_gated(stream, me, peer, epoch, &mut NoGate).await
}

/// [`dial`] for a gated map's member, with `gate` for the gate step. An
/// ungated membership never uses `gate`.
pub async fn dial_gated<S>(
    stream: S,
    me: &Membership,
    peer: &OnionAddr,
    epoch: Option<Epoch>,
    gate: &mut dyn GateStep,
) -> Result<Accepted<S>, HandshakeError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    tokio::time::timeout(HANDSHAKE_TIMEOUT, dial_inner(stream, me, peer, epoch, gate))
        .await
        .unwrap_or(Err(HandshakeError::TimedOut))
}

async fn dial_inner<S>(
    mut stream: S,
    me: &Membership,
    peer: &OnionAddr,
    epoch: Option<Epoch>,
    gate: &mut dyn GateStep,
) -> Result<Accepted<S>, HandshakeError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let nonce_d = nonce();
    let hello = Hello {
        proto_version: me.proto_version,
        map_id: me.map_id,
        nonce: nonce_d,
        dialer_onion: me.onion_addr.clone(),
        dialed_onion: peer.clone(),
    };
    send(&mut stream, &hello).await?;

    let nonce_l = match read_msg(&mut stream).await? {
        ListenerMsg::Challenge { nonce, proof } => {
            let t = transcript(me, &hello, &nonce);
            if !me.verify(me.listener_label(), &t, &proof) {
                return Err(HandshakeError::BadProof);
            }
            nonce
        }
        ListenerMsg::Unsupported { min, max } => {
            return Err(HandshakeError::Unsupported { min, max });
        }
        _ => return Err(unexpected()),
    };
    let proof = me.prove(me.dialer_label(), &transcript(me, &hello, &nonce_l));
    send(&mut stream, &DialerMsg::Proof { proof }).await?;

    let mut passing = Vec::new();
    if me.is_gated() {
        // The listener only sends this once it has checked our proof.
        let ListenerMsg::Gate { tokens } = read_gate_msg(&mut stream).await? else {
            return Err(unexpected());
        };
        match gate.check(tokens).await {
            Ok(ids) => passing = ids,
            Err(reason) => {
                let refuse = DialerMsg::Refuse(RefuseReason::Gate(reason));
                send(&mut stream, &refuse).await?;
                return Err(HandshakeError::Refused {
                    peer: peer.clone(),
                    refusal: Refusal::GateRefusedPeer(reason),
                });
            }
        }
        let tokens = own_tokens(gate, peer.clone()).await?;
        send_gate(&mut stream, tokens, |tokens| DialerMsg::Gate { tokens }).await?;
    }
    send(&mut stream, &DialerMsg::Doc { epoch }).await?;

    let refusal = match read_msg(&mut stream).await? {
        ListenerMsg::Accept { epoch: agreed } => {
            if epoch.is_some_and(|ours| ours != agreed) {
                return Err(unexpected());
            }
            return Ok(Accepted {
                stream,
                peer: peer.clone(),
                epoch: agreed,
                passing,
            });
        }
        ListenerMsg::Refuse(RefuseReason::Gate(reason)) if me.is_gated() => {
            Refusal::GateRefusedUs(reason)
        }
        ListenerMsg::Refuse(RefuseReason::NoDocument) if epoch.is_none() => Refusal::NoDocument,
        ListenerMsg::Refuse(RefuseReason::EpochMismatch { epoch: theirs }) => match epoch {
            Some(ours) if ours != theirs => Refusal::EpochMismatch { ours, theirs },
            _ => return Err(unexpected()),
        },
        _ => return Err(unexpected()),
    };
    Err(HandshakeError::Refused {
        peer: peer.clone(),
        refusal,
    })
}

fn transcript<'a>(me: &Membership, hello: &'a Hello, nonce_l: &'a Nonce) -> Transcript<'a> {
    Transcript {
        version: hello.proto_version,
        map_id: me.map_id,
        nonce_d: &hello.nonce,
        nonce_l,
        dialer: &hello.dialer_onion,
        dialed: &hello.dialed_onion,
    }
}

/// The listener's side of the handshake for one map's onion service, with
/// that service's limits: at most [`MAX_PENDING_HANDSHAKES`] at once, and
/// after [`FAILURES_BEFORE_BACKOFF`] failures in a row, new handshakes are
/// turned away for [`FIRST_BACKOFF`], doubling up to [`MAX_BACKOFF`], until
/// one succeeds.
///
/// Failures are anything that shows the dialer isn't a member (bad proof,
/// wrong map or address, garbage, hanging up), and Hellos with a protocol
/// version we don't speak: they are answered before auth, so they are
/// rate limited like the rest. Timeouts aren't counted: the concurrency
/// limit already bounds stalled handshakes.
#[derive(Debug)]
pub struct Gatekeeper {
    me: Membership,
    state: Arc<Mutex<GateState>>,
}

#[derive(Debug, Default)]
struct GateState {
    pending: usize,
    failures: u32,
    closed_until: Option<Instant>,
}

/// One admitted handshake; frees its slot when dropped.
struct Admission(Arc<Mutex<GateState>>);

impl Admission {
    fn finish(self, outcome: &Result<impl Sized, HandshakeError>) {
        let mut state = lock(&self.0);
        match outcome {
            Ok(_) | Err(HandshakeError::Refused { .. }) => {
                state.failures = 0;
                state.closed_until = None;
            }
            Err(HandshakeError::TimedOut) => {}
            Err(_) => {
                state.failures = state.failures.saturating_add(1);
                if let Some(extra) = state.failures.checked_sub(FAILURES_BEFORE_BACKOFF) {
                    let backoff = FIRST_BACKOFF
                        .checked_mul(1u32.checked_shl(extra).unwrap_or(u32::MAX))
                        .map_or(MAX_BACKOFF, |d| d.min(MAX_BACKOFF));
                    state.closed_until = Some(Instant::now() + backoff);
                }
            }
        }
    }
}

impl Drop for Admission {
    fn drop(&mut self) {
        lock(&self.0).pending -= 1;
    }
}

fn lock(state: &Mutex<GateState>) -> std::sync::MutexGuard<'_, GateState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

impl Gatekeeper {
    pub fn new(me: Membership) -> Self {
        Gatekeeper {
            me,
            state: Arc::default(),
        }
    }

    pub fn membership(&self) -> &Membership {
        &self.me
    }

    fn admit(&self) -> Option<Admission> {
        let mut state = lock(&self.state);
        if state.pending >= MAX_PENDING_HANDSHAKES
            || state.closed_until.is_some_and(|t| Instant::now() < t)
        {
            return None;
        }
        state.pending += 1;
        Some(Admission(self.state.clone()))
    }

    /// Runs the listener's side of the handshake on an incoming stream,
    /// within [`HANDSHAKE_TIMEOUT`]. `epoch` is `None` while this member's
    /// document is still empty. Returns [`HandshakeError::Busy`] at once
    /// (dropping the stream) when over the limits.
    ///
    /// For an ungated map; a gated member uses
    /// [`accept_gated`](Self::accept_gated). (Given a gated membership, it
    /// has no gate token to show, so it lets no peer in.)
    pub async fn accept<S>(
        &self,
        stream: S,
        epoch: Option<Epoch>,
    ) -> Result<Accepted<S>, HandshakeError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        self.accept_gated(stream, epoch, &mut NoGate).await
    }

    /// [`accept`](Self::accept) for a gated map's member, with `gate` for
    /// the gate step. An ungated membership never uses `gate`. A gate
    /// refusal, either way, comes after both proofs, so like any
    /// [`HandshakeError::Refused`] it doesn't count towards backing off.
    pub async fn accept_gated<S>(
        &self,
        stream: S,
        epoch: Option<Epoch>,
        gate: &mut dyn GateStep,
    ) -> Result<Accepted<S>, HandshakeError>
    where
        S: AsyncRead + AsyncWrite + Unpin,
    {
        let Some(admission) = self.admit() else {
            return Err(HandshakeError::Busy);
        };
        let outcome =
            tokio::time::timeout(HANDSHAKE_TIMEOUT, listen(stream, &self.me, epoch, gate))
                .await
                .unwrap_or(Err(HandshakeError::TimedOut));
        admission.finish(&outcome);
        outcome
    }
}

async fn listen<S>(
    mut stream: S,
    me: &Membership,
    epoch: Option<Epoch>,
    gate: &mut dyn GateStep,
) -> Result<Accepted<S>, HandshakeError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let body = read_small(&mut stream).await?;
    let version = postcard::take_from_bytes::<u32>(&body)
        .map_err(|_| unexpected())?
        .0;
    // Only the version that matches this map's gating (ADR 0006 amendment).
    if version != me.proto_version {
        let reply = ListenerMsg::Unsupported {
            min: me.proto_version,
            max: me.proto_version,
        };
        send(&mut stream, &reply).await?;
        return Err(HandshakeError::UnsupportedVersion(version));
    }
    let hello: Hello = decode_exact(&body)?;
    if hello.map_id != me.map_id {
        return Err(HandshakeError::WrongMap);
    }
    if hello.dialed_onion != me.onion_addr {
        return Err(HandshakeError::WrongAddress);
    }

    let nonce_l = nonce();
    let t = transcript(me, &hello, &nonce_l);
    let proof = me.prove(me.listener_label(), &t);
    send(
        &mut stream,
        &ListenerMsg::Challenge {
            nonce: nonce_l,
            proof,
        },
    )
    .await?;

    let DialerMsg::Proof { proof } = read_msg(&mut stream).await? else {
        return Err(unexpected());
    };
    if !me.verify(me.dialer_label(), &t, &proof) {
        return Err(HandshakeError::BadProof);
    }
    let peer = hello.dialer_onion;

    let mut passing = Vec::new();
    if me.is_gated() {
        let tokens = own_tokens(gate, peer.clone()).await?;
        send_gate(&mut stream, tokens, |tokens| ListenerMsg::Gate { tokens }).await?;
        let tokens = match read_gate_msg(&mut stream).await? {
            DialerMsg::Gate { tokens } => tokens,
            DialerMsg::Refuse(RefuseReason::Gate(reason)) => {
                return Err(HandshakeError::Refused {
                    peer,
                    refusal: Refusal::GateRefusedUs(reason),
                });
            }
            _ => return Err(unexpected()),
        };
        match gate.check(tokens).await {
            Ok(ids) => passing = ids,
            Err(reason) => {
                send(
                    &mut stream,
                    &ListenerMsg::Refuse(RefuseReason::Gate(reason)),
                )
                .await?;
                return Err(HandshakeError::Refused {
                    peer,
                    refusal: Refusal::GateRefusedPeer(reason),
                });
            }
        }
    }
    let DialerMsg::Doc { epoch: theirs } = read_msg(&mut stream).await? else {
        return Err(unexpected());
    };

    let (agreed, refusal) = match (epoch, theirs) {
        (None, None) => (None, Some((RefuseReason::NoDocument, Refusal::NoDocument))),
        (Some(e), None) | (None, Some(e)) => (Some(e), None),
        (Some(ours), Some(theirs)) if ours == theirs => (Some(ours), None),
        (Some(ours), Some(theirs)) => (
            None,
            Some((
                RefuseReason::EpochMismatch { epoch: ours },
                Refusal::EpochMismatch { ours, theirs },
            )),
        ),
    };
    if let Some((reason, refusal)) = refusal {
        send(&mut stream, &ListenerMsg::Refuse(reason)).await?;
        return Err(HandshakeError::Refused { peer, refusal });
    }
    let epoch = agreed.expect("agreed unless refused");
    send(&mut stream, &ListenerMsg::Accept { epoch }).await?;
    Ok(Accepted {
        stream,
        peer,
        epoch,
        passing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    const MAP: MapId = MapId([1; 16]);

    fn member(n: u8) -> Membership {
        Membership::new(
            MAP,
            &MapSecret([2; 32]),
            OnionAddr::from_public_key([n; 32]),
        )
    }

    #[test]
    fn the_key_is_hkdf_of_the_secret_salted_with_the_map_id() {
        let a = Membership::new(
            MAP,
            &MapSecret([2; 32]),
            OnionAddr::from_public_key([1; 32]),
        );
        let other_map = Membership::new(
            MapId([3; 16]),
            &MapSecret([2; 32]),
            OnionAddr::from_public_key([1; 32]),
        );
        let mut expected = [0u8; 32];
        Hkdf::<Sha256>::new(Some(&[1; 16]), &[2; 32])
            .expand(b"polarized/handshake/v1", &mut expected)
            .unwrap();
        assert_eq!(a.key, expected);
        assert_ne!(a.key, other_map.key);
        assert!(!format!("{a:?}").contains("key"));
    }

    #[test]
    fn a_gated_key_is_hkdf_with_the_policy_bytes_after_the_v2_info() {
        let policy = AccessPolicy::new(vec![98_000_001], vec![99_000_001]).unwrap();
        let addr = OnionAddr::from_public_key([1; 32]);
        let gated = Membership::gated(MAP, &MapSecret([2; 32]), &policy, addr.clone());
        let mut info = b"polarized/handshake/v2/gated".to_vec();
        info.extend_from_slice(&[1, 0x05, 0xd7, 0x5c, 0x81, 1, 0x05, 0xe6, 0x9e, 0xc1]);
        let mut expected = [0u8; 32];
        Hkdf::<Sha256>::new(Some(&[1; 16]), &[2; 32])
            .expand(&info, &mut expected)
            .unwrap();
        assert_eq!(gated.key, expected);
        assert_eq!(gated.proto_version(), GATED_PROTO_VERSION);
        assert_eq!(
            gated.listener_label(),
            b"polarized/handshake/v2/gated/listener"
        );
        assert_eq!(gated.dialer_label(), b"polarized/handshake/v2/gated/dialer");
        let ungated = Membership::new(MAP, &MapSecret([2; 32]), addr);
        assert_eq!(ungated.proto_version(), PROTO_VERSION);
        assert_ne!(gated.key, ungated.key);
    }

    /// Someone holding a gated invite stripped back to v1 has the v1 key.
    /// Even speaking version 2, it fails the listener's proof, and the
    /// listener closes without a reason.
    #[tokio::test]
    async fn a_stripped_invite_fails_the_secret_proof() {
        let policy = AccessPolicy::new(vec![98_000_001], vec![]).unwrap();
        let listener = Membership::gated(
            MAP,
            &MapSecret([2; 32]),
            &policy,
            OnionAddr::from_public_key([2; 32]),
        );
        let mut stripped = member(1);
        stripped.proto_version = GATED_PROTO_VERSION;
        let (d, l) = duplex(4096);
        let gatekeeper = Gatekeeper::new(listener.clone());
        let e = Epoch {
            seq: 1,
            id: [0; 16],
        };
        let (dialed, accepted) = tokio::join!(
            dial(d, &stripped, listener.onion_addr(), Some(e)),
            gatekeeper.accept(l, Some(e)),
        );
        assert!(
            matches!(dialed, Err(HandshakeError::BadProof)),
            "{dialed:?}"
        );
        assert!(
            matches!(accepted, Err(HandshakeError::Frame(FrameError::Closed))),
            "{accepted:?}"
        );
    }

    #[test]
    fn hello_fits_the_pre_auth_cap() {
        let hello = Hello {
            proto_version: PROTO_VERSION,
            map_id: MAP,
            nonce: [0xff; 32],
            dialer_onion: OnionAddr::from_public_key([1; 32]),
            dialed_onion: OnionAddr::from_public_key([2; 32]),
        };
        assert!(postcard::to_allocvec(&hello).unwrap().len() <= MAX_HANDSHAKE_FRAME);
    }

    /// A relay that rewrites `dialed_onion` to the real listener's address
    /// gets past the listener's address check, but then the dialer's
    /// transcript (with the relay's address) doesn't match the listener's
    /// proof.
    #[tokio::test]
    async fn a_relay_that_rewrites_the_dialed_address_fails_on_the_proof() {
        let (a, b) = (member(1), member(2));
        let relay = OnionAddr::from_public_key([3; 32]);
        let (a_side, mut relay_from_a) = duplex(4096);
        let (mut relay_to_b, b_side) = duplex(4096);
        let gatekeeper = Gatekeeper::new(b.clone());

        let relay_task = async {
            let mut hello: Hello = read_msg(&mut relay_from_a).await.unwrap();
            hello.dialed_onion = b.onion_addr.clone();
            send(&mut relay_to_b, &hello).await.unwrap();
            let challenge: ListenerMsg = read_msg(&mut relay_to_b).await.unwrap();
            send(&mut relay_from_a, &challenge).await.unwrap();
            // Pass on whatever A sends next.
            if let Ok(msg) = read_msg::<_, DialerMsg>(&mut relay_from_a).await {
                let _ = send(&mut relay_to_b, &msg).await;
            }
            drop((relay_from_a, relay_to_b));
        };
        let (dialed, accepted, ()) = tokio::join!(
            dial(
                a_side,
                &a,
                &relay,
                Some(Epoch {
                    seq: 1,
                    id: [0; 16]
                })
            ),
            gatekeeper.accept(
                b_side,
                Some(Epoch {
                    seq: 1,
                    id: [0; 16]
                })
            ),
            relay_task,
        );
        assert!(
            matches!(dialed, Err(HandshakeError::BadProof)),
            "{dialed:?}"
        );
        assert!(accepted.is_err());
    }

    /// A dialer that skips checking the listener's proof and sends a made-up
    /// one of its own is caught by the listener.
    #[tokio::test]
    async fn the_listener_checks_the_dialers_proof() {
        let b = member(2);
        let (mut d, l) = duplex(4096);
        let gatekeeper = Gatekeeper::new(b.clone());
        let dialer = async {
            let hello = Hello {
                proto_version: PROTO_VERSION,
                map_id: MAP,
                nonce: [5; 32],
                dialer_onion: OnionAddr::from_public_key([1; 32]),
                dialed_onion: b.onion_addr.clone(),
            };
            send(&mut d, &hello).await.unwrap();
            let _: ListenerMsg = read_msg(&mut d).await.unwrap();
            send(&mut d, &DialerMsg::Proof { proof: [0; 32] })
                .await
                .unwrap();
            send(&mut d, &DialerMsg::Doc { epoch: None }).await.unwrap();
            let mut rest = Vec::new();
            d.read_to_end(&mut rest).await.unwrap();
            rest
        };
        let (accepted, rest) = tokio::join!(
            gatekeeper.accept(
                l,
                Some(Epoch {
                    seq: 1,
                    id: [0; 16]
                })
            ),
            dialer
        );
        assert!(
            matches!(accepted, Err(HandshakeError::BadProof)),
            "{accepted:?}"
        );
        assert!(rest.is_empty(), "closed without a reason");
    }
}
