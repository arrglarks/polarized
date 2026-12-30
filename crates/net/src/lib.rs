//! Polarized's peer protocol, independent of Tor.
//!
//! Everything two members of a map need to recognise each other and talk:
//! [`Invite`]s, [`OnionAddr`]esses, the [`Transport`] trait (with an
//! in-memory implementation for tests), the membership handshake
//! (ADR 0006) and the framing of [`PeerMsg`]s after it.
//!
//! This crate never touches the file system and depends on nothing that
//! dials anything real.

mod framing;
mod handshake;
mod invite;
mod onion;
mod secret;
mod transport;

pub use framing::{
    CharacterPresence, FrameError, FrameReader, KillNews, MAX_GATE_TOKEN_BYTES, MAX_KILLS_FRAME,
    MAX_KILLS_PER_MESSAGE, MAX_ONLINE_ENTRIES, MAX_ONLINE_FRAME, MAX_PRESENCE_BYTES,
    MAX_SYNC_BYTES, OnlineEntry, PeerMsg, Presence, PresenceSnapshot, Reported, Ship,
    presence_bytes, write_msg,
};
pub use handshake::{
    ACL_PROTO_VERSION, Accepted, FAILURES_BEFORE_BACKOFF, FIRST_BACKOFF, GATED_PROTO_VERSION,
    GateReason, GateStep, Gatekeeper, HANDSHAKE_TIMEOUT, HandshakeError, MAX_BACKOFF,
    MAX_GATE_CHARACTERS, MAX_GATE_FRAME, MAX_HANDSHAKE_FRAME, MAX_PENDING_HANDSHAKES,
    MAX_ROLES_FRAME, Membership, PROTO_VERSION, PeerVersion, Refusal, dial, dial_gated,
    fetch_roles,
};
pub use invite::{Invite, InviteError, MAX_INVITE_ADDRESSES};
pub use onion::{InvalidOnionAddr, OnionAddr};
pub use secret::MapSecret;
pub use transport::{
    BoxFuture, BoxedStream, Listener, MemoryNetwork, MemoryTransport, PeerStream, Transport,
};
