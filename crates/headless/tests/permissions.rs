//! Who can reach the always-on member's data directory and control
//! socket: only its user, whatever the umask. A test binary of its own, as
//! it sets the process's umask.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use polarized_headless::control::{self, Request};
use polarized_headless::gate::Eve;
use polarized_headless::{Config, client};
use polarized_runtime::MemoryNetwork;

fn mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[tokio::test(flavor = "multi_thread")]
async fn the_data_directory_and_control_socket_are_its_users_only_under_a_lax_umask() {
    // SAFETY: umask has no preconditions; this binary has no other test.
    unsafe { libc::umask(0o002) };
    let tmp = tempfile::tempdir().unwrap();

    // `run` on a data directory that doesn't exist yet.
    let dir = tmp.path().join("run");
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(polarized_headless::run(
        Config::new(&dir, Eve::from_env()),
        MemoryNetwork::new().transport(),
        None,
        async move {
            let _ = stopped.await;
        },
    ));
    let start = std::time::Instant::now();
    while control::send(&dir, &Request::List).await.is_err() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "run never answered"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&control::socket_path(&dir)), 0o600);
    let names = names(&dir);
    assert!(
        names
            .iter()
            .all(|n| !n.starts_with("control") || n == control::SOCKET),
        "{names:?}"
    );
    stop.send(()).unwrap();
    task.await.unwrap().unwrap();

    // A subcommand on one that doesn't exist yet, with nothing running.
    let dir = tmp.path().join("stopped");
    client::request(&Config::new(&dir, Eve::from_env()), &Request::List)
        .await
        .unwrap();
    assert_eq!(mode(&dir), 0o700);
}
