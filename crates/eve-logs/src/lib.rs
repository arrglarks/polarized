//! Polarized's jump source (#541): for each character, which changes of
//! system are jumps.
//!
//! ESI reports a character's jumps itself, and for now it is the only
//! source, so this crate passes them on. The character's Local chat log is
//! to become a second one, and [`JumpSource`] is where the rules for
//! combining the two go (sections 2 to 4 of #541, and ADR 0021). The log
//! reader is to live in this crate too.
//!
//! Only `app` uses this crate: an always-on member has no EVE client beside
//! it.

mod jump_source;
mod log_reader;

pub use jump_source::{EsiReason, Input, JumpSource, Outcome, Source};
pub use log_reader::{Arrival, LineKind, LogNews, Place};
