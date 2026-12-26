//! Where a character's jumps come from (#541 and ADR 0021): its Local chat
//! log, which its EVE client writes on this computer, or ESI.
//!
//! - [`LogReader`] reads the characters' Local chat logs and tells where they
//!   arrived. It alone knows about files, encoding and languages (section 1
//!   of #541).
//! - [`JumpSource`] is told what the log and ESI say about one character, and
//!   decides which changes of system are jumps (sections 2 to 4). It knows no
//!   files, network or clock.
//!
//! Neither knows the other: `app` hands on what one tells to the other. Only
//! `app` uses this crate: an always-on member has no EVE client beside it.
//!
//! The feature `fake` adds [`fake`], stand-ins for a client that
//! writes logs and for a file system that gives trouble. The feature `replay`
//! adds [`replay`], which the developer tool `replay-logs` runs.

#[cfg(feature = "fake")]
pub mod fake;
mod jump_source;
mod log_reader;
#[cfg(feature = "replay")]
pub mod replay;

pub use jump_source::{
    EsiReason, Input, JumpSource, Outcome, Settlement, Source, TROUBLE_PATIENCE,
};
pub use log_reader::{
    Arrival, Disk, FileStatus, LineKind, LogFiles, LogFolders, LogNews, LogPlaces, LogReader,
    LogStatus, NotEveLogs, Os, Place, eve_logs_picked,
};
