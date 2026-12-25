use polarized_net::OnionAddr;

// Real, well-known v3 addresses (valid checksum and version byte).
const TOR_PROJECT: &str = "2gzyxa5ihm7nsggfxnu52rck2vv4rvmdlkiu3zzui5du4xyclen53wid.onion";
const DUCKDUCKGO: &str = "duckduckgogg42xjoc72x3sjasowoarfbgcmvfimaftt6twagswzczad.onion";

#[test]
fn parses_valid_v3_addresses() {
    for s in [TOR_PROJECT, DUCKDUCKGO] {
        let addr: OnionAddr = s.parse().unwrap();
        assert_eq!(addr.to_string(), s);
    }
}

#[test]
fn refuses_anything_but_a_v3_onion() {
    let bad_checksum = TOR_PROJECT.replacen("2gzy", "3gzy", 1);
    let bad_version = {
        // The last base32 character carries the version byte (3).
        let mut s = TOR_PROJECT.to_string();
        s.replace_range(55..56, "e");
        s
    };
    let host = &TOR_PROJECT[..56];
    for s in [
        "",
        "127.0.0.1",
        "::1",
        "[::1]",
        "192.168.1.20:9050",
        "example.com",
        "localhost",
        ".onion",
        "onion",
        // v2 (16 characters)
        "expyuzz4wqqyqhjn.onion",
        // one character short / long
        &TOR_PROJECT[1..],
        &format!("a{TOR_PROJECT}"),
        // not base32 (contains 1 and 8)
        "2gzyxa5ihm7nsggfxnu52rck2vv4rvmdlkiu3zzui5du4xyclen51wi8.onion",
        &bad_checksum,
        &bad_version,
        // subdomain, port, scheme, whitespace, wrong or missing suffix
        &format!("www.{TOR_PROJECT}"),
        &format!("{TOR_PROJECT}:80"),
        &format!("http://{TOR_PROJECT}"),
        &format!(" {TOR_PROJECT}"),
        host,
        &format!("{host}.onion."),
        &format!("{host}.com"),
    ] {
        assert!(s.parse::<OnionAddr>().is_err(), "accepted {s:?}");
    }
}

#[test]
fn upper_case_is_normalised_to_lower_case() {
    let addr: OnionAddr = TOR_PROJECT.to_uppercase().parse().unwrap();
    assert_eq!(addr.to_string(), TOR_PROJECT);
}

#[test]
fn round_trips_through_its_public_key() {
    let addr: OnionAddr = DUCKDUCKGO.parse().unwrap();
    assert_eq!(OnionAddr::from_public_key(addr.public_key()), addr);
}
