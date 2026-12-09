//! The Arti transport's keys, without the network: nothing here bootstraps,
//! so nothing here talks to Tor.

use std::path::Path;

use polarized_core::MapId;
use polarized_net::Transport;
use polarized_net_arti::ArtiTransport;

fn map(n: u8) -> MapId {
    MapId([n; 16])
}

/// Every file under `dir`, as paths relative to it.
fn files_under(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries {
            let path = e.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else {
                out.push(path.strip_prefix(dir).unwrap().display().to_string());
            }
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_maps_keys_live_under_the_tor_directory_under_its_nickname() {
    let data = tempfile::tempdir().unwrap();
    let tor_dir = data.path().join("tor");
    let transport = ArtiTransport::open(&tor_dir).await.unwrap();

    let _listener = transport.listen(map(1), "pz-aaaa").await.unwrap();

    let files = files_under(&tor_dir);
    assert!(
        files.iter().any(|f| f.contains("pz-aaaa")),
        "no key file names the nickname: {files:?}"
    );
}

/// Security invariant 3: onion keys are files only their owner can read.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn key_files_are_private_to_their_owner() {
    use std::os::unix::fs::PermissionsExt;

    let data = tempfile::tempdir().unwrap();
    let tor_dir = data.path().join("tor");
    let transport = ArtiTransport::open(&tor_dir).await.unwrap();
    let _listener = transport.listen(map(1), "pz-aaaa").await.unwrap();

    let keys: Vec<String> = files_under(&tor_dir)
        .into_iter()
        .filter(|f| f.contains("pz-aaaa"))
        .collect();
    assert!(!keys.is_empty());
    for f in keys {
        let mode = std::fs::metadata(tor_dir.join(&f))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "{f} has mode {mode:o}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_maps_get_different_addresses() {
    let data = tempfile::tempdir().unwrap();
    let transport = ArtiTransport::open(&data.path().join("tor")).await.unwrap();

    let a = transport.listen(map(1), "pz-aaaa").await.unwrap();
    let b = transport.listen(map(2), "pz-bbbb").await.unwrap();

    assert_ne!(a.onion_addr(), b.onion_addr());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_map_keeps_its_address_across_restarts() {
    let data = tempfile::tempdir().unwrap();
    let tor_dir = data.path().join("tor");
    let first = {
        let transport = ArtiTransport::open(&tor_dir).await.unwrap();
        let listener = transport.listen(map(1), "pz-aaaa").await.unwrap();
        listener.onion_addr().clone()
    };

    let transport = ArtiTransport::open(&tor_dir).await.unwrap();
    let again = transport.listen(map(1), "pz-aaaa").await.unwrap();

    assert_eq!(again.onion_addr(), &first);
}

#[tokio::test(flavor = "multi_thread")]
async fn forgetting_a_map_deletes_its_keys_and_only_its_keys() {
    let data = tempfile::tempdir().unwrap();
    let tor_dir = data.path().join("tor");
    let transport = ArtiTransport::open(&tor_dir).await.unwrap();
    let gone = transport.listen(map(1), "pz-aaaa").await.unwrap();
    let kept = transport.listen(map(2), "pz-bbbb").await.unwrap();
    let kept_files: Vec<String> = files_under(&tor_dir)
        .into_iter()
        .filter(|f| f.contains("pz-bbbb"))
        .collect();

    transport.forget(map(1), "pz-aaaa").await.unwrap();

    let files = files_under(&tor_dir);
    assert!(
        !files.iter().any(|f| f.contains("pz-aaaa")),
        "the forgotten map left files behind: {files:?}"
    );
    for f in &kept_files {
        assert!(files.contains(f), "{f} was deleted too");
    }
    // The other map keeps its address; the forgotten one gets a new one.
    let kept_addr = kept.onion_addr().clone();
    drop(kept);
    let kept_again = transport.listen(map(2), "pz-bbbb").await.unwrap();
    let new = transport.listen(map(1), "pz-aaaa").await.unwrap();
    assert_eq!(kept_again.onion_addr(), &kept_addr);
    assert_ne!(new.onion_addr(), gone.onion_addr());
}
