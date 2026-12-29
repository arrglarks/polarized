use std::time::Duration;

use polarized_core::{Kill, KillmailId, SystemId, Timestamp};
use polarized_net::{
    CharacterPresence, FrameError, FrameReader, GateReason, KillNews, MAX_GATE_TOKEN_BYTES,
    MAX_KILLS_FRAME, MAX_KILLS_PER_MESSAGE, MAX_ONLINE_ENTRIES, MAX_ONLINE_FRAME,
    MAX_PRESENCE_BYTES, MAX_ROLES_FRAME, MAX_SYNC_BYTES, OnlineEntry, PeerMsg, Presence,
    PresenceSnapshot, Reported, Ship, write_msg,
};
use tokio::io::{AsyncWriteExt, duplex};

/// The sender itself, with four characters.
fn entry() -> OnlineEntry {
    OnlineEntry {
        member: [7; 32],
        age_ms: 1_500,
        snapshot: PresenceSnapshot {
            run: 1_798_113_600_000,
            seq: 3,
            presence: Presence::Online(characters()),
        },
    }
}

/// A member with nothing to show.
fn bare_entry(n: u8, presence: Presence) -> OnlineEntry {
    OnlineEntry {
        member: [n; 32],
        age_ms: 0,
        snapshot: PresenceSnapshot {
            run: 1,
            seq: 1,
            presence,
        },
    }
}

fn characters() -> Vec<CharacterPresence> {
    vec![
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
    ]
}

/// An ordinary kill: a Rifter in J150625, at 2026-12-24T12:00:00Z.
fn kill() -> Kill {
    Kill {
        id: KillmailId(140_000_001),
        system: SystemId(31_001_827),
        killed_at: Timestamp(1_798_113_600_000),
        ship_type: 587,
        npc_only: true,
        isk: Some(12_345_678),
    }
}

/// The kill that takes the most bytes, which only a hostile member makes.
fn largest_kill() -> Kill {
    Kill {
        id: KillmailId(u64::MAX),
        system: SystemId(u32::MAX),
        killed_at: Timestamp(i64::from(u32::MAX) * 1000),
        ship_type: u32::MAX,
        npc_only: false,
        isk: Some(u64::MAX),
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
        PeerMsg::Online(vec![entry(), bare_entry(2, Presence::Online(Vec::new()))]),
        PeerMsg::Sync(vec![1, 2, 3]),
        PeerMsg::Sync(Vec::new()),
        PeerMsg::Online(vec![bare_entry(3, Presence::Gone)]),
        PeerMsg::Surplus,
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
        PeerMsg::Kills(KillNews {
            kills: vec![kill(), largest_kill()],
            number: Some(100_000_001),
        }),
        PeerMsg::Kills(KillNews {
            kills: Vec::new(),
            number: Some(u64::MAX),
        }),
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

/// `entry`, with characters that take `bytes` encoded.
fn entry_of_size(bytes: usize) -> OnlineEntry {
    let mut only = characters().remove(0);
    only.name = String::new();
    let empty = postcard::to_allocvec(&vec![only.clone()]).unwrap().len();
    // The name's length takes one byte more past 127.
    only.name = "x".repeat(bytes - empty - 1);
    let characters = vec![only];
    assert_eq!(postcard::to_allocvec(&characters).unwrap().len(), bytes);
    OnlineEntry {
        snapshot: PresenceSnapshot {
            presence: Presence::Online(characters),
            ..entry().snapshot
        },
        ..entry()
    }
}

fn online_frame(entries: &[OnlineEntry]) -> Vec<u8> {
    let mut body = vec![1u8]; // Online tag
    body.extend_from_slice(&postcard::to_allocvec(entries).unwrap());
    frame(&body)
}

#[tokio::test]
async fn one_members_characters_take_at_most_4_kib_on_the_online_list() {
    let fits = vec![entry_of_size(MAX_PRESENCE_BYTES)];
    let read = read_raw(online_frame(&fits)).await.unwrap();
    assert_eq!(read, PeerMsg::Online(fits));

    let big = vec![entry_of_size(MAX_PRESENCE_BYTES + 1)];
    assert!(matches!(
        read_raw(online_frame(&big)).await,
        Err(FrameError::TooLarge { .. })
    ));
    assert!(matches!(
        write_msg(&mut Vec::new(), &PeerMsg::Online(big)).await,
        Err(FrameError::TooLarge { .. })
    ));
}

#[tokio::test]
async fn an_online_list_has_at_most_100_entries_and_32_kib() {
    assert_eq!((MAX_ONLINE_ENTRIES, MAX_ONLINE_FRAME), (100, 32 * 1024));
    let bare = bare_entry(1, Presence::Online(Vec::new()));
    let full = PeerMsg::Online(vec![bare.clone(); 100]);
    let mut written = Vec::new();
    write_msg(&mut written, &full).await.unwrap();
    assert_eq!(read_raw(written).await.unwrap(), full);

    let too_many = vec![bare; 101];
    assert!(matches!(
        read_raw(online_frame(&too_many)).await,
        Err(FrameError::Malformed)
    ));
    assert!(matches!(
        write_msg(&mut Vec::new(), &PeerMsg::Online(too_many)).await,
        Err(FrameError::Malformed)
    ));

    // Too big is known from the header.
    let mut bytes = ((MAX_ONLINE_FRAME + 1) as u32).to_be_bytes().to_vec();
    bytes.push(1); // Online tag, then nothing more
    assert!(matches!(
        read_raw(bytes).await,
        Err(FrameError::TooLarge { .. })
    ));
}

/// The bytes are the protocol: a change here takes new protocol versions
/// for all three kinds of map (ADR 0022).
#[tokio::test]
async fn an_online_list_is_these_bytes() {
    let one = OnlineEntry {
        age_ms: 300,
        snapshot: PresenceSnapshot {
            run: 5,
            seq: 6,
            presence: Presence::Online(vec![CharacterPresence {
                character_id: 9,
                name: "Al".into(),
                online: true,
                system: Reported::Known(SystemId(4)),
                ship: Reported::Hidden,
            }]),
        },
        ..entry()
    };
    let msg = PeerMsg::Online(vec![one, bare_entry(8, Presence::Gone)]);
    let mut body = vec![1, 2]; // The type, and two entries
    body.extend([7; 32]); // The member's onion key
    body.extend([0xac, 0x02]); // 300 ms old
    body.extend([5, 6]); // Run and number
    body.extend([0, 1]); // Online, with one character
    body.extend([9, 2, b'A', b'l', 1, 0, 4, 2]);
    body.extend([8; 32]);
    body.extend([0, 1, 1, 1]); // Just now, run 1, number 1, gone

    let mut written = Vec::new();
    write_msg(&mut written, &msg).await.unwrap();
    assert_eq!(written, frame(&body));
    assert_eq!(read_raw(written).await.unwrap(), msg);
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
    for tag in [8u8, 9, 0x7f, 0x80] {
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
    // an online list that is cut short, and invalid UTF-8 in a name.
    let valid_presence = online_frame(&[entry()]).split_off(4);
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

/// The bytes are the protocol: a change here takes new protocol versions
/// for all three kinds of map (ADR 0019).
#[tokio::test]
async fn a_kill_message_is_these_bytes() {
    let without_value = Kill {
        id: KillmailId(1),
        npc_only: false,
        isk: None,
        ..kill()
    };
    let msg = PeerMsg::Kills(KillNews {
        kills: vec![kill(), without_value],
        number: Some(100_000_001),
    });
    #[rustfmt::skip]
    let body = [
        6, // The type
        2, // Kills
        0x81, 0xf6, 0xe0, 0x42, // Killmail ID 140,000,001
        0xe3, 0x99, 0xe4, 0x0e, // System 31,001,827
        0xc0, 0x92, 0xb4, 0xd9, 0x06, // 1,798,113,600 s after 1970
        0xcb, 0x04, // Type 587
        1, // Only NPCs did it
        1, 0xce, 0xc2, 0xf1, 0x05, // 12,345,678 ISK
        1, // Killmail ID 1
        0xe3, 0x99, 0xe4, 0x0e,
        0xc0, 0x92, 0xb4, 0xd9, 0x06,
        0xcb, 0x04,
        0,
        0, // No value
        1, 0x81, 0xc2, 0xd7, 0x2f, // Feed number 100,000,001
    ];

    let mut written = Vec::new();
    write_msg(&mut written, &msg).await.unwrap();

    assert_eq!(written, frame(&body));
    assert_eq!(read_raw(written).await.unwrap(), msg);
}

#[tokio::test]
async fn a_kills_time_is_sent_in_whole_seconds_that_fit() {
    for (killed_at, arrives) in [
        (1_798_113_600_999, 1_798_113_600_000),
        // Before 1970, and after 2106.
        (-1, 0),
        (i64::MAX, i64::from(u32::MAX) * 1000),
    ] {
        let sent = Kill {
            killed_at: Timestamp(killed_at),
            ..kill()
        };
        let news = KillNews {
            kills: vec![sent],
            number: None,
        };
        let mut written = Vec::new();
        write_msg(&mut written, &PeerMsg::Kills(news))
            .await
            .unwrap();
        let PeerMsg::Kills(news) = read_raw(written).await.unwrap() else {
            panic!("it is a kill message");
        };
        assert_eq!(news.kills[0].killed_at, Timestamp(arrives));
    }
}

#[tokio::test]
async fn at_most_200_kills_go_through_and_they_always_fit() {
    assert_eq!((MAX_KILLS_PER_MESSAGE, MAX_KILLS_FRAME), (200, 8 * 1024));
    let full = PeerMsg::Kills(KillNews {
        kills: vec![largest_kill(); 200],
        number: Some(u64::MAX),
    });
    let mut written = Vec::new();
    write_msg(&mut written, &full).await.unwrap();
    assert_eq!(read_raw(written).await.unwrap(), full);

    let news = KillNews {
        kills: vec![kill(); 201],
        number: None,
    };
    let mut body = vec![6u8]; // Kills tag
    body.extend_from_slice(&postcard::to_allocvec(&news).unwrap());
    assert!(body.len() < MAX_KILLS_FRAME, "too many, not too big");
    assert!(matches!(
        read_raw(frame(&body)).await,
        Err(FrameError::Malformed)
    ));
    assert!(matches!(
        write_msg(&mut Vec::new(), &PeerMsg::Kills(news)).await,
        Err(FrameError::Malformed)
    ));
}

#[tokio::test]
async fn a_kill_message_over_8_kib_is_refused_from_its_header() {
    let mut bytes = ((MAX_KILLS_FRAME + 1) as u32).to_be_bytes().to_vec();
    bytes.push(6); // Kills tag, then nothing more
    assert!(matches!(
        read_raw(bytes).await,
        Err(FrameError::TooLarge { .. })
    ));
}
