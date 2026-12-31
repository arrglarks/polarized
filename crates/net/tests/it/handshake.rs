//! The membership handshake (ADR 0006), over the in-memory transport.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use polarized_core::{
    AccessPolicy, Acl, Epoch, ManagersList, MapId, RoleSnapshots, SigningKey, SigningPublicKey,
    Snapshot,
};
use polarized_net::{
    Accepted, BoxFuture, BoxedStream, FAILURES_BEFORE_BACKOFF, FrameError, FrameReader, GateReason,
    GateStep, Gatekeeper, HANDSHAKE_TIMEOUT, HandshakeError, MAX_GATE_CHARACTERS,
    MAX_GATE_TOKEN_BYTES, MAX_HANDSHAKE_FRAME, MAX_PENDING_HANDSHAKES, MapSecret, Membership,
    MemoryNetwork, PeerMsg, PeerVersion, Refusal, Transport, dial, dial_gated, fetch_roles,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::Instant;

const MAP: MapId = MapId([1; 16]);
const SECRET: MapSecret = MapSecret([2; 32]);

fn epoch(seq: u32, id: u8) -> Epoch {
    Epoch { seq, id: [id; 16] }
}

/// A member listening for `MAP` under `nickname`, on its own transport.
struct Member {
    network: MemoryNetwork,
    membership: Membership,
    gatekeeper: Arc<Gatekeeper>,
    listener: polarized_net::Listener,
}

async fn member(network: &MemoryNetwork, nickname: &str, map: MapId, secret: MapSecret) -> Member {
    let listener = network.transport().listen(map, nickname).await.unwrap();
    let membership = Membership::new(map, &secret, listener.onion_addr().clone());
    Member {
        network: network.clone(),
        gatekeeper: Arc::new(Gatekeeper::new(membership.clone())),
        membership,
        listener,
    }
}

/// A member of a gated `MAP` with `policy`, listening under `nickname`.
async fn gated_member(network: &MemoryNetwork, nickname: &str, policy: &AccessPolicy) -> Member {
    let listener = network.transport().listen(MAP, nickname).await.unwrap();
    let membership = Membership::gated(MAP, &SECRET, policy, listener.onion_addr().clone());
    Member {
        network: network.clone(),
        gatekeeper: Arc::new(Gatekeeper::new(membership.clone())),
        membership,
        listener,
    }
}

fn policy(corp: u32) -> AccessPolicy {
    AccessPolicy::new(vec![corp], vec![99_000_001]).unwrap()
}

type Outcome = Result<Accepted<BoxedStream>, HandshakeError>;

/// `dialer` dials `listener`'s address; both run their side of the
/// handshake. Returns (dialer's outcome, listener's outcome).
async fn handshake(
    dialer: &Member,
    dialer_epoch: Option<Epoch>,
    listener: &mut Member,
    listener_epoch: Option<Epoch>,
) -> (Outcome, Outcome) {
    let to = listener.membership.onion_addr().clone();
    let stream = dialer.network.transport().dial(MAP, &to).await.unwrap();
    let incoming = listener.listener.accept().await.unwrap();
    tokio::join!(
        dial(stream, &dialer.membership, &to, dialer_epoch),
        listener.gatekeeper.accept(incoming, listener_epoch),
    )
}

async fn pair() -> (Member, Member) {
    let network = MemoryNetwork::new();
    (
        member(&network, "dialer", MAP, SECRET).await,
        member(&network, "listener", MAP, SECRET).await,
    )
}

#[tokio::test]
async fn members_on_the_same_epoch_are_accepted_and_can_talk() {
    let (d, mut l) = pair().await;
    let e = epoch(1, 5);
    let (dialed, accepted) = handshake(&d, Some(e), &mut l, Some(e)).await;
    let mut dialed = dialed.unwrap();
    let accepted = accepted.unwrap();

    assert_eq!(dialed.epoch, e);
    assert_eq!(accepted.epoch, e);
    assert_eq!(&dialed.peer, l.membership.onion_addr());
    assert_eq!(&accepted.peer, d.membership.onion_addr());

    // The same stream carries peer messages afterwards.
    polarized_net::write_msg(&mut dialed.stream, &PeerMsg::Sync(vec![1, 2]))
        .await
        .unwrap();
    let mut reader = FrameReader::new(accepted.stream);
    assert_eq!(reader.read().await.unwrap(), PeerMsg::Sync(vec![1, 2]));
}

#[tokio::test]
async fn a_wrong_secret_is_closed_without_a_reason() {
    let network = MemoryNetwork::new();
    let d = member(&network, "dialer", MAP, MapSecret([9; 32])).await;
    let mut l = member(&network, "listener", MAP, SECRET).await;
    let e = epoch(1, 5);
    let (dialed, accepted) = handshake(&d, Some(e), &mut l, Some(e)).await;
    // The listener proves first; the dialer sees the proof is wrong and hangs
    // up. Neither side accepts, and the listener never learns more.
    assert!(
        matches!(dialed, Err(HandshakeError::BadProof)),
        "{dialed:?}"
    );
    assert!(
        matches!(accepted, Err(HandshakeError::Frame(FrameError::Closed))),
        "{accepted:?}"
    );

    // The other way round: a listener with the wrong secret.
    let d = member(&network, "dialer2", MAP, SECRET).await;
    let mut l = member(&network, "listener2", MAP, MapSecret([9; 32])).await;
    let (dialed, accepted) = handshake(&d, Some(e), &mut l, Some(e)).await;
    assert!(
        matches!(dialed, Err(HandshakeError::BadProof)),
        "{dialed:?}"
    );
    assert!(accepted.is_err());
}

#[tokio::test]
async fn a_map_id_mismatch_is_closed_without_a_reason() {
    let network = MemoryNetwork::new();
    let d = member(&network, "dialer", MapId([7; 16]), SECRET).await;
    let mut l = member(&network, "listener", MAP, SECRET).await;
    let (dialed, accepted) = handshake(&d, None, &mut l, Some(epoch(1, 1))).await;
    assert!(
        matches!(accepted, Err(HandshakeError::WrongMap)),
        "{accepted:?}"
    );
    // No bytes at all came back: the stream just closed.
    assert!(
        matches!(dialed, Err(HandshakeError::Frame(FrameError::Closed))),
        "{dialed:?}"
    );
}

#[tokio::test]
async fn a_relay_between_two_members_fails_on_the_dialed_address() {
    let network = MemoryNetwork::new();
    let a = member(&network, "a", MAP, SECRET).await;
    let mut b = member(&network, "b", MAP, SECRET).await;
    // M is not a member but its address got into A's peer list. It accepts
    // A's stream, dials B and copies bytes both ways.
    let mut m_listener = network.transport().listen(MAP, "mallory").await.unwrap();
    let m_addr = m_listener.onion_addr().clone();
    let relay_net = network.clone();
    let b_addr = b.membership.onion_addr().clone();
    tokio::spawn(async move {
        let mut from_a = m_listener.accept().await.unwrap();
        let mut to_b = relay_net.transport().dial(MAP, &b_addr).await.unwrap();
        let _ = tokio::io::copy_bidirectional(&mut from_a, &mut to_b).await;
    });

    let e = epoch(1, 5);
    let stream = network.transport().dial(MAP, &m_addr).await.unwrap();
    let incoming_at_b = async { b.listener.accept().await.unwrap() };
    let (dialed, accepted) = tokio::join!(dial(stream, &a.membership, &m_addr, Some(e)), async {
        let s = incoming_at_b.await;
        b.gatekeeper.accept(s, Some(e)).await
    });
    assert!(
        matches!(accepted, Err(HandshakeError::WrongAddress)),
        "{accepted:?}"
    );
    assert!(dialed.is_err(), "{dialed:?}");
}

#[tokio::test]
async fn an_unknown_protocol_version_gets_unsupported_before_auth() {
    let (_, mut l) = pair().await;
    let to = l.membership.onion_addr().clone();
    let mut stream = l.network.transport().dial(MAP, &to).await.unwrap();
    let incoming = l.listener.accept().await.unwrap();
    let gatekeeper = l.gatekeeper.clone();
    let listener = tokio::spawn(async move { gatekeeper.accept(incoming, None).await });

    // A Hello from another version: only its first field, the version (a
    // postcard varint), is readable to us. 2 (a gated map's, before #401)
    // is followed by junk.
    let body = [2u8, 0xde, 0xad, 0xbe, 0xef];
    stream
        .write_all(&(body.len() as u32).to_be_bytes())
        .await
        .unwrap();
    stream.write_all(&body).await.unwrap();

    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).await.unwrap();
    // Frame: length, then ListenerMsg::Unsupported { min: 13, max: 13 }.
    let len = u32::from_be_bytes(reply[..4].try_into().unwrap()) as usize;
    assert_eq!(reply.len(), 4 + len);
    let body = &reply[4..];
    assert_eq!(
        body,
        &[1, 13, 13],
        "Unsupported is variant 1, then min and max"
    );
    assert!(matches!(
        listener.await.unwrap(),
        Err(HandshakeError::UnsupportedVersion(2))
    ));
}

#[tokio::test]
async fn a_dialer_reports_unsupported() {
    // A listener from the future answers our Hello with Unsupported 2..=3.
    let (d, l) = pair().await;
    let to = l.membership.onion_addr().clone();
    let stream = d.network.transport().dial(MAP, &to).await.unwrap();
    let mut listener = l.listener;
    tokio::spawn(async move {
        let mut s = listener.accept().await.unwrap();
        let mut len = [0; 4];
        s.read_exact(&mut len).await.unwrap();
        let mut hello = vec![0; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut hello).await.unwrap();
        s.write_all(&[0, 0, 0, 3, 1, 2, 3]).await.unwrap();
        let _ = s.read(&mut [0]).await;
    });
    let dialed = dial(stream, &d.membership, &to, None).await;
    assert!(
        matches!(
            dialed,
            Err(HandshakeError::Unsupported { min: 2, max: 3, .. })
        ),
        "{dialed:?}"
    );
}

/// What our dial makes of a listener that speaks only `version`.
async fn refused_by(version: u8) -> Result<Accepted<BoxedStream>, HandshakeError> {
    let (d, l) = pair().await;
    dial_refused_by(&d, l, version).await
}

/// What `d`'s dial makes of `l`, if `l` spoke only `version`.
async fn dial_refused_by(
    d: &Member,
    l: Member,
    version: u8,
) -> Result<Accepted<BoxedStream>, HandshakeError> {
    let to = l.membership.onion_addr().clone();
    let stream = d.network.transport().dial(MAP, &to).await.unwrap();
    let mut listener = l.listener;
    tokio::spawn(async move {
        let mut s = listener.accept().await.unwrap();
        let mut len = [0; 4];
        s.read_exact(&mut len).await.unwrap();
        let mut hello = vec![0; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut hello).await.unwrap();
        s.write_all(&[0, 0, 0, 3, 1, version, version])
            .await
            .unwrap();
        let _ = s.read(&mut [0]).await;
    });
    dial(stream, &d.membership, &to, None).await
}

#[tokio::test]
async fn a_dialer_tells_an_older_listener_from_a_newer_one() {
    // An ungated map's version from before presence shown (#401).
    let dialed = refused_by(1).await;
    assert!(
        matches!(
            dialed,
            Err(HandshakeError::Unsupported {
                peer: PeerVersion::Older,
                ..
            })
        ),
        "{dialed:?}"
    );
    // The ungated map's version one generation on.
    let dialed = refused_by(16).await;
    assert!(
        matches!(
            dialed,
            Err(HandshakeError::Unsupported {
                peer: PeerVersion::Newer,
                ..
            })
        ),
        "{dialed:?}"
    );
    // A gated map's version, old or new: not this kind of map at all.
    for version in [2, 5, 8, 11, 14] {
        let dialed = refused_by(version).await;
        assert!(
            matches!(
                dialed,
                Err(HandshakeError::Unsupported {
                    peer: PeerVersion::OtherKind,
                    ..
                })
            ),
            "{dialed:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_stalled_handshake_times_out_after_30_seconds() {
    let (d, mut l) = pair().await;
    let to = l.membership.onion_addr().clone();

    // A dialer that says nothing.
    let _silent = d.network.transport().dial(MAP, &to).await.unwrap();
    let incoming = l.listener.accept().await.unwrap();
    let start = Instant::now();
    let accepted = l.gatekeeper.accept(incoming, None).await;
    assert!(
        matches!(accepted, Err(HandshakeError::TimedOut)),
        "{accepted:?}"
    );
    assert_eq!(start.elapsed(), HANDSHAKE_TIMEOUT);
    assert_eq!(HANDSHAKE_TIMEOUT, Duration::from_secs(30));

    // A listener that says nothing.
    let stream = d.network.transport().dial(MAP, &to).await.unwrap();
    let _silent = l.listener.accept().await.unwrap();
    let start = Instant::now();
    let dialed = dial(stream, &d.membership, &to, None).await;
    assert!(
        matches!(dialed, Err(HandshakeError::TimedOut)),
        "{dialed:?}"
    );
    assert_eq!(start.elapsed(), HANDSHAKE_TIMEOUT);
}

#[tokio::test]
async fn an_oversized_pre_auth_frame_closes_the_stream() {
    let (_, mut l) = pair().await;
    let to = l.membership.onion_addr().clone();
    let mut stream = l.network.transport().dial(MAP, &to).await.unwrap();
    let incoming = l.listener.accept().await.unwrap();
    stream.write_all(&513u32.to_be_bytes()).await.unwrap();
    stream.write_all(&[0; 513]).await.unwrap();
    let accepted = l.gatekeeper.accept(incoming, None).await;
    assert!(
        matches!(
            accepted,
            Err(HandshakeError::Frame(FrameError::TooLarge {
                len: 513,
                max: 512
            }))
        ),
        "{accepted:?}"
    );
    let mut rest = Vec::new();
    stream.read_to_end(&mut rest).await.unwrap();
    assert!(rest.is_empty(), "closed without a reply");
}

// --- Epochs (ADR 0002) ---

#[tokio::test]
async fn a_joiner_adopts_the_listeners_epoch() {
    let (d, mut l) = pair().await;
    let e = epoch(4, 8);
    let (dialed, accepted) = handshake(&d, None, &mut l, Some(e)).await;
    assert_eq!(dialed.unwrap().epoch, e);
    assert_eq!(accepted.unwrap().epoch, e);
}

#[tokio::test]
async fn an_empty_listener_adopts_the_dialers_epoch() {
    let (d, mut l) = pair().await;
    let e = epoch(4, 8);
    let (dialed, accepted) = handshake(&d, Some(e), &mut l, None).await;
    assert_eq!(dialed.unwrap().epoch, e);
    assert_eq!(accepted.unwrap().epoch, e);
}

#[tokio::test]
async fn two_empty_members_refuse_each_other() {
    let (d, mut l) = pair().await;
    let (dialed, accepted) = handshake(&d, None, &mut l, None).await;
    let refused = |r: Outcome| match r {
        Err(HandshakeError::Refused { refusal, .. }) => refusal,
        other => panic!("{other:?}"),
    };
    assert_eq!(refused(dialed), Refusal::NoDocument);
    assert_eq!(refused(accepted), Refusal::NoDocument);
}

#[tokio::test]
async fn the_peer_with_the_lower_seq_is_the_stale_one() {
    let (d, mut l) = pair().await;
    let (old, new) = (epoch(1, 1), epoch(2, 2));

    // Stale dialer.
    let (dialed, accepted) = handshake(&d, Some(old), &mut l, Some(new)).await;
    match dialed {
        Err(HandshakeError::Refused {
            peer,
            refusal: refusal @ Refusal::EpochMismatch { ours, theirs },
        }) => {
            assert_eq!(&peer, l.membership.onion_addr());
            assert_eq!((ours, theirs), (old, new));
            assert!(refusal.we_are_stale());
        }
        other => panic!("{other:?}"),
    }
    match accepted {
        Err(HandshakeError::Refused {
            peer,
            refusal: refusal @ Refusal::EpochMismatch { ours, theirs },
        }) => {
            assert_eq!(&peer, d.membership.onion_addr());
            assert_eq!((ours, theirs), (new, old));
            assert!(!refusal.we_are_stale());
        }
        other => panic!("{other:?}"),
    }

    // Stale listener.
    let (dialed, accepted) = handshake(&d, Some(new), &mut l, Some(old)).await;
    assert!(matches!(
        dialed,
        Err(HandshakeError::Refused { refusal: Refusal::EpochMismatch { ours, theirs }, .. })
            if ours == new && theirs == old
    ));
    assert!(matches!(
        accepted,
        Err(HandshakeError::Refused { refusal, .. }) if refusal.we_are_stale()
    ));
}

#[tokio::test]
async fn equal_seq_with_a_different_id_is_refused() {
    let (d, mut l) = pair().await;
    let (a, b) = (epoch(3, 1), epoch(3, 2));
    let (dialed, accepted) = handshake(&d, Some(a), &mut l, Some(b)).await;
    for (outcome, ours, theirs) in [(dialed, a, b), (accepted, b, a)] {
        match outcome {
            Err(HandshakeError::Refused {
                refusal: refusal @ Refusal::EpochMismatch { ours: o, theirs: t },
                ..
            }) => {
                assert_eq!((o, t), (ours, theirs));
                assert!(!refusal.we_are_stale());
            }
            other => panic!("{other:?}"),
        }
    }
}

// --- Listener limits ---

#[tokio::test(start_paused = true)]
async fn concurrent_unauthenticated_handshakes_are_limited() {
    let (d, mut l) = pair().await;
    let to = l.membership.onion_addr().clone();
    let mut silent = Vec::new();
    let mut pending = Vec::new();
    for _ in 0..MAX_PENDING_HANDSHAKES {
        silent.push(d.network.transport().dial(MAP, &to).await.unwrap());
        let incoming = l.listener.accept().await.unwrap();
        let gatekeeper = l.gatekeeper.clone();
        pending.push(tokio::spawn(async move {
            gatekeeper.accept(incoming, None).await
        }));
    }
    tokio::task::yield_now().await;

    // One more is turned away at once, without a reply.
    let mut extra = d.network.transport().dial(MAP, &to).await.unwrap();
    let incoming = l.listener.accept().await.unwrap();
    let start = Instant::now();
    let refused = l.gatekeeper.accept(incoming, None).await;
    assert!(matches!(refused, Err(HandshakeError::Busy)), "{refused:?}");
    assert_eq!(start.elapsed(), Duration::ZERO);
    let mut rest = Vec::new();
    extra.read_to_end(&mut rest).await.unwrap();
    assert!(rest.is_empty());

    // Once the stalled ones time out, a real member gets through.
    for p in pending {
        assert!(matches!(p.await.unwrap(), Err(HandshakeError::TimedOut)));
    }
    let e = epoch(1, 1);
    let (dialed, accepted) = handshake(&d, Some(e), &mut l, Some(e)).await;
    assert!(dialed.is_ok() && accepted.is_ok());
}

#[tokio::test(start_paused = true)]
async fn repeated_failures_make_the_listener_back_off() {
    let network = MemoryNetwork::new();
    let stranger = member(&network, "stranger", MAP, MapSecret([9; 32])).await;
    let friend = member(&network, "friend", MAP, SECRET).await;
    let mut l = member(&network, "listener", MAP, SECRET).await;
    let e = epoch(1, 1);

    // A stranger keeps failing. At some point the listener stops even
    // trying: further handshakes are turned away as busy.
    let mut tries = 0;
    loop {
        tries += 1;
        assert!(tries <= 20, "never backed off");
        let (_, accepted) = handshake(&stranger, Some(e), &mut l, Some(e)).await;
        match accepted {
            Err(HandshakeError::Busy) => break,
            Err(_) => {}
            Ok(_) => panic!("a stranger was accepted"),
        }
    }
    // While backing off, even a member is turned away...
    let (_, accepted) = handshake(&friend, Some(e), &mut l, Some(e)).await;
    assert!(matches!(accepted, Err(HandshakeError::Busy)));

    // ...but not for long, and a success resets the backoff.
    tokio::time::sleep(Duration::from_secs(61)).await;
    let (dialed, accepted) = handshake(&friend, Some(e), &mut l, Some(e)).await;
    assert!(dialed.is_ok() && accepted.is_ok(), "{accepted:?}");
    let (_, accepted) = handshake(&stranger, Some(e), &mut l, Some(e)).await;
    assert!(
        !matches!(accepted, Err(HandshakeError::Busy)),
        "fresh start after a success"
    );
}

#[tokio::test(start_paused = true)]
async fn repeated_hellos_with_an_unknown_version_make_the_listener_back_off() {
    let (d, mut l) = pair().await;
    let to = l.membership.onion_addr().clone();

    // Someone keeps sending Hellos from a version we don't speak. Each one
    // is answered, but counts as a failure, so at some point the listener
    // stops even answering.
    let mut tries = 0;
    loop {
        tries += 1;
        assert!(tries <= 20, "never backed off");
        let mut stream = d.network.transport().dial(MAP, &to).await.unwrap();
        let incoming = l.listener.accept().await.unwrap();
        let gatekeeper = l.gatekeeper.clone();
        let listener = tokio::spawn(async move { gatekeeper.accept(incoming, None).await });
        let body = [2u8, 0xde, 0xad];
        stream
            .write_all(&(body.len() as u32).to_be_bytes())
            .await
            .unwrap();
        stream.write_all(&body).await.unwrap();
        match listener.await.unwrap() {
            Err(HandshakeError::Busy) => break,
            Err(HandshakeError::UnsupportedVersion(2)) => {}
            other => panic!("unexpected outcome: {other:?}"),
        }
    }

    // While backing off, even a member is turned away.
    let e = epoch(1, 1);
    let (_, accepted) = handshake(&d, Some(e), &mut l, Some(e)).await;
    assert!(
        matches!(accepted, Err(HandshakeError::Busy)),
        "{accepted:?}"
    );
}

#[tokio::test]
async fn gated_members_with_the_same_policy_are_accepted() {
    let network = MemoryNetwork::new();
    let d = gated_member(&network, "dialer", &policy(98_000_001)).await;
    let mut l = gated_member(&network, "listener", &policy(98_000_001)).await;
    assert_eq!(d.membership.proto_version(), 14);
    let e = epoch(1, 5);
    let (mut d_gate, mut l_gate) = (FakeGate::passing(&[1]), FakeGate::passing(&[2]));
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, None, &mut l, &mut l_gate, Some(e)).await;
    assert_eq!(dialed.unwrap().epoch, e);
    assert_eq!(accepted.unwrap().epoch, e);
}

#[tokio::test]
async fn an_edited_policy_fails_the_secret_proof_and_is_closed_without_a_reason() {
    let network = MemoryNetwork::new();
    let e = epoch(1, 5);
    let d = gated_member(&network, "dialer", &policy(98_000_002)).await;
    let mut l = gated_member(&network, "listener", &policy(98_000_001)).await;
    let (dialed, accepted) = handshake(&d, Some(e), &mut l, Some(e)).await;
    assert!(
        matches!(dialed, Err(HandshakeError::BadProof)),
        "{dialed:?}"
    );
    assert!(
        matches!(accepted, Err(HandshakeError::Frame(FrameError::Closed))),
        "{accepted:?}"
    );
}

#[tokio::test]
async fn a_gated_listener_answers_an_ungated_dialer_with_unsupported() {
    // Someone holding the invite stripped back to v1 speaks the ungated maps' version.
    let network = MemoryNetwork::new();
    let d = member(&network, "dialer", MAP, SECRET).await;
    let mut l = gated_member(&network, "listener", &policy(98_000_001)).await;
    let (dialed, accepted) = handshake(&d, None, &mut l, Some(epoch(1, 5))).await;
    assert!(
        matches!(
            dialed,
            Err(HandshakeError::Unsupported {
                min: 14,
                max: 14,
                peer: PeerVersion::OtherKind
            })
        ),
        "{dialed:?}"
    );
    assert!(
        matches!(accepted, Err(HandshakeError::UnsupportedVersion(13))),
        "{accepted:?}"
    );
}

#[tokio::test]
async fn an_ungated_listener_answers_a_gated_dialer_with_unsupported() {
    let network = MemoryNetwork::new();
    let d = gated_member(&network, "dialer", &policy(98_000_001)).await;
    let mut l = member(&network, "listener", MAP, SECRET).await;
    let (dialed, accepted) = handshake(&d, None, &mut l, Some(epoch(1, 5))).await;
    assert!(
        matches!(
            dialed,
            Err(HandshakeError::Unsupported {
                min: 13,
                max: 13,
                peer: PeerVersion::OtherKind
            })
        ),
        "{dialed:?}"
    );
    assert!(
        matches!(accepted, Err(HandshakeError::UnsupportedVersion(14))),
        "{accepted:?}"
    );
}

// --- The gate step of a gated map (ADR 0014) ---

/// One side's gate step in a test: it shows `tokens` and lets a peer in
/// when `verdict` says so, remembering every token list it checked.
struct FakeGate {
    tokens: Vec<String>,
    verdict: Result<Vec<u64>, GateReason>,
    checked: Arc<Mutex<Vec<Vec<String>>>>,
    asked_for_tokens: bool,
    /// The snapshots it shows in a map with an owner key.
    snapshots: Option<RoleSnapshots>,
    /// The peer's snapshots it took, and whether it had checked a token by
    /// then.
    taken: Vec<(RoleSnapshots, bool)>,
}

impl FakeGate {
    /// Shows one small token per character and lets every peer in.
    fn passing(characters: &[u64]) -> Self {
        Self::with_tokens(
            characters.iter().map(|c| format!("token-{c}")).collect(),
            Ok(vec![90_000_001]),
        )
    }

    fn refusing(characters: &[u64], reason: GateReason) -> Self {
        let mut gate = Self::passing(characters);
        gate.verdict = Err(reason);
        gate
    }

    fn with_tokens(tokens: Vec<String>, verdict: Result<Vec<u64>, GateReason>) -> Self {
        FakeGate {
            tokens,
            verdict,
            checked: Arc::default(),
            asked_for_tokens: false,
            snapshots: None,
            taken: Vec::new(),
        }
    }

    fn checked(&self) -> Vec<Vec<String>> {
        self.checked.lock().unwrap().clone()
    }
}

impl GateStep for FakeGate {
    fn tokens(&mut self) -> BoxFuture<'_, Vec<String>> {
        self.asked_for_tokens = true;
        Box::pin(async move { self.tokens.clone() })
    }

    fn check(&mut self, tokens: Vec<String>) -> BoxFuture<'_, Result<Vec<u64>, GateReason>> {
        self.checked.lock().unwrap().push(tokens);
        Box::pin(async move { self.verdict.clone() })
    }

    fn snapshots(&mut self) -> BoxFuture<'_, Option<RoleSnapshots>> {
        Box::pin(async move { self.snapshots.clone() })
    }

    fn take_snapshots(&mut self, theirs: RoleSnapshots) -> BoxFuture<'_, ()> {
        let checked = !self.checked.lock().unwrap().is_empty();
        self.taken.push((theirs, checked));
        Box::pin(async {})
    }
}

/// [`handshake`] for a gated map, each side with its gate step.
async fn gated_handshake(
    dialer: &Member,
    dialer_gate: &mut FakeGate,
    dialer_epoch: Option<Epoch>,
    listener: &mut Member,
    listener_gate: &mut FakeGate,
    listener_epoch: Option<Epoch>,
) -> (Outcome, Outcome) {
    let to = listener.membership.onion_addr().clone();
    let stream = dialer.network.transport().dial(MAP, &to).await.unwrap();
    let incoming = listener.listener.accept().await.unwrap();
    tokio::join!(
        dial_gated(stream, &dialer.membership, &to, dialer_epoch, dialer_gate),
        listener
            .gatekeeper
            .accept_gated(incoming, listener_epoch, listener_gate),
    )
}

async fn gated_pair() -> (Member, Member) {
    let network = MemoryNetwork::new();
    (
        gated_member(&network, "dialer", &policy(98_000_001)).await,
        gated_member(&network, "listener", &policy(98_000_001)).await,
    )
}

#[tokio::test]
async fn gated_members_show_each_other_their_gate_tokens_before_syncing() {
    let (d, mut l) = gated_pair().await;
    let mut d_gate = FakeGate::with_tokens(vec!["d1".into(), "d2".into()], Ok(vec![2]));
    let mut l_gate = FakeGate::with_tokens(vec!["l1".into()], Ok(vec![1, 3]));
    let e = epoch(1, 5);
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, None, &mut l, &mut l_gate, Some(e)).await;

    let (dialed, accepted) = (dialed.unwrap(), accepted.unwrap());
    assert_eq!(d_gate.checked(), vec![vec!["l1".to_string()]]);
    assert_eq!(
        l_gate.checked(),
        vec![vec!["d1".to_string(), "d2".to_string()]]
    );
    // Each side keeps the peer characters its own check let in.
    assert_eq!(dialed.passing, vec![2]);
    assert_eq!(accepted.passing, vec![1, 3]);
    assert_eq!(dialed.epoch, e);
}

#[tokio::test]
async fn an_ungated_handshake_lets_no_gate_characters_through() {
    let (d, mut l) = pair().await;
    let e = epoch(1, 5);
    let (dialed, accepted) = handshake(&d, Some(e), &mut l, Some(e)).await;
    assert!(dialed.unwrap().passing.is_empty());
    assert!(accepted.unwrap().passing.is_empty());
}

#[tokio::test]
async fn gate_frames_carry_tokens_far_over_the_pre_auth_cap() {
    let (d, mut l) = gated_pair().await;
    // Four 2 KB tokens: one per switched-on character.
    let tokens: Vec<String> = (0..4).map(|i| format!("{i}").repeat(2048)).collect();
    let mut d_gate = FakeGate::with_tokens(tokens.clone(), Ok(vec![1]));
    let mut l_gate = FakeGate::with_tokens(tokens.clone(), Ok(vec![2]));
    let e = epoch(1, 5);
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, Some(e), &mut l, &mut l_gate, Some(e)).await;
    assert!(dialed.is_ok(), "{dialed:?}");
    assert!(accepted.is_ok(), "{accepted:?}");
    assert!(tokens.concat().len() > 8 * MAX_HANDSHAKE_FRAME);
    assert_eq!(d_gate.checked(), vec![tokens.clone()]);
    assert_eq!(l_gate.checked(), vec![tokens]);
}

#[tokio::test]
async fn a_dialer_refuses_a_listener_whose_characters_fail_before_showing_its_own() {
    let (d, mut l) = gated_pair().await;
    let mut d_gate = FakeGate::refusing(&[1], GateReason::NotAllowed);
    let mut l_gate = FakeGate::passing(&[2]);
    let e = epoch(1, 5);
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, Some(e), &mut l, &mut l_gate, Some(e)).await;
    assert!(
        matches!(
            dialed,
            Err(HandshakeError::Refused {
                refusal: Refusal::GateRefusedPeer(GateReason::NotAllowed),
                ..
            })
        ),
        "{dialed:?}"
    );
    assert!(
        matches!(
            &accepted,
            Err(HandshakeError::Refused {
                peer,
                refusal: Refusal::GateRefusedUs(GateReason::NotAllowed),
            }) if peer == d.membership.onion_addr()
        ),
        "{accepted:?}"
    );
    assert!(
        !d_gate.asked_for_tokens,
        "the dialer never showed its tokens"
    );
    assert!(l_gate.checked().is_empty());
}

#[tokio::test]
async fn a_listener_refuses_a_dialer_whose_characters_fail_with_the_reason() {
    for reason in [
        GateReason::BadToken,
        GateReason::NotAllowed,
        GateReason::Unverifiable,
    ] {
        let (d, mut l) = gated_pair().await;
        let mut d_gate = FakeGate::passing(&[1]);
        let mut l_gate = FakeGate::refusing(&[2], reason);
        let (dialed, accepted) = gated_handshake(
            &d,
            &mut d_gate,
            None,
            &mut l,
            &mut l_gate,
            Some(epoch(1, 5)),
        )
        .await;
        assert!(
            matches!(
                dialed,
                Err(HandshakeError::Refused { refusal: Refusal::GateRefusedUs(r), .. }) if r == reason
            ),
            "{dialed:?}"
        );
        assert!(
            matches!(
                accepted,
                Err(HandshakeError::Refused { refusal: Refusal::GateRefusedPeer(r), .. }) if r == reason
            ),
            "{accepted:?}"
        );
    }
}

#[tokio::test]
async fn gate_refusals_do_not_make_the_listener_back_off() {
    let (d, mut l) = gated_pair().await;
    for _ in 0..=FAILURES_BEFORE_BACKOFF {
        let mut d_gate = FakeGate::passing(&[1]);
        let mut l_gate = FakeGate::refusing(&[2], GateReason::NotAllowed);
        let (_, accepted) = gated_handshake(
            &d,
            &mut d_gate,
            None,
            &mut l,
            &mut l_gate,
            Some(epoch(1, 5)),
        )
        .await;
        assert!(
            matches!(accepted, Err(HandshakeError::Refused { .. })),
            "{accepted:?}"
        );
    }
}

#[tokio::test]
async fn a_dialer_with_no_gate_token_ends_the_handshake_without_showing_an_empty_set() {
    let (d, mut l) = gated_pair().await;
    let mut d_gate = FakeGate::with_tokens(Vec::new(), Ok(vec![2]));
    let mut l_gate = FakeGate::passing(&[1]);
    let e = epoch(1, 5);
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, Some(e), &mut l, &mut l_gate, Some(e)).await;
    assert!(
        matches!(
            &dialed,
            Err(HandshakeError::Refused { peer, refusal: Refusal::NoGateToken })
                if peer == l.membership.onion_addr()
        ),
        "{dialed:?}"
    );
    // The listener sees an ordinary failed handshake, not a gate refusal.
    assert!(
        matches!(accepted, Err(HandshakeError::Frame(_))),
        "{accepted:?}"
    );
    assert!(
        l_gate.checked().is_empty(),
        "no tokens reached the listener"
    );
}

#[tokio::test]
async fn a_listener_with_no_gate_token_ends_the_handshake_without_showing_an_empty_set() {
    let (d, mut l) = gated_pair().await;
    let mut d_gate = FakeGate::passing(&[1]);
    let mut l_gate = FakeGate::with_tokens(Vec::new(), Ok(vec![2]));
    let e = epoch(1, 5);
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, Some(e), &mut l, &mut l_gate, Some(e)).await;
    assert!(
        matches!(
            &accepted,
            Err(HandshakeError::Refused { peer, refusal: Refusal::NoGateToken })
                if peer == d.membership.onion_addr()
        ),
        "{accepted:?}"
    );
    assert!(
        matches!(dialed, Err(HandshakeError::Frame(_))),
        "{dialed:?}"
    );
    assert!(d_gate.checked().is_empty(), "no tokens reached the dialer");
}

#[tokio::test]
async fn a_member_with_the_most_characters_and_the_largest_tokens_shows_them_all() {
    let (d, mut l) = gated_pair().await;
    let tokens: Vec<String> = (0..MAX_GATE_CHARACTERS)
        .map(|i| format!("{:01$}", i, MAX_GATE_TOKEN_BYTES))
        .collect();
    let mut d_gate = FakeGate::passing(&[1]);
    let mut l_gate = FakeGate::with_tokens(tokens.clone(), Ok(vec![2]));
    let e = epoch(1, 5);
    let (dialed, _) = gated_handshake(&d, &mut d_gate, Some(e), &mut l, &mut l_gate, Some(e)).await;
    assert!(dialed.is_ok(), "{dialed:?}");
    assert_eq!(d_gate.checked(), [tokens]);
}

#[tokio::test]
async fn a_member_with_more_characters_than_allowed_fails_the_handshake_rather_than_leave_some_out()
{
    let (d, mut l) = gated_pair().await;
    let tokens: Vec<String> = (0..=MAX_GATE_CHARACTERS).map(|i| i.to_string()).collect();
    let mut d_gate = FakeGate::passing(&[1]);
    let mut l_gate = FakeGate::with_tokens(tokens, Ok(vec![2]));
    let e = epoch(1, 5);
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, Some(e), &mut l, &mut l_gate, Some(e)).await;
    assert!(
        dialed.is_err() && accepted.is_err(),
        "{dialed:?} {accepted:?}"
    );
    assert!(d_gate.checked().is_empty(), "no tokens were shown");
}

// --- Gated maps with an owner key (ADR 0018) ---

fn owner() -> SigningKey {
    SigningKey::from_bytes([40; 32])
}

/// A member of `MAP` gated on `policy(98_000_001)`, founded by
/// `founding_owner`, with its own signing key `key`.
async fn acl_member(
    network: &MemoryNetwork,
    nickname: &str,
    founding_owner: SigningPublicKey,
    key: &SigningKey,
) -> Member {
    let listener = network.transport().listen(MAP, nickname).await.unwrap();
    let membership = Membership::with_roles(
        MAP,
        &SECRET,
        &policy(98_000_001),
        founding_owner,
        key,
        listener.onion_addr().clone(),
    );
    Member {
        network: network.clone(),
        gatekeeper: Arc::new(Gatekeeper::new(membership.clone())),
        membership,
        listener,
    }
}

/// Snapshots holding an ACL of `characters`, signed by the owner.
fn holding_acl(version: u64, characters: &[u64]) -> RoleSnapshots {
    let mut held = RoleSnapshots::new(MAP, owner().public());
    let acl = Acl::sign(&owner(), version, true, characters.to_vec()).unwrap();
    assert!(held.insert(Snapshot::Acl(acl)));
    held
}

#[tokio::test]
async fn members_with_the_same_owner_key_show_each_other_their_snapshots_before_the_gate() {
    let network = MemoryNetwork::new();
    let (d_key, l_key) = (
        SigningKey::from_bytes([41; 32]),
        SigningKey::from_bytes([42; 32]),
    );
    let d = acl_member(&network, "dialer", owner().public(), &d_key).await;
    let mut l = acl_member(&network, "listener", owner().public(), &l_key).await;
    assert_eq!(d.membership.proto_version(), 15);
    assert_eq!(d.membership.owner_key(), Some(owner().public()));

    let mut d_gate = FakeGate::passing(&[1]);
    d_gate.snapshots = Some(holding_acl(2, &[100, 200]));
    let mut l_gate = FakeGate::passing(&[2]);
    l_gate.snapshots = Some(holding_acl(1, &[100]));
    let e = epoch(1, 5);
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, Some(e), &mut l, &mut l_gate, Some(e)).await;
    assert!(dialed.is_ok(), "{dialed:?}");
    assert!(accepted.is_ok(), "{accepted:?}");

    let [(from_listener, d_had_checked)] = &d_gate.taken[..] else {
        panic!("the dialer took {:?}", d_gate.taken);
    };
    let [(from_dialer, l_had_checked)] = &l_gate.taken[..] else {
        panic!("the listener took {:?}", l_gate.taken);
    };
    assert!(
        !d_had_checked && !l_had_checked,
        "taken before the gate step"
    );
    assert_eq!(from_listener.roles().acl().unwrap().version(), 1);
    assert_eq!(from_dialer.roles().acl().unwrap().version(), 2);
    // Each presents a binding of its key to the address it connected with.
    let l_addr = l.membership.onion_addr().public_key();
    let d_addr = d.membership.onion_addr().public_key();
    assert_eq!(from_listener.address_of(l_key.public()), Some(l_addr));
    assert_eq!(from_dialer.address_of(d_key.public()), Some(d_addr));
}

#[tokio::test]
async fn a_different_owner_key_fails_the_secret_proof_and_is_closed_without_a_reason() {
    let network = MemoryNetwork::new();
    let spy = SigningKey::from_bytes([66; 32]);
    let d = acl_member(&network, "dialer", spy.public(), &spy).await;
    let mut l = acl_member(&network, "listener", owner().public(), &owner()).await;
    let e = epoch(1, 5);
    let (mut d_gate, mut l_gate) = (FakeGate::passing(&[1]), FakeGate::passing(&[2]));
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, Some(e), &mut l, &mut l_gate, Some(e)).await;
    assert!(
        matches!(dialed, Err(HandshakeError::BadProof)),
        "{dialed:?}"
    );
    assert!(
        matches!(accepted, Err(HandshakeError::Frame(FrameError::Closed))),
        "{accepted:?}"
    );
    assert!(d_gate.taken.is_empty() && l_gate.taken.is_empty());
}

#[tokio::test]
async fn a_gated_listener_without_an_owner_key_answers_a_dialer_with_one_with_unsupported() {
    let network = MemoryNetwork::new();
    let d = acl_member(&network, "dialer", owner().public(), &owner()).await;
    let mut l = gated_member(&network, "listener", &policy(98_000_001)).await;
    let (dialed, accepted) = handshake(&d, None, &mut l, Some(epoch(1, 5))).await;
    assert!(
        matches!(
            dialed,
            Err(HandshakeError::Unsupported {
                min: 14,
                max: 14,
                peer: PeerVersion::OtherKind
            })
        ),
        "{dialed:?}"
    );
    assert!(
        matches!(accepted, Err(HandshakeError::UnsupportedVersion(15))),
        "{accepted:?}"
    );
}

/// The anchor rule came with versions 13 to 15 (#745). A peer on the ones
/// before would show hidden chains as detached, and could mark whole chains
/// removed for everyone.
#[tokio::test]
async fn the_versions_before_the_anchor_rule_are_refused_on_every_kind_of_map() {
    let network = MemoryNetwork::new();
    let policy = policy(98_000_001);
    let ungated = [
        member(&network, "a", MAP, SECRET).await,
        member(&network, "b", MAP, SECRET).await,
    ];
    let gated = [
        gated_member(&network, "c", &policy).await,
        gated_member(&network, "d", &policy).await,
    ];
    let with_owner = [
        acl_member(&network, "e", owner().public(), &owner()).await,
        acl_member(&network, "f", owner().public(), &owner()).await,
    ];
    for ([d, mut l], before, now) in [(ungated, 10, 13), (gated, 11, 14), (with_owner, 12, 15)] {
        // Its Hello is answered with the version it would need.
        let to = l.membership.onion_addr().clone();
        let mut stream = network.transport().dial(MAP, &to).await.unwrap();
        let incoming = l.listener.accept().await.unwrap();
        stream.write_all(&[0, 0, 0, 2, before, 0]).await.unwrap();
        let accepted = l.gatekeeper.accept(incoming, None).await;
        assert!(
            matches!(accepted, Err(HandshakeError::UnsupportedVersion(v)) if v == u32::from(before)),
            "{accepted:?}"
        );
        let mut reply = Vec::new();
        stream.read_to_end(&mut reply).await.unwrap();
        assert_eq!(reply, [0, 0, 0, 3, 1, now, now]);

        // And one that is dialed is reported as older.
        let dialed = dial_refused_by(&d, l, before).await;
        assert!(
            matches!(
                dialed,
                Err(HandshakeError::Unsupported {
                    peer: PeerVersion::Older,
                    ..
                })
            ),
            "{dialed:?}"
        );
    }
}

#[tokio::test]
async fn a_full_acl_from_the_owner_and_every_manager_fits_the_handshake() {
    let network = MemoryNetwork::new();
    let managers: Vec<SigningKey> = (0..ManagersList::MAX_MANAGERS as u32)
        .map(|n| {
            let mut secret = [0x77; 32];
            secret[..4].copy_from_slice(&n.to_be_bytes());
            SigningKey::from_bytes(secret)
        })
        .collect();
    let mut held = RoleSnapshots::new(MAP, owner().public());
    let list = ManagersList::sign(
        &owner(),
        1,
        managers.iter().map(SigningKey::public).collect(),
    );
    held.insert(Snapshot::Managers(list.unwrap()));
    let full: Vec<u64> = (0..Acl::MAX_CHARACTERS as u64)
        .map(|c| 1 << 40 | c)
        .collect();
    for signer in managers.iter().chain([&owner()]) {
        let acl = Acl::sign(signer, 7, true, full.clone()).unwrap();
        held.insert(Snapshot::Acl(acl));
    }
    assert_eq!(held.roles().acls().count(), ManagersList::MAX_MANAGERS + 1);

    let d = acl_member(&network, "dialer", owner().public(), &managers[0]).await;
    let mut l = acl_member(&network, "listener", owner().public(), &owner()).await;
    let mut d_gate = FakeGate::passing(&[1]);
    d_gate.snapshots = Some(held.clone());
    let mut l_gate = FakeGate::passing(&[2]);
    let e = epoch(1, 5);
    let (dialed, accepted) =
        gated_handshake(&d, &mut d_gate, Some(e), &mut l, &mut l_gate, Some(e)).await;
    assert!(dialed.is_ok(), "{dialed:?}");
    assert!(accepted.is_ok(), "{accepted:?}");
    let (taken, _) = &l_gate.taken[0];
    assert_eq!(taken.roles(), held.roles());
}

// --- Fetching snapshots with no character switched on (ADR 0018, #410) ---

#[tokio::test]
async fn a_member_fetching_snapshots_swaps_them_then_closes_before_any_gate_token() {
    let network = MemoryNetwork::new();
    let (d_key, l_key) = (
        SigningKey::from_bytes([41; 32]),
        SigningKey::from_bytes([42; 32]),
    );
    let d = acl_member(&network, "dialer", owner().public(), &d_key).await;
    let mut l = acl_member(&network, "listener", owner().public(), &l_key).await;
    let mut d_gate = FakeGate::passing(&[1]);
    d_gate.snapshots = Some(holding_acl(1, &[100]));
    let mut l_gate = FakeGate::passing(&[2]);
    l_gate.snapshots = Some(holding_acl(2, &[100, 200]));

    for _ in 0..=FAILURES_BEFORE_BACKOFF {
        let to = l.membership.onion_addr().clone();
        let stream = d.network.transport().dial(MAP, &to).await.unwrap();
        let incoming = l.listener.accept().await.unwrap();
        let (fetched, accepted) = tokio::join!(
            fetch_roles(stream, &d.membership, &to, &mut d_gate),
            l.gatekeeper
                .accept_gated(incoming, Some(epoch(1, 5)), &mut l_gate),
        );
        assert!(fetched.is_ok(), "{fetched:?}");
        // Not a failure the listener backs off from, nor a refusal.
        assert!(
            matches!(&accepted, Err(HandshakeError::Fetched { peer }) if peer == d.membership.onion_addr()),
            "{accepted:?}"
        );
    }

    let (from_listener, _) = &d_gate.taken[0];
    let (from_dialer, _) = &l_gate.taken[0];
    assert_eq!(from_listener.roles().acl().unwrap().version(), 2);
    assert_eq!(from_dialer.roles().acl().unwrap().version(), 1);
    let d_addr = d.membership.onion_addr().public_key();
    assert_eq!(from_dialer.address_of(d_key.public()), Some(d_addr));
    // Neither side was asked for, or shown, a gate token.
    assert!(!d_gate.asked_for_tokens && !l_gate.asked_for_tokens);
    assert!(d_gate.checked().is_empty() && l_gate.checked().is_empty());
}
