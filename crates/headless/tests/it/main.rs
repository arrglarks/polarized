//! The crate's integration tests, in one binary: see `docs/agents/testing.md`.
//! `permissions.rs` is a binary of its own, as it sets the process's umask.

mod always_on;
mod cli;
#[cfg(unix)]
mod common;
mod gated;
