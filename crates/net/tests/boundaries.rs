//! `net` never touches the file system and depends on nothing that dials
//! anything (security invariant 1). The Arti transport (#53) lives in its
//! own crate, `crates/net-arti`, so these lists stay as they are; that
//! crate has its own boundaries test.

use std::path::Path;

const ALLOWED_DEPENDENCIES: &[&str] = &[
    "data-encoding",
    "getrandom",
    "hkdf",
    "hmac",
    "polarized-core",
    "postcard",
    "serde",
    "sha2",
    "sha3",
    "tokio",
];
const ALLOWED_TOKIO_FEATURES: &[&str] = &["io-util", "sync", "time"];
const FORBIDDEN_IN_SOURCE: &[&str] = &["std::fs", "tokio::fs", "std::net", "tokio::net", "File::"];

fn crate_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn depends_only_on_the_allowed_crates() {
    let manifest = std::fs::read_to_string(crate_dir().join("Cargo.toml")).unwrap();
    let deps = manifest
        .split("[dependencies]")
        .nth(1)
        .unwrap()
        .split("\n[")
        .next()
        .unwrap();
    for line in deps.lines().filter(|l| !l.trim().is_empty()) {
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
fn source_has_no_file_system_or_socket_access() {
    for entry in std::fs::read_dir(crate_dir().join("src")).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for word in FORBIDDEN_IN_SOURCE {
            assert!(!text.contains(word), "{} uses {word}", path.display());
        }
    }
}
