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
mod invite;
mod onion;
mod secret;
mod transport;

pub use framing::{
    CharacterPresence, FrameError, FrameReader, Location, MAX_PRESENCE_FRAME, MAX_SYNC_BYTES,
    PeerMsg, PresenceSnapshot, write_msg,
};
pub use invite::{Invite, InviteError, MAX_INVITE_ADDRESSES};
pub use onion::{InvalidOnionAddr, OnionAddr};
pub use secret::MapSecret;
pub use transport::{
    BoxFuture, BoxedStream, Listener, MemoryNetwork, MemoryTransport, PeerStream, Transport,
};
