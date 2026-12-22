//! The `polarized-headless` binary as a process.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use polarized_core::System;
use polarized_net::MapSecret;
use polarized_runtime::{
    AccessPolicy, Installation, Invite, MapId, MapName, MemoryNetwork, Offline, SystemId, Timestamp,
};

fn headless() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_polarized-headless"));
    // Keep the developer's own defaults out of it.
    command
        .env_remove("STATE_DIRECTORY")
        .env_remove("XDG_DATA_HOME")
        .env_remove("JOURNAL_STREAM");
    command
}

fn run(args: &[&str]) -> Output {
    headless().args(args).output().unwrap()
}

fn invite(gated: bool) -> String {
    let invite = Invite::new(
        MapId([7; 16]),
        MapSecret([9; 32]),
        MapName::new("Gated".into()).unwrap(),
        vec![MemoryNetwork::address_of("someone")],
    )
    .unwrap();
    let invite = if gated {
        invite.with_policy(AccessPolicy::new(vec![98000001], vec![]).unwrap())
    } else {
        invite
    };
    invite.to_string()
}

#[test]
fn join_refuses_a_gated_invite_and_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");

    let out = run(&["join", &invite(true), "--data-dir", data.to_str().unwrap()]);

    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("gated maps aren't supported yet"),
        "{stderr}"
    );
    assert!(!data.exists(), "the data directory was created");
}

#[test]
fn join_writes_an_ungated_map_while_nothing_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");

    let out = run(&["--data-dir", data.to_str().unwrap(), "join", &invite(false)]);

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(data.join("maps").join(MapId([7; 16]).to_string()).exists());
    let out = run(&["--data-dir", data.to_str().unwrap(), "list"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains(&MapId([7; 16]).to_string()), "{stdout}");
    assert!(stdout.contains("isn't running"), "{stdout}");
}

#[test]
fn the_data_directory_defaults_to_state_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let state = tmp.path().join("state");

    let out = headless()
        .env("STATE_DIRECTORY", &state)
        .args(["join", &invite(false)])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(state.join("maps").exists());
}

#[test]
fn unknown_subcommands_are_refused() {
    let out = run(&["frobnicate"]);
    assert_eq!(out.status.code(), Some(2));
}

/// How many change files wait to be compacted under `dir`.
fn change_files(dir: &Path) -> usize {
    let mut count = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            count += change_files(&path);
        } else if path.parent().unwrap().file_name().unwrap() == "changes" {
            count += 1;
        }
    }
    count
}

/// Copies a data directory as a crash would leave it (without `LOCK`).
fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "LOCK" {
            continue;
        }
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[tokio::test]
async fn run_compacts_every_map_and_exits_0_on_sigterm() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    // Two maps with changes not yet compacted, as after a crash.
    let source = Installation::open(tmp.path().join("source"), Offline)
        .await
        .unwrap();
    for name in ["One", "Two"] {
        let map = source
            .create_map(MapName::new(name.into()).unwrap())
            .await
            .unwrap();
        map.put_system(System::new(SystemId(31000001), Timestamp(1)))
            .await
            .unwrap();
    }
    copy_dir(&tmp.path().join("source"), &data);
    source.shutdown().await.unwrap();
    assert!(change_files(&data) >= 2);

    // `--offline`: no Tor, so the test needs no network.
    let mut child = headless()
        .args(["run", "--offline", "--data-dir", data.to_str().unwrap()])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !data.join("control.sock").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "run never came up"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let pid = i32::try_from(child.id()).unwrap();
    let start = Instant::now();
    assert_eq!(unsafe { libc::kill(pid, libc::SIGTERM) }, 0);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "run didn't stop in time"
        );
        std::thread::sleep(Duration::from_millis(20));
    };

    assert!(status.success(), "{status:?}");
    assert_eq!(change_files(&data), 0, "every map compacted");
    assert!(!data.join("control.sock").exists());
}
