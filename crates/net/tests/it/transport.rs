use std::io::ErrorKind;
use std::sync::Arc;
use std::time::Duration;

use polarized_core::MapId;
use polarized_net::{MemoryNetwork, OnionAddr, Transport};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MAP: MapId = MapId([1; 16]);

#[tokio::test]
async fn a_dial_reaches_the_listener_and_carries_bytes_both_ways() {
    let network = MemoryNetwork::new();
    let a = network.transport();
    let b = network.transport();
    let mut listener = a.listen(MAP, "alpha").await.unwrap();
    let addr = listener.onion_addr().clone();

    let mut dialed = b.dial(MAP, &addr).await.unwrap();
    let mut accepted = listener.accept().await.unwrap();

    dialed.write_all(b"hello").await.unwrap();
    let mut buf = [0; 5];
    accepted.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"hello");
    accepted.write_all(b"back").await.unwrap();
    let mut buf = [0; 4];
    dialed.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"back");
}

#[tokio::test]
async fn usable_as_a_shared_trait_object() {
    let network = MemoryNetwork::new();
    let transport: Arc<dyn Transport> = Arc::new(network.transport());
    let mut listener = transport.listen(MAP, "alpha").await.unwrap();
    let addr = listener.onion_addr().clone();
    let _dialed = transport.dial(MAP, &addr).await.unwrap();
    assert!(listener.accept().await.is_some());
}

#[tokio::test]
async fn the_address_depends_only_on_the_nickname() {
    let network = MemoryNetwork::new();
    let t = network.transport();
    let first = t.listen(MAP, "alpha").await.unwrap().onion_addr().clone();
    let again = t.listen(MAP, "alpha").await.unwrap().onion_addr().clone();
    let other = t.listen(MAP, "beta").await.unwrap().onion_addr().clone();
    assert_eq!(first, again, "same nickname after a restart");
    assert_ne!(first, other);
    assert_eq!(MemoryNetwork::address_of("alpha"), first);
}

#[tokio::test]
async fn nobody_listening_refuses_the_dial() {
    let network = MemoryNetwork::new();
    let t = network.transport();
    let nowhere = OnionAddr::from_public_key([3; 32]);
    let err = t.dial(MAP, &nowhere).await.err().unwrap();
    assert_eq!(err.kind(), ErrorKind::ConnectionRefused);

    let listener = t.listen(MAP, "alpha").await.unwrap();
    let addr = listener.onion_addr().clone();
    drop(listener);
    let err = t.dial(MAP, &addr).await.err().unwrap();
    assert_eq!(err.kind(), ErrorKind::ConnectionRefused);
}

#[tokio::test]
async fn a_second_listener_on_the_same_service_is_refused() {
    let network = MemoryNetwork::new();
    let t = network.transport();
    let _first = t.listen(MAP, "alpha").await.unwrap();
    let err = t.listen(MAP, "alpha").await.err().unwrap();
    assert_eq!(err.kind(), ErrorKind::AddrInUse);
}

#[tokio::test]
async fn forgetting_a_map_takes_its_service_down() {
    let network = MemoryNetwork::new();
    let t = network.transport();
    let mut listener = t.listen(MAP, "alpha").await.unwrap();
    let addr = listener.onion_addr().clone();
    t.forget(MAP, "alpha").await.unwrap();
    assert!(listener.accept().await.is_none());
    assert!(t.dial(MAP, &addr).await.is_err());
}

#[tokio::test]
async fn it_is_quiet_once_whoever_read_the_last_bytes_waits_for_more() {
    let network = MemoryNetwork::new();
    let t = network.transport();
    let mut listener = t.listen(MAP, "alpha").await.unwrap();
    let addr = listener.onion_addr().clone();
    let mut dialed = t.dial(MAP, &addr).await.unwrap();
    let mut accepted = listener.accept().await.unwrap();
    assert!(network.is_quiet(), "nothing was sent");
    assert_eq!(network.bytes_sent(), 0);

    dialed.write_all(b"hello").await.unwrap();
    assert!(!network.is_quiet(), "nobody has read it");
    let mut buf = [0; 5];
    accepted.read_exact(&mut buf).await.unwrap();
    assert!(!network.is_quiet(), "the reader may still be busy with it");
    let more = tokio::time::timeout(Duration::ZERO, accepted.read_exact(&mut buf)).await;
    assert!(more.is_err());
    assert!(network.is_quiet());

    // The other way round, and hung up on rather than read.
    accepted.write_all(b"back").await.unwrap();
    assert!(!network.is_quiet());
    drop(dialed);
    assert!(network.is_quiet(), "nobody will ever read it");
    assert_eq!(network.bytes_sent(), 9, "both ways, read or not");
}

#[tokio::test]
async fn members_kept_apart_cannot_dial_each_other_but_others_can() {
    let network = MemoryNetwork::new();
    let (a, b, c) = (
        network.transport(),
        network.transport(),
        network.transport(),
    );
    let at_a = a.listen(MAP, "alpha").await.unwrap();
    let at_b = b.listen(MAP, "beta").await.unwrap();
    let _at_c = c.listen(MAP, "gamma").await.unwrap();
    let (addr_a, addr_b) = (at_a.onion_addr(), at_b.onion_addr());
    network.keep_apart(addr_a, addr_b);
    assert!(a.dial(MAP, addr_b).await.is_err());
    assert!(b.dial(MAP, addr_a).await.is_err());
    assert!(c.dial(MAP, addr_a).await.is_ok());
    assert!(c.dial(MAP, addr_b).await.is_ok());
}
