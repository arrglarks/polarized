//! A transport that never connects.

use std::io;

use polarized_core::MapId;
use polarized_net::{BoxFuture, BoxedStream, Listener, OnionAddr, Transport};

/// A [`Transport`] that never connects: no map's service ever comes up and
/// every dial fails. An installation opened with it is a single-player
/// mapper, as before M2, until a real transport (Arti) is passed instead.
#[derive(Debug, Clone, Copy, Default)]
pub struct Offline;

impl Transport for Offline {
    fn listen<'a>(
        &'a self,
        _map: MapId,
        _nickname: &'a str,
    ) -> BoxFuture<'a, io::Result<Listener>> {
        // The service is never up: the map waits here until it stops.
        Box::pin(std::future::pending())
    }

    fn dial<'a>(
        &'a self,
        _map: MapId,
        _to: &'a OnionAddr,
    ) -> BoxFuture<'a, io::Result<BoxedStream>> {
        Box::pin(async { Err(io::Error::new(io::ErrorKind::NotConnected, "offline")) })
    }

    fn forget<'a>(&'a self, _map: MapId, _nickname: &'a str) -> BoxFuture<'a, io::Result<()>> {
        Box::pin(async { Ok(()) })
    }
}
