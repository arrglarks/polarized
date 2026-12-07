//! Polarized core: the domain model, the CRDT map document, the signature
//! parser and the wormhole rules.
//!
//! This crate does no I/O and has no UI or network code. It must never depend
//! on Tauri, Arti or tokio networking.
