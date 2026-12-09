//! Over the real Tor network. Ignored: run by hand with
//!
//! ```text
//! cargo test -p polarized-net-arti --test live -- --ignored --nocapture
//! ```
//!
//! Two installations (each its own Arti client and data directory) are
//! members of one map. Each brings up its service for the map; each dials
//! the other through Tor and completes the membership handshake. Prints
//! how long Tor took to bootstrap and how long each service took to become
//! reachable (published and answering). Then restarts one installation and
//! checks its address came back.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use polarized_core::{Epoch, MapId};
use polarized_net::{Gatekeeper, Listener, MapSecret, Membership, OnionAddr, Transport, dial};
use polarized_net_arti::{ArtiTransport, TorStatus};

const MAP: MapId = MapId([7; 16]);
const SECRET: MapSecret = MapSecret([9; 32]);
const EPOCH: Epoch = Epoch {
    seq: 1,
    id: [3; 16],
};
const BOOTSTRAP_LIMIT: Duration = Duration::from_secs(5 * 60);
const REACHABLE_LIMIT: Duration = Duration::from_secs(10 * 60);

struct Installation {
    transport: Arc<ArtiTransport>,
    listener: Listener,
    gatekeeper: Arc<Gatekeeper>,
    membership: Membership,
}

async fn bootstrapped(tor_dir: &Path, name: &str) -> Arc<ArtiTransport> {
    let transport = Arc::new(ArtiTransport::open(tor_dir).await.unwrap());
    let started = Instant::now();
    transport.bootstrap();
    let mut status = transport.status();
    tokio::time::timeout(BOOTSTRAP_LIMIT, status.wait_for(|s| *s == TorStatus::Ready))
        .await
        .unwrap_or_else(|_| panic!("{name}: no bootstrap within {BOOTSTRAP_LIMIT:?}"))
        .unwrap();
    println!("{name}: Tor bootstrapped in {:?}", started.elapsed());
    transport
}

async fn install(tor_dir: &Path, name: &str, nickname: &str) -> Installation {
    let transport = bootstrapped(tor_dir, name).await;
    let listener = transport.listen(MAP, nickname).await.unwrap();
    println!("{name}: listening as {}", listener.onion_addr().as_str());
    let membership = Membership::new(MAP, &SECRET, listener.onion_addr().clone());
    Installation {
        transport,
        gatekeeper: Arc::new(Gatekeeper::new(membership.clone())),
        membership,
        listener,
    }
}

/// `from` dials `to` until it gets through (the service may not be
/// published yet), then both run the handshake. Returns how long it took.
async fn handshake(from: &Installation, to: &mut Installation) -> Duration {
    let started = Instant::now();
    let addr: OnionAddr = to.listener.onion_addr().clone();
    let stream = tokio::time::timeout(REACHABLE_LIMIT, async {
        loop {
            match from.transport.dial(MAP, &addr).await {
                Ok(stream) => break stream,
                Err(e) => {
                    println!("  dial {}: {e}; retrying", addr.as_str());
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        }
    })
    .await
    .expect("the service never became reachable");
    let reachable = started.elapsed();

    let accept = async {
        let incoming = to.listener.accept().await.expect("the service went down");
        to.gatekeeper.accept(incoming, Some(EPOCH)).await
    };
    let (dialed, accepted) =
        tokio::join!(dial(stream, &from.membership, &addr, Some(EPOCH)), accept);
    let dialed = dialed.expect("dialer's handshake");
    let accepted = accepted.expect("listener's handshake");
    assert_eq!(dialed.peer, addr);
    assert_eq!(&accepted.peer, from.membership.onion_addr());
    reachable
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "talks to the real Tor network; run by hand"]
async fn two_members_handshake_through_tor_and_keep_their_addresses() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let (a_tor, b_tor) = (a_dir.path().join("tor"), b_dir.path().join("tor"));
    let (mut a, mut b) = tokio::join!(
        install(&a_tor, "A", "pz-live-a"),
        install(&b_tor, "B", "pz-live-b"),
    );

    // Measured from when both were listening, so the second figure is a
    // publish time too.
    let to_a = handshake(&b, &mut a).await;
    println!("A's service reachable (published) after {to_a:?}");
    let to_b = handshake(&a, &mut b).await;
    println!("B's service reachable after {to_b:?} more");

    let a_addr = a.listener.onion_addr().clone();
    drop(a);
    let a = bootstrapped(&a_tor, "A (restarted)").await;
    let listener = a.listen(MAP, "pz-live-a").await.unwrap();
    assert_eq!(listener.onion_addr(), &a_addr, "address changed on restart");
    println!("A's address is the same after a restart");
}
