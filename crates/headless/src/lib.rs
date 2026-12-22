//! Polarized's always-on member (ADR 0001): an installation with no UI that
//! keeps every ungated map it belongs to running, so members who come
//! online while nobody else is around still get updates.
//!
//! - [`run`] opens the installation and runs every map until told to stop,
//!   answering subcommands on the [`control`] socket meanwhile.
//! - [`client::request`] is how `join`, `leave`, `list` and `invite` reach
//!   it, or the data directory directly when nothing runs.
//! - [`data_dir`] picks the data directory.
//!
//! It never switches characters on, tracks, records jumps, applies scans,
//! imports from EVE-Scout, creates maps or starts a re-base. It follows
//! epochs like any member.
#![cfg(unix)]

pub mod cli;
pub mod client;
pub mod command;
pub mod control;
mod daemon;
pub mod data_dir;
#[macro_use]
pub mod log;

pub use daemon::{RunError, run};
