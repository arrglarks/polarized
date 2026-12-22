use std::time::Duration;

use polarized_core::SystemId;
use polarized_net::{
    CharacterPresence, FrameError, FrameReader, GateReason, MAX_GATE_TOKEN_BYTES,
    MAX_PRESENCE_FRAME, MAX_ROLES_FRAME, MAX_SYNC_BYTES, PeerMsg, PresenceSnapshot, Reported, Ship,
    write_msg,
};
use tokio::io::{AsyncWriteExt, duplex};

fn presence() -> PresenceSnapshot {
    PresenceSnapshot {
        seq: 3,
        characters: vec![
            CharacterPresence {
                character_id: 2_112_000_001,
                name: "Ann Scout".into(),
                online: true,
                system: Reported::Known(SystemId(31_000_005)),
                ship: Reported::Known(Ship {
                    type_id: 11_188,
                    name: Some("Ann's Buzzard".into()),
                }),
            },
            // Location hidden, ship shown without its name.
            CharacterPresence {
                character_id: 2_112_000_003,
                name: "Ann Covert".into(),
                online: true,
                system: Reported::Hidden,
                ship: Reported::Known(Ship {
                    type_id: 11_188,
                    name: None,
                }),
            },
            // Ship hidden, location not known yet.
            CharacterPresence {
                character_id: 2_112_000_004,
                name: "Ann Hauler".into(),
                online: true,
                system: Reported::Unknown,
                ship: Reported::Hidden,
            },
            CharacterPresence {
                character_id: 2_112_000_002,
                name: "Ann Alt".into(),
                online: false,
                system: Reported::Unknown,
                ship: Reported::Unknown,
            },
        ],
    }
}

async fn read_raw(bytes: Vec<u8>) -> Result<PeerMsg, FrameError> {
    let (mut tx, rx) = duplex(1 << 16);
    tokio::spawn(async move {
        let _ = tx.write_all(&bytes).await;
    });
    FrameReader::new(rx).read().await
}

fn frame(body: &[u8]) -> Vec<u8> {
    let mut f = (body.len() as u32).to_be_bytes().to_vec();
    f.extend_from_slice(body);
    f
}

#[tokio::test]
async fn messages_round_trip() {
    let (mut a, b) = duplex(1 << 16);
    let msgs = vec![
        PeerMsg::Presence(presence()),
        PeerMsg::Sync(vec![1, 2, 3]),
        PeerMsg::Sync(Vec::new()),
        PeerMsg::Presence(PresenceSnapshot::default()),
        PeerMsg::GateDrop(GateReason::NotAllowed),
        PeerMsg::GateDrop(GateReason::Unverifiable),
        PeerMsg::GateToken {
            token: "eyJ.a.b".into(),
        },
        PeerMsg::GateForget {
            character_id: 2_112_000_001,
        },
        PeerMsg::Roles {
            entries: vec![vec![2, 1, 2], vec![3]],
        },
    ];
    let sent = msgs.clone();
    tokio::spawn(async move {
        for m in &sent {
            write_msg(&mut a, m).await.unwrap();
        }
    });
    let mut r = FrameReader::new(b);
    for m in msgs {
        assert_eq!(r.read().await.unwrap(), m);
    }
    assert!(matches!(r.read().await, Err(FrameError::Closed)));
}

#[tokio::test]
async fn a_sync_message_of_4_mib_goes_through_and_more_is_refused() {
    let (mut a, b) = duplex(1 << 16);
    let big = PeerMsg::Sync(vec![7; MAX_SYNC_BYTES]);
    let sent = big.clone();
    let writer = tokio::spawn(async move {
        write_msg(&mut a, &sent).await.unwrap();
        write_msg(&mut a, &PeerMsg::Sync(vec![7; MAX_SYNC_BYTES + 1])).await
    });
    let mut r = FrameReader::new(b);
    assert_eq!(r.read().await.unwrap(), big);
    assert!(matches!(
        writer.await.unwrap(),
        Err(FrameError::TooLarge { .. })
    ));
}

#[tokio::test]
async fn an_oversized_frame_header_is_refused_before_its_body_arrives() {
    let header = (MAX_SYNC_BYTES as u32 + 1024).to_be_bytes().to_vec();
    let mut bytes = header;
    bytes.push(0); // Sync tag, then nothing more
    assert!(matches!(
        read_raw(bytes).await,
        Err(FrameError::TooLarge { .. })
    ));
    assert!(matches!(
        read_raw(u32::MAX.to_be_bytes().to_vec()).await,
        Err(FrameError::TooLarge { .. })
    ));
}

#[tokio::test]
async fn a_gate_drop_is_a_small_frame_and_padding_is_refused() {
    // The `GateDrop` tag, then `NotAllowed`, then one byte too many.
    assert_eq!(
        read_raw(frame(&[2, 1])).await.unwrap(),
        PeerMsg::GateDrop(GateReason::NotAllowed)
    );
    assert!(matches!(
        read_raw(frame(&[2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])).await,
        Err(FrameError::TooLarge { .. })
    ));
}

#[tokio::test]
async fn presence_over_4_kib_is_refused() {
    let mut big = presence();
    big.characters[0].name = "x".repeat(MAX_PRESENCE_FRAME);
    let mut body = vec![1u8]; // Presence tag
    body.extend_from_slice(&postcard::to_allocvec(&big).unwrap());
    assert!(matches!(
        read_raw(frame(&body)).await,
        Err(FrameError::TooLarge { .. })
    ));

    let (mut a, _b) = duplex(1 << 16);
    assert!(matches!(
        write_msg(&mut a, &PeerMsg::Presence(big)).await,
        Err(FrameError::TooLarge { .. })
    ));
}

#[tokio::test]
async fn gate_tokens_of_a_few_kib_go_through_and_bigger_ones_are_refused() {
    let (mut a, b) = duplex(1 << 16);
    let token = PeerMsg::GateToken {
        token: "t".repeat(MAX_GATE_TOKEN_BYTES),
    };
    let sent = token.clone();
    let writer = tokio::spawn(async move {
        write_msg(&mut a, &sent).await.unwrap();
        let too_big = PeerMsg::GateToken {
            token: "t".repeat(MAX_GATE_TOKEN_BYTES + 1),
        };
        write_msg(&mut a, &too_big).await
    });
    let mut r = FrameReader::new(b);
    assert_eq!(r.read().await.unwrap(), token);
    assert!(matches!(
        writer.await.unwrap(),
        Err(FrameError::TooLarge { .. })
    ));

    // A reader refuses an oversized one from its header and tag alone.
    let mut bytes = ((MAX_GATE_TOKEN_BYTES + 64) as u32).to_be_bytes().to_vec();
    bytes.push(3); // GateToken tag, then nothing more
    assert!(matches!(
        read_raw(bytes).await,
        Err(FrameError::TooLarge { .. })
    ));
}

#[tokio::test]
async fn an_unknown_message_type_is_refused() {
    for tag in [6u8, 9, 0x7f, 0x80] {
        assert!(
            matches!(
                read_raw(frame(&[tag, 0, 0])).await,
                Err(FrameError::UnknownType)
            ),
            "tag {tag}"
        );
    }
}

#[tokio::test]
async fn garbage_is_an_error_never_a_panic() {
    // Empty frame, a Sync whose length runs past the frame, trailing bytes,
    // a presence that is cut short, and invalid UTF-8 in a name.
    let mut valid_presence = vec![1u8];
    valid_presence.extend_from_slice(&postcard::to_allocvec(&presence()).unwrap());
    let mut trailing = valid_presence.clone();
    trailing.push(0);
    let mut bad_utf8 = valid_presence.clone();
    let name_at = valid_presence.windows(3).position(|w| w == b"Ann").unwrap();
    bad_utf8[name_at] = 0xff;
    for body in [
        vec![],
        vec![0, 10, 1, 2],
        trailing,
        valid_presence[..valid_presence.len() - 3].to_vec(),
        bad_utf8,
    ] {
        assert!(
            matches!(read_raw(frame(&body)).await, Err(FrameError::Malformed)),
            "{body:?}"
        );
    }

    // Pseudo-random bytes: any error is fine, a panic or a hang is not.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    for _ in 0..500 {
        let len = (seed % 64) as usize;
        let bytes: Vec<u8> = (0..len)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed as u8
            })
            .collect();
        let _ = tokio::time::timeout(Duration::from_secs(1), read_raw(bytes))
            .await
            .expect("a reader on a closed stream finishes");
    }
}

#[tokio::test]
async fn a_stream_cut_mid_frame_is_an_error() {
    let mut bytes = frame(&[0, 3, 1, 2, 3]);
    bytes.truncate(6);
    assert!(matches!(read_raw(bytes).await, Err(FrameError::Io(_))));
}

#[tokio::test]
async fn reading_is_cancel_safe() {
    let (mut tx, rx) = duplex(1 << 16);
    let mut r = FrameReader::new(rx);
    let mut bytes = Vec::new();
    write_msg(&mut bytes, &PeerMsg::Sync(vec![5; 100]))
        .await
        .unwrap();
    tx.write_all(&bytes[..50]).await.unwrap();
    // A read cancelled half-way through a frame loses nothing.
    assert!(
        tokio::time::timeout(Duration::from_millis(20), r.read())
            .await
            .is_err()
    );
    tx.write_all(&bytes[50..]).await.unwrap();
    assert_eq!(r.read().await.unwrap(), PeerMsg::Sync(vec![5; 100]));
}

#[tokio::test]
async fn roles_of_up_to_their_cap_go_through_and_bigger_ones_are_refused() {
    let (mut a, b) = duplex(1 << 16);
    // 1.1 MB of entries, a little under the cap.
    let entries = vec![vec![2; 8000]; 140];
    let roles = PeerMsg::Roles { entries };
    let sent = roles.clone();
    let writer = tokio::spawn(async move {
        write_msg(&mut a, &sent).await.unwrap();
        let too_big = PeerMsg::Roles {
            entries: vec![vec![2; MAX_ROLES_FRAME]],
        };
        write_msg(&mut a, &too_big).await
    });
    let mut r = FrameReader::new(b);
    assert_eq!(r.read().await.unwrap(), roles);
    assert!(matches!(
        writer.await.unwrap(),
        Err(FrameError::TooLarge { .. })
    ));

    let mut bytes = ((MAX_ROLES_FRAME + 1) as u32).to_be_bytes().to_vec();
    bytes.push(5); // Roles tag, then nothing more
    assert!(matches!(
        read_raw(bytes).await,
        Err(FrameError::TooLarge { .. })
    ));
}
