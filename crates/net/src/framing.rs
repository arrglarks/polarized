//! Framing of peer messages after `Accept` (`proto_version` 10 to 12).
//!
//! Each frame is a big-endian `u32` body length, then the body: a postcard
//! encoded [`PeerMsg`]. Every incoming frame is untrusted (security invariant
//! 5): the size cap depends on the message type and is checked from the
//! header and the type byte, before the rest of the body is buffered. An
//! oversized frame, an unknown type or anything that doesn't decode exactly is
//! an error, after which the caller closes the stream.

use std::fmt;
use std::io;

use polarized_core::{Kill, SystemId};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::GateReason;
use crate::handshake::MAX_ROLES_FRAME;

/// The largest Automerge sync message (Automerge may send the whole document
/// in one message).
pub const MAX_SYNC_BYTES: usize = 4 * 1024 * 1024;
/// The most one member's characters take in an [`OnlineEntry`], encoded.
pub const MAX_PRESENCE_BYTES: usize = 4 * 1024;
/// The largest frame body carrying a [`PeerMsg::Online`].
pub const MAX_ONLINE_FRAME: usize = 32 * 1024;
/// How many entries a [`PeerMsg::Online`] holds at most.
pub const MAX_ONLINE_ENTRIES: usize = 100;
/// Type byte, plus at most 5 bytes of varint length, plus the bytes.
const MAX_SYNC_FRAME: usize = 1 + 5 + MAX_SYNC_BYTES;
/// The largest gate token in a [`PeerMsg::GateToken`]. EVE SSO's tokens
/// are 1–2 KB.
pub const MAX_GATE_TOKEN_BYTES: usize = 8 * 1024;
/// Type byte, 2 bytes of varint length, and the token.
const MAX_GATE_TOKEN_FRAME: usize = 1 + 2 + MAX_GATE_TOKEN_BYTES;
/// Type byte and a `u64` varint.
const MAX_GATE_FORGET_FRAME: usize = 1 + 10;

/// The largest frame body carrying a [`PeerMsg::GateDrop`].
const MAX_GATE_DROP_FRAME: usize = 16;
/// A [`PeerMsg::Surplus`] is its type byte alone.
const MAX_SURPLUS_FRAME: usize = 1;
/// The largest frame body carrying a [`PeerMsg::Kills`]. A kill takes 23
/// bytes or so and 37 at most, so [`MAX_KILLS_PER_MESSAGE`] always fit.
pub const MAX_KILLS_FRAME: usize = 8 * 1024;
/// How many kills a [`PeerMsg::Kills`] holds at most.
pub const MAX_KILLS_PER_MESSAGE: usize = 200;

const TAG_SYNC: u8 = 0;
const TAG_ONLINE: u8 = 1;
const TAG_GATE_DROP: u8 = 2;
const TAG_GATE_TOKEN: u8 = 3;
const TAG_GATE_FORGET: u8 = 4;
const TAG_ROLES: u8 = 5;
const TAG_KILLS: u8 = 6;
const TAG_SURPLUS: u8 = 7;

/// A message between two members after the handshake.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PeerMsg {
    /// An Automerge sync message, at most [`MAX_SYNC_BYTES`].
    Sync(Vec<u8>),
    /// What the sender knows of the members online in the map, itself
    /// included, that is news to the receiver (ADR 0022). At most
    /// [`MAX_ONLINE_ENTRIES`] and [`MAX_ONLINE_FRAME`] encoded; a longer list
    /// takes several messages. Rate limiting is the caller's job.
    Online(Vec<OnlineEntry>),
    /// In a gated map, none of the receiver's gate characters pass any more
    /// (ADR 0014): the sender closes the session after this.
    GateDrop(GateReason),
    /// Gated maps only: a gate token for one of the sender's gate
    /// characters, renewing that character's token or adding a character
    /// just switched on (ADR 0014). At most [`MAX_GATE_TOKEN_BYTES`].
    GateToken { token: String },
    /// Gated maps only: the sender switched `character_id` off.
    GateForget { character_id: u64 },
    /// Gated maps with an owner key only (ADR 0018): every signed
    /// snapshot the sender keeps, each as `polarized_core::Snapshot`'s
    /// bytes, sent when they change. At most
    /// [`MAX_ROLES_FRAME`](crate::MAX_ROLES_FRAME) encoded.
    Roles { entries: Vec<Vec<u8>> },
    /// Kills from zKillboard, and how far its feed has been read (ADR 0019,
    /// ADR 0020). At most [`MAX_KILLS_PER_MESSAGE`] and [`MAX_KILLS_FRAME`]
    /// encoded. Rate limiting is the caller's job.
    Kills(KillNews),
    /// The sender has more sessions than it keeps, and closes this one after
    /// this message (ADR 0022). It is still online.
    Surplus,
}

/// What one member passes on to another of zKillboard's feed (ADR 0019).
/// None of it is checked: any member can make it up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KillNews {
    /// Kills the sender hasn't sent or got from the receiver yet. Empty when
    /// only the number is news.
    pub kills: Vec<Kill>,
    /// The highest number of the feed the sender knows has been read, if it
    /// is news. The kills read up to it are in this message or came before.
    pub number: Option<u64>,
}

/// One member on the online list (ADR 0022): what the sender last heard of
/// it, from the member itself or passed on. Only the sender's own entry is
/// proven to be from the member it is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnlineEntry {
    /// The member's onion service key: its address
    /// ([`OnionAddr::from_public_key`](crate::OnionAddr::from_public_key)).
    /// Whether a service with it exists only shows on dialing.
    pub member: [u8; 32],
    /// How long ago the member made the snapshot, in milliseconds, when this
    /// was sent. No wall-clock time: clocks differ.
    pub age_ms: u32,
    pub snapshot: PresenceSnapshot,
}

/// A member's presence (Decide: presence, #30), as the member itself made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceSnapshot {
    /// Higher each time the member starts. With [`seq`](Self::seq) it tells
    /// which of two of the member's snapshots is newer, whichever way they
    /// came.
    pub run: u64,
    /// Counts up with every snapshot of the same run.
    pub seq: u64,
    pub presence: Presence,
}

/// Whether a member is there, and its characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Presence {
    /// All the characters it has switched on for the map; none for an
    /// always-on member, say. At most [`MAX_PRESENCE_BYTES`] encoded.
    Online(Vec<CharacterPresence>),
    /// It quit, left the map, or disconnected from it.
    Gone,
}

/// How many bytes `characters` take in an [`OnlineEntry`].
pub fn presence_bytes(characters: &[CharacterPresence]) -> usize {
    postcard::to_allocvec(characters).map_or(usize::MAX, |bytes| bytes.len())
}

impl OnlineEntry {
    /// How many bytes it takes in a [`PeerMsg::Online`].
    pub fn encoded_len(&self) -> usize {
        postcard::to_allocvec(self).map_or(usize::MAX, |bytes| bytes.len())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterPresence {
    pub character_id: u64,
    pub name: String,
    pub online: bool,
    /// The system it is in. Only known while online.
    pub system: Reported<SystemId>,
    /// The ship it flies. Only known while online.
    pub ship: Reported<Ship>,
}

/// One part of a character's presence, as its member reports it (#401).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reported<T> {
    Known(T),
    /// Not known yet, or the character is offline.
    Unknown,
    /// The character's member doesn't show it in this map: its presence
    /// shown says so. The value itself is never sent.
    Hidden,
}

impl<T> Reported<T> {
    /// The value, if known and shown.
    pub fn known(&self) -> Option<&T> {
        match self {
            Reported::Known(value) => Some(value),
            Reported::Unknown | Reported::Hidden => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ship {
    pub type_id: u32,
    /// The name its pilot gave it, empty if none; `None` when its member
    /// doesn't show it. A name is only ever sent with its ship's type.
    pub name: Option<String>,
}

/// Why a frame couldn't be read or written. On any of these, close the
/// stream.
#[derive(Debug)]
pub enum FrameError {
    /// The stream failed, or ended in the middle of a frame.
    Io(io::Error),
    /// The stream ended cleanly between frames.
    Closed,
    /// The frame is bigger than its message type allows.
    TooLarge { len: usize, max: usize },
    /// A message type this version doesn't know.
    UnknownType,
    /// The body doesn't decode to exactly one message, or has more kills
    /// than [`MAX_KILLS_PER_MESSAGE`] or entries than [`MAX_ONLINE_ENTRIES`].
    Malformed,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Io(e) => write!(f, "stream error: {e}"),
            FrameError::Closed => f.write_str("the peer closed the stream"),
            FrameError::TooLarge { len, max } => {
                write!(f, "frame of {len} bytes is over the {max}-byte limit")
            }
            FrameError::UnknownType => f.write_str("unknown message type"),
            FrameError::Malformed => f.write_str("malformed message"),
        }
    }
}

impl std::error::Error for FrameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FrameError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for FrameError {
    fn from(e: io::Error) -> Self {
        FrameError::Io(e)
    }
}

fn max_for(tag: u8) -> Option<usize> {
    match tag {
        TAG_SYNC => Some(MAX_SYNC_FRAME),
        TAG_ONLINE => Some(MAX_ONLINE_FRAME),
        TAG_GATE_DROP => Some(MAX_GATE_DROP_FRAME),
        TAG_GATE_TOKEN => Some(MAX_GATE_TOKEN_FRAME),
        TAG_GATE_FORGET => Some(MAX_GATE_FORGET_FRAME),
        TAG_ROLES => Some(MAX_ROLES_FRAME),
        TAG_KILLS => Some(MAX_KILLS_FRAME),
        TAG_SURPLUS => Some(MAX_SURPLUS_FRAME),
        _ => None,
    }
}

/// Checks what `msg`'s frame size alone doesn't.
fn check(msg: &PeerMsg) -> Result<(), FrameError> {
    match msg {
        PeerMsg::Sync(bytes) if bytes.len() > MAX_SYNC_BYTES => Err(FrameError::TooLarge {
            len: bytes.len(),
            max: MAX_SYNC_BYTES,
        }),
        PeerMsg::Kills(news) if news.kills.len() > MAX_KILLS_PER_MESSAGE => {
            Err(FrameError::Malformed)
        }
        PeerMsg::Online(entries) if entries.len() > MAX_ONLINE_ENTRIES => {
            Err(FrameError::Malformed)
        }
        PeerMsg::Online(entries) => {
            let sizes = entries.iter().map(|entry| match &entry.snapshot.presence {
                Presence::Online(characters) => presence_bytes(characters),
                Presence::Gone => 0,
            });
            match sizes.max() {
                Some(len) if len > MAX_PRESENCE_BYTES => Err(FrameError::TooLarge {
                    len,
                    max: MAX_PRESENCE_BYTES,
                }),
                _ => Ok(()),
            }
        }
        _ => Ok(()),
    }
}

/// Writes one message as a frame. Refuses (without writing) a message over
/// its type's cap. Not cancel safe: a cancelled write leaves a partial frame,
/// so drop the stream.
pub async fn write_msg<W>(w: &mut W, msg: &PeerMsg) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin + ?Sized,
{
    check(msg)?;
    let body = postcard::to_allocvec(msg).map_err(|_| FrameError::Malformed)?;
    let max = max_for(body[0]).expect("own message types are known");
    if body.len() > max {
        return Err(FrameError::TooLarge {
            len: body.len(),
            max,
        });
    }
    write_frame(w, &body).await
}

pub(crate) async fn write_frame<W>(w: &mut W, body: &[u8]) -> Result<(), FrameError>
where
    W: AsyncWrite + Unpin + ?Sized,
{
    let mut frame = Vec::with_capacity(4 + body.len());
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.extend_from_slice(body);
    w.write_all(&frame).await?;
    w.flush().await?;
    Ok(())
}

/// Decodes exactly one value from `bytes`, with nothing left over.
pub(crate) fn decode_exact<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, FrameError> {
    match postcard::take_from_bytes(bytes) {
        Ok((value, [])) => Ok(value),
        _ => Err(FrameError::Malformed),
    }
}

/// Reads [`PeerMsg`] frames from a stream. [`read`](Self::read) is cancel
/// safe: a partly received frame stays buffered for the next call.
#[derive(Debug)]
pub struct FrameReader<R> {
    inner: R,
    buf: Vec<u8>,
}

impl<R: AsyncRead + Unpin> FrameReader<R> {
    pub fn new(inner: R) -> Self {
        FrameReader {
            inner,
            buf: Vec::new(),
        }
    }

    /// The next message. After an error the stream is unusable.
    pub async fn read(&mut self) -> Result<PeerMsg, FrameError> {
        loop {
            if let Some(len) = self.complete_frame()? {
                let msg = decode_exact::<PeerMsg>(&self.buf[4..4 + len]);
                self.buf.drain(..4 + len);
                let msg = msg?;
                check(&msg)?;
                return Ok(msg);
            }
            self.buf.reserve(8 * 1024);
            if self.inner.read_buf(&mut self.buf).await? == 0 {
                return Err(if self.buf.is_empty() {
                    FrameError::Closed
                } else {
                    FrameError::Io(io::ErrorKind::UnexpectedEof.into())
                });
            }
        }
    }

    /// Checks what's buffered so far; `Some(body length)` once a whole frame
    /// is there.
    fn complete_frame(&self) -> Result<Option<usize>, FrameError> {
        let Some(header) = self.buf.get(..4) else {
            return Ok(None);
        };
        let len = u32::from_be_bytes(header.try_into().expect("4 bytes")) as usize;
        if len > MAX_SYNC_FRAME {
            return Err(FrameError::TooLarge {
                len,
                max: MAX_SYNC_FRAME,
            });
        }
        if len == 0 {
            return Err(FrameError::Malformed);
        }
        let Some(&tag) = self.buf.get(4) else {
            return Ok(None);
        };
        let max = max_for(tag).ok_or(FrameError::UnknownType)?;
        if len > max {
            return Err(FrameError::TooLarge { len, max });
        }
        Ok((self.buf.len() >= 4 + len).then_some(len))
    }

    pub fn get_ref(&self) -> &R {
        &self.inner
    }

    /// The stream back, with any bytes read past the last frame.
    pub fn into_parts(self) -> (R, Vec<u8>) {
        (self.inner, self.buf)
    }
}
