//! Polarized's always-on member (ADR 0001): an installation with no UI that
//! keeps every map it belongs to running, so members who come online while
//! nobody else is around still get updates.
//!
//! - [`run`] opens the installation and runs every map until told to stop,
//!   answering subcommands on the [`control`] socket meanwhile.
//! - [`client::request`] is how the other subcommands reach it, or the
//!   data directory directly when nothing runs.
//! - [`login::login`] logs in a gate character for gated maps, and
//!   [`gate`] opens the installation with the shared gate services.
//! - [`data_dir`] picks the data directory.
//! - `updates` checks for new versions while it runs, and logs them.
//! - `kills` reads zKillboard's feed when it is this member's turn, and
//!   drops the kills that are too old. The runtime passes kills on.
//!
//! On a gated map it runs a gate character with a gate login (no scopes);
//! on an ungated map it switches no character on. It never tracks,
//! records jumps, applies scans, imports from EVE-Scout, creates maps,
//! signs ACLs or managers lists, or starts a re-base. It never warns about
//! kills. It follows epochs like any member.
#![cfg(unix)]

pub mod cli;
pub mod client;
pub mod command;
pub mod config;
pub mod control;
mod daemon;
pub mod data_dir;
mod error;
pub mod gate;
mod kills;
pub mod login;
#[macro_use]
pub mod log;
mod updates;

pub use config::Config;
pub use daemon::{RunError, run};
pub use error::{CommandError, ErrorKind};
