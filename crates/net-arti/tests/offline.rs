//! The Arti transport before Tor is bootstrapped: everything here runs
//! offline, since nothing calls `bootstrap`.

use std::io::ErrorKind;

use polarized_core::MapId;
use polarized_net::{MemoryNetwork, Transport};
use polarized_net_arti::{ArtiTransport, TorStatus};

fn map(n: u8) -> MapId {
    MapId([n; 16])
}

async fn transport() -> (tempfile::TempDir, ArtiTransport) {
    let data = tempfile::tempdir().unwrap();
    let transport = ArtiTransport::open(&data.path().join("tor")).await.unwrap();
    (data, transport)
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_bootstraps_until_asked() {
    let (_data, transport) = transport().await;

    assert_eq!(
        *transport.status().borrow(),
        TorStatus::Bootstrapping { percent: 0 }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn dialing_before_tor_is_ready_fails_at_once() {
    let (_data, transport) = transport().await;
    let peer = MemoryNetwork::address_of("someone");

    let err = match transport.dial(map(1), &peer).await {
        Ok(_) => panic!("dialed without Tor"),
        Err(e) => e,
    };

    assert_eq!(err.kind(), ErrorKind::NotConnected);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_map_runs_one_service_at_a_time() {
    let (_data, transport) = transport().await;
    let listener = transport.listen(map(1), "pz-aaaa").await.unwrap();

    let err = transport.listen(map(1), "pz-aaaa").await.unwrap_err();
    assert_eq!(err.kind(), ErrorKind::AddrInUse);

    let addr = listener.onion_addr().clone();
    drop(listener);
    let again = transport.listen(map(1), "pz-aaaa").await.unwrap();
    assert_eq!(again.onion_addr(), &addr);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_nickname_that_could_escape_the_key_directory_is_refused() {
    let (data, transport) = transport().await;

    for nickname in ["../escape", "a/b", "", "."] {
        let err = transport.listen(map(1), nickname).await.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{nickname:?}");
        let err = transport.forget(map(1), nickname).await.unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput, "{nickname:?}");
    }
    assert!(!data.path().join("escape").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn forgetting_a_map_that_never_listened_is_fine() {
    let (_data, transport) = transport().await;

    transport.forget(map(1), "pz-never").await.unwrap();
}
