//! A gated map's access policy (ADR 0014) and its canonical byte form.

use polarized_core::{AccessPolicy, InvalidAccessPolicy};

#[test]
fn has_one_canonical_byte_form() {
    let policy = AccessPolicy::new(vec![98_000_002, 98_000_001], vec![99_000_001]).unwrap();
    assert_eq!(
        policy.to_bytes(),
        [
            2, 0x05, 0xd7, 0x5c, 0x81, 0x05, 0xd7, 0x5c, 0x82, // corps
            1, 0x05, 0xe6, 0x9e, 0xc1, // alliances
        ]
    );
    assert_eq!(policy.corp_ids(), [98_000_001, 98_000_002]);
    assert_eq!(policy.alliance_ids(), [99_000_001]);
    assert_eq!(AccessPolicy::from_bytes(&policy.to_bytes()), Ok(policy));
}

#[test]
fn new_sorts_and_drops_duplicates() {
    let a = AccessPolicy::new(vec![3, 1, 3], vec![]).unwrap();
    assert_eq!(a.corp_ids(), [1, 3]);
    assert_eq!(a, AccessPolicy::new(vec![1, 3], vec![]).unwrap());
}

#[test]
fn holds_one_to_sixteen_ids_in_total() {
    assert_eq!(
        AccessPolicy::new(vec![], vec![]),
        Err(InvalidAccessPolicy::Empty)
    );
    assert!(AccessPolicy::new((1..=10).collect(), (1..=6).collect()).is_ok());
    assert_eq!(
        AccessPolicy::new((1..=10).collect(), (1..=7).collect()),
        Err(InvalidAccessPolicy::TooMany(17))
    );
    // Duplicates count once.
    assert!(AccessPolicy::new(vec![1; 20], vec![]).is_ok());
}

#[test]
fn a_character_passes_if_its_corp_or_alliance_is_listed() {
    let policy = AccessPolicy::new(vec![10], vec![20]).unwrap();
    assert!(policy.passes(10, None));
    assert!(policy.passes(10, Some(21)));
    assert!(policy.passes(11, Some(20)));
    assert!(!policy.passes(11, Some(21)));
    assert!(!policy.passes(11, None));
    assert!(!policy.passes(20, None), "a corp ID isn't an alliance ID");
}

#[test]
fn reading_rejects_anything_non_canonical() {
    let read = AccessPolicy::from_bytes;
    // Unsorted, duplicated.
    assert_eq!(
        read(&[2, 0, 0, 0, 2, 0, 0, 0, 1, 0]),
        Err(InvalidAccessPolicy::NotCanonical)
    );
    assert_eq!(
        read(&[0, 2, 0, 0, 0, 1, 0, 0, 0, 1]),
        Err(InvalidAccessPolicy::NotCanonical)
    );
    // Empty, oversized.
    assert_eq!(read(&[0, 0]), Err(InvalidAccessPolicy::Empty));
    let mut big = vec![17];
    for id in 1..=17u32 {
        big.extend_from_slice(&id.to_be_bytes());
    }
    big.push(0);
    assert_eq!(read(&big), Err(InvalidAccessPolicy::TooMany(17)));
    // Cut short, or with more after it.
    assert_eq!(read(&[1, 0, 0, 0]), Err(InvalidAccessPolicy::Truncated));
    assert_eq!(read(&[1, 0, 0, 0, 1]), Err(InvalidAccessPolicy::Truncated));
    assert_eq!(
        read(&[1, 0, 0, 0, 1, 0, 9]),
        Err(InvalidAccessPolicy::TrailingBytes)
    );
}

#[test]
fn read_prefix_returns_the_bytes_after_it() {
    let (policy, rest) = AccessPolicy::read_prefix(&[0, 1, 0, 0, 0, 7, 0xaa, 0xbb]).unwrap();
    assert_eq!(policy.alliance_ids(), [7]);
    assert_eq!(rest, [0xaa, 0xbb]);
}

#[test]
fn deserialising_validates() {
    let policy = AccessPolicy::new(vec![1], vec![2]).unwrap();
    let json = serde_json::to_string(&policy).unwrap();
    assert_eq!(json, r#"{"corp_ids":[1],"alliance_ids":[2]}"#);
    assert_eq!(serde_json::from_str::<AccessPolicy>(&json).unwrap(), policy);
    assert!(serde_json::from_str::<AccessPolicy>(r#"{"corp_ids":[],"alliance_ids":[]}"#).is_err());
}
