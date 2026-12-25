//! The Arti transport is `net`'s one deliberate exception to "dials nothing
//! and touches no files" (see `crates/net/tests/it/boundaries.rs`), and only
//! through Arti: it opens no sockets of its own, so every connection goes
//! through Tor to a `.onion` address (security invariant 1). Its only file
//! access is deleting a forgotten map's keys.
//!
//! A new dependency here must be added to the list knowingly.

use std::path::Path;

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "arti-client",
    "futures",
    // Only to compile liblzma in, which Arti already uses.
    "liblzma-sys",
    "polarized-core",
    "polarized-net",
    "rustls",
    "tokio",
    "tor-cell",
    "tor-hsservice",
    "tor-keymgr",
    "tor-proto",
    "tor-rtcompat",
];
/// No native-tls/OpenSSL, no vendored OpenSSL (`static`), nothing
/// experimental.
const FORBIDDEN_ARTI_FEATURES: &[&str] = &[
    "native-tls",
    "\"static\"",
    "experimental",
    "experimental-api",
];
const ALLOWED_TOKIO_FEATURES: &[&str] = &["macros", "rt", "sync", "time"];
const FORBIDDEN_IN_SOURCE: &[&str] = &["std::net", "tokio::net", "TcpStream", "UdpSocket"];

fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn dependencies() -> String {
    let manifest = std::fs::read_to_string(crate_dir().join("Cargo.toml")).unwrap();
    manifest
        .split("[dependencies]")
        .nth(1)
        .unwrap()
        .split("\n[")
        .next()
        .unwrap()
        .to_owned()
}

#[test]
fn depends_only_on_the_allowed_crates() {
    let deps = dependencies();
    for line in deps.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('"') || line == "] }" {
            continue;
        }
        let name = line.split('=').next().unwrap().trim();
        assert!(
            ALLOWED_DEPENDENCIES.contains(&name),
            "unexpected dependency {name}"
        );
        if name == "tokio" {
            let features = line.split("features").nth(1).unwrap();
            for f in features.split('"').skip(1).step_by(2) {
                assert!(ALLOWED_TOKIO_FEATURES.contains(&f), "tokio feature {f}");
            }
        }
    }
}

#[test]
fn arti_is_built_without_openssl_or_experimental_features() {
    let deps = dependencies();
    let arti = deps.split("arti-client").nth(1).unwrap();
    let arti = &arti[..arti.find(']').unwrap()];
    assert!(arti.contains("default-features = false"));
    for f in FORBIDDEN_ARTI_FEATURES {
        assert!(!arti.contains(f), "arti-client feature {f}");
    }
    for line in deps.lines().filter(|l| l.starts_with("tor-")) {
        for f in FORBIDDEN_ARTI_FEATURES {
            assert!(!line.contains(f), "{line}");
        }
    }
}

#[test]
fn source_opens_no_sockets_of_its_own() {
    for entry in std::fs::read_dir(crate_dir().join("src")).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for word in FORBIDDEN_IN_SOURCE {
            assert!(!text.contains(word), "{} uses {word}", path.display());
        }
    }
}
