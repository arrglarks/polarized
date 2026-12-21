use polarized_core::{AccessPolicy, InvalidAccessPolicy, MapId, MapName, SigningPublicKey};
use polarized_net::{Invite, InviteError, MapSecret, OnionAddr};

fn addr(n: u8) -> OnionAddr {
    OnionAddr::from_public_key([n; 32])
}

fn invite(addresses: usize) -> Invite {
    Invite::new(
        MapId([7; 16]),
        MapSecret([9; 32]),
        MapName::new("Wolves chain".into()).unwrap(),
        (1..=addresses as u8).map(addr).collect(),
    )
    .unwrap()
}

/// Encodes a payload the way a v1 writer would, so tests can build invalid
/// invites: `polarized:` + lowercase base32 of payload + checksum.
fn encode_raw(payload: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut bytes = payload.to_vec();
    bytes.extend_from_slice(&Sha256::digest(payload)[..4]);
    format!(
        "polarized:{}",
        data_encoding::BASE32_NOPAD
            .encode(&bytes)
            .to_ascii_lowercase()
    )
}

fn payload(version: u8, name: &[u8], addresses: u8) -> Vec<u8> {
    let mut p = vec![version];
    p.extend_from_slice(&[7; 16]);
    p.extend_from_slice(&[9; 32]);
    p.push(name.len() as u8);
    p.extend_from_slice(name);
    p.push(addresses);
    for n in 1..=addresses {
        p.extend_from_slice(&addr(n).public_key());
    }
    p
}

#[test]
fn round_trips() {
    let original = invite(3);
    let text = original.to_string();
    let decoded: Invite = text.parse().unwrap();
    assert_eq!(decoded, original);
    assert_eq!(decoded.map_id(), MapId([7; 16]));
    assert_eq!(decoded.secret(), &MapSecret([9; 32]));
    assert_eq!(decoded.name().as_str(), "Wolves chain");
    assert_eq!(decoded.addresses(), &[addr(1), addr(2), addr(3)]);
}

#[test]
fn is_lowercase_base32_behind_the_prefix() {
    let text = invite(3).to_string();
    let body = text.strip_prefix("polarized:").unwrap();
    assert!(
        body.chars()
            .all(|c| c.is_ascii_lowercase() || ('2'..='7').contains(&c))
    );
}

#[test]
fn three_addresses_take_about_295_characters() {
    // A realistic 25-byte name. Addresses are stored as 32-byte keys, so this
    // comes out a little shorter than ADR 0006's estimate.
    let invite = Invite::new(
        MapId([7; 16]),
        MapSecret([9; 32]),
        MapName::new("Hole Control alliance map".into()).unwrap(),
        (1..=3).map(addr).collect(),
    )
    .unwrap();
    let len = invite.to_string().len();
    assert!((280..=300).contains(&len), "{len} characters");
}

#[test]
fn surrounding_whitespace_is_trimmed() {
    let text = format!("  \n\t{}\r\n ", invite(2));
    assert_eq!(text.parse::<Invite>().unwrap(), invite(2));
}

#[test]
fn matches_the_documented_layout() {
    assert_eq!(
        encode_raw(&payload(1, b"Wolves chain", 3))
            .parse::<Invite>()
            .unwrap(),
        invite(3)
    );
}

#[test]
fn rejects_an_unknown_version() {
    for version in [0, 4, 255] {
        assert_eq!(
            encode_raw(&payload(version, b"Wolves chain", 1)).parse::<Invite>(),
            Err(InviteError::UnknownVersion(version))
        );
    }
}

#[test]
fn rejects_a_bad_checksum() {
    let mut text = invite(2).to_string();
    // Flip one character in the middle of the payload.
    let i = text.len() / 2;
    let c = if &text[i..=i] == "a" { "b" } else { "a" };
    text.replace_range(i..=i, c);
    assert_eq!(text.parse::<Invite>(), Err(InviteError::BadChecksum));
}

#[test]
fn rejects_a_truncated_paste() {
    let text = invite(3).to_string();
    for cut in [1, 8, 40, text.len() - 11] {
        let short = &text[..text.len() - cut];
        assert!(
            matches!(
                short.parse::<Invite>(),
                Err(InviteError::BadChecksum | InviteError::Truncated | InviteError::NotBase32)
            ),
            "cut {cut}: {:?}",
            short.parse::<Invite>()
        );
    }
    assert_eq!("polarized:".parse::<Invite>(), Err(InviteError::Truncated));
}

#[test]
fn rejects_more_than_eight_addresses() {
    assert_eq!(
        encode_raw(&payload(1, b"x", 9)).parse::<Invite>(),
        Err(InviteError::TooManyAddresses)
    );
    let nine = (1..=9).map(addr).collect();
    assert_eq!(
        Invite::new(
            MapId([7; 16]),
            MapSecret([9; 32]),
            MapName::new("x".into()).unwrap(),
            nine
        ),
        Err(InviteError::TooManyAddresses)
    );
    assert!(encode_raw(&payload(1, b"x", 8)).parse::<Invite>().is_ok());
}

#[test]
fn rejects_an_over_long_or_invalid_name() {
    assert!(
        encode_raw(&payload(1, &[b'a'; 64], 1))
            .parse::<Invite>()
            .is_ok()
    );
    assert_eq!(
        encode_raw(&payload(1, &[b'a'; 65], 1)).parse::<Invite>(),
        Err(InviteError::NameTooLong)
    );
    assert_eq!(
        encode_raw(&payload(1, &[0xff, 0xfe], 1)).parse::<Invite>(),
        Err(InviteError::InvalidName)
    );
    assert_eq!(
        encode_raw(&payload(1, b"", 1)).parse::<Invite>(),
        Err(InviteError::InvalidName)
    );
}

#[test]
fn rejects_trailing_bytes_and_other_text() {
    let mut p = payload(1, b"x", 1);
    p.push(0);
    assert_eq!(
        encode_raw(&p).parse::<Invite>(),
        Err(InviteError::TrailingBytes)
    );
    assert_eq!("hello".parse::<Invite>(), Err(InviteError::MissingPrefix));
    assert_eq!(
        "polarized:abcdefg1".parse::<Invite>(),
        Err(InviteError::NotBase32)
    );
}

#[test]
fn debug_does_not_show_the_secret() {
    let shown = format!("{:?}", invite(1));
    assert!(!shown.contains("9, 9"), "{shown}");
}

fn policy() -> AccessPolicy {
    AccessPolicy::new(vec![98_000_001, 98_000_002], vec![99_000_001]).unwrap()
}

/// A v2 payload: the v1 fields with `policy` (raw bytes) after the name.
fn payload_v2(policy: &[u8], addresses: u8) -> Vec<u8> {
    let name = b"Wolves chain";
    let mut p = vec![2];
    p.extend_from_slice(&[7; 16]);
    p.extend_from_slice(&[9; 32]);
    p.push(name.len() as u8);
    p.extend_from_slice(name);
    p.extend_from_slice(policy);
    p.push(addresses);
    for n in 1..=addresses {
        p.extend_from_slice(&addr(n).public_key());
    }
    p
}

#[test]
fn an_ungated_invite_has_no_policy_and_is_v1() {
    let text = invite(1).to_string();
    assert_eq!(text.parse::<Invite>().unwrap().policy(), None);
    assert_eq!(text, encode_raw(&payload(1, b"Wolves chain", 1)));
}

#[test]
fn a_gated_invite_is_v2_with_the_policy_after_the_name() {
    let gated = invite(2).with_policy(policy());
    assert_eq!(gated.policy(), Some(&policy()));
    let text = gated.to_string();
    assert_eq!(text, encode_raw(&payload_v2(&policy().to_bytes(), 2)));
    assert_eq!(text.parse::<Invite>().unwrap(), gated);
}

#[test]
fn a_full_policy_adds_about_106_characters() {
    let full = AccessPolicy::new((1..=16).collect(), vec![]).unwrap();
    let ungated = invite(3).to_string().len();
    let gated = invite(3).with_policy(full).to_string().len();
    assert!(
        (105..=107).contains(&(gated - ungated)),
        "{ungated} -> {gated}"
    );
}

#[test]
fn a_v2_reader_rejects_a_non_canonical_policy() {
    let cases: [(&[u8], InvalidAccessPolicy); 4] = [
        // Unsorted corps.
        (
            &[2, 0, 0, 0, 2, 0, 0, 0, 1, 0],
            InvalidAccessPolicy::NotCanonical,
        ),
        // A duplicated alliance.
        (
            &[0, 2, 0, 0, 0, 1, 0, 0, 0, 1],
            InvalidAccessPolicy::NotCanonical,
        ),
        // Empty.
        (&[0, 0], InvalidAccessPolicy::Empty),
        // 17 IDs.
        (
            &[
                16, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0, 6, 0, 0,
                0, 7, 0, 0, 0, 8, 0, 0, 0, 9, 0, 0, 0, 10, 0, 0, 0, 11, 0, 0, 0, 12, 0, 0, 0, 13,
                0, 0, 0, 14, 0, 0, 0, 15, 0, 0, 0, 16, 1, 0, 0, 0, 1,
            ],
            InvalidAccessPolicy::TooMany(17),
        ),
    ];
    for (bytes, why) in cases {
        assert_eq!(
            encode_raw(&payload_v2(bytes, 1)).parse::<Invite>(),
            Err(InviteError::BadPolicy(why)),
            "{bytes:?}"
        );
    }
}

fn owner() -> SigningPublicKey {
    SigningPublicKey::from_bytes([5; 32])
}

/// A v3 payload: the v2 fields with the founding owner key after the
/// policy.
fn payload_v3(owner: &[u8; 32], addresses: u8) -> Vec<u8> {
    let mut p = payload_v2(&policy().to_bytes(), addresses);
    p[0] = 3;
    let at = 1 + 16 + 32 + 1 + b"Wolves chain".len() + policy().to_bytes().len();
    p.splice(at..at, owner.iter().copied());
    p
}

#[test]
fn a_gated_invite_with_an_owner_key_is_v3_with_the_key_after_the_policy() {
    let gated = invite(2).with_policy(policy()).with_owner_key(owner());
    assert_eq!(gated.owner_key(), Some(owner()));
    let text = gated.to_string();
    assert_eq!(text, encode_raw(&payload_v3(&[5; 32], 2)));
    let read: Invite = text.parse().unwrap();
    assert_eq!(read, gated);
    assert_eq!(read.policy(), Some(&policy()));
    assert_eq!(read.owner_key(), Some(owner()));
}

#[test]
fn a_v2_invite_still_reads_and_writes_without_an_owner_key() {
    let text = encode_raw(&payload_v2(&policy().to_bytes(), 1));
    let read: Invite = text.parse().unwrap();
    assert_eq!(read.owner_key(), None);
    assert_eq!(read.to_string(), text);
}

#[test]
fn an_owner_key_without_a_policy_is_left_out() {
    let text = invite(1).with_owner_key(owner()).to_string();
    assert_eq!(text, encode_raw(&payload(1, b"Wolves chain", 1)));
    assert_eq!(text.parse::<Invite>().unwrap().owner_key(), None);
}

#[test]
fn a_v3_invite_cut_inside_the_owner_key_is_truncated() {
    let mut p = payload_v3(&[5; 32], 0);
    p.truncate(p.len() - 1 - 16);
    assert_eq!(
        encode_raw(&p).parse::<Invite>(),
        Err(InviteError::Truncated)
    );
}
