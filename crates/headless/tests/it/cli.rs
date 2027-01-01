//! The `polarized-headless` binary as a process.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use polarized_core::System;
use polarized_net::MapSecret;
use polarized_runtime::{
    AccessPolicy, Character, Installation, Invite, MapId, MapName, MemoryNetwork, Offline,
    SystemId, Timestamp,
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
    invite_to(7, gated)
}

fn invite_to(map: u8, gated: bool) -> String {
    invite_listing(map, gated, &["someone"])
}

/// An invite to map `map` that lists the members `nicknames`.
fn invite_listing(map: u8, gated: bool, nicknames: &[&str]) -> String {
    let addresses = nicknames.iter().map(|n| MemoryNetwork::address_of(n));
    let invite = Invite::new(
        MapId([map; 16]),
        MapSecret([9; 32]),
        MapName::new("Gated".into()).unwrap(),
        addresses.collect(),
    )
    .unwrap();
    let invite = if gated {
        invite.with_policy(AccessPolicy::new(vec![98000001], vec![]).unwrap())
    } else {
        invite
    };
    invite.to_string()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn joining_a_gated_map_needs_a_character_and_writes_nothing_without_one() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");

    let out = run(&["join", &invite(true), "--data-dir", data.to_str().unwrap()]);

    assert!(!out.status.success());
    assert!(stderr(&out).contains("--character"), "{}", stderr(&out));
    assert!(!data.exists(), "the data directory was created");
}

#[test]
fn joining_a_gated_map_needs_a_character_with_a_gate_login_and_writes_nothing_without_one() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let dir = data.to_str().unwrap();

    // Nothing at all here yet.
    let out = run(&[
        "join",
        &invite(true),
        "--character",
        "Arr Glarks",
        "--data-dir",
        dir,
    ]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("polarized-headless login"),
        "{}",
        stderr(&out)
    );
    assert!(!data.exists(), "the data directory was created");

    // An installation, with a character logged in but with no gate login
    // here, and nothing running on it.
    let out = run(&["--data-dir", dir, "join", &invite(false)]);
    assert!(out.status.success(), "{}", stderr(&out));
    add_character(&data, 2112625428, "Arr Glarks");
    let before = snapshot(&data);
    for (character, says) in [
        ("--character=2112000001", "no character"),
        ("--character=2112625428", "no gate login"),
        ("--character=arr glarks", "no gate login"),
    ] {
        let out = run(&["--data-dir", dir, "join", &invite_to(8, true), character]);
        assert!(!out.status.success(), "{character}");
        assert!(stderr(&out).contains(says), "{character}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("polarized-headless login"),
            "{}",
            stderr(&out)
        );
        assert_eq!(snapshot(&data), before, "{character}: something changed");
    }
}

/// Adds a character to the installation in `data`, as `login` would but
/// with no gate login.
fn add_character(data: &Path, id: u64, name: &str) {
    let name = name.to_owned();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let installation = Installation::open(data, Offline).await.unwrap();
        installation
            .update_characters(move |list| list.push(Character { id, name }))
            .await
            .unwrap();
        installation.shutdown().await.unwrap();
    });
}

/// Every file and directory under `dir`, with each file's contents.
fn snapshot(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Option<Vec<u8>>> {
    let mut found = std::collections::BTreeMap::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(dir) = todo.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.insert(path.clone(), None);
                todo.push(path);
            } else {
                found.insert(path.clone(), Some(fs::read(&path).unwrap()));
            }
        }
    }
    found
}

#[test]
fn joining_an_ungated_map_switches_no_character_on() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");

    let out = run(&[
        "join",
        &invite(false),
        "--character",
        "Arr Glarks",
        "--data-dir",
        data.to_str().unwrap(),
    ]);

    assert!(!out.status.success());
    assert!(stderr(&out).contains("ungated"), "{}", stderr(&out));
    assert!(!data.exists(), "the data directory was created");
}

#[test]
fn joining_a_map_it_is_in_adds_the_invites_addresses_while_nothing_runs() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let dir = data.to_str().unwrap();
    let join = |invite: &str| run(&["--data-dir", dir, "join", invite]);
    let out = join(&invite(false));
    assert!(out.status.success(), "{}", stderr(&out));
    let map = MapId([7; 16]);

    let second = invite_listing(7, false, &["one", "someone", "two"]);
    let out = join(&second);
    assert!(out.status.success(), "{}", stderr(&out));
    let map_label = format!("{map} (not arrived yet)");
    assert_eq!(stdout(&out), format!("added 2 addresses to {map_label}\n"));
    let list = stdout(&run(&["--data-dir", dir, "list"]));
    for member in ["someone", "one", "two"] {
        let address = MemoryNetwork::address_of(member);
        assert!(list.contains(address.as_str()), "{member}: {list}");
    }

    let out = join(&second);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        format!("you already had every address in this invite to {map_label}; trying them again\n")
    );

    // The same map ID, but gated.
    let map_json = data.join("maps").join(map.to_string()).join("map.json");
    let before = fs::read(&map_json).unwrap();
    let out = join(&invite_listing(7, true, &["three"]));
    assert!(!out.status.success());
    assert!(stderr(&out).contains("doesn't match"), "{}", stderr(&out));
    assert_eq!(fs::read(&map_json).unwrap(), before);
}

#[test]
fn joining_a_gated_map_it_is_in_needs_no_character_and_switches_none_on() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let dir = data.to_str().unwrap();
    // A character with no gate login here, so it couldn't be switched on.
    add_character(&data, 2112625428, "Arr Glarks");
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let installation = Installation::open(&data, Offline).await.unwrap();
        let invite = invite(true).parse().unwrap();
        installation.join(invite).await.unwrap();
        installation.shutdown().await.unwrap();
    });
    let map = MapId([7; 16]);

    let second = invite_listing(7, true, &["one"]);
    let out = run(&["--data-dir", dir, "join", &second]);
    assert!(out.status.success(), "{}", stderr(&out));
    let added = format!("added 1 address to {map} (not arrived yet)\n");
    assert_eq!(stdout(&out), added);

    let third = invite_listing(7, true, &["two"]);
    let character = "--character=Arr Glarks";
    let out = run(&["--data-dir", dir, "join", &third, character]);
    assert!(out.status.success(), "{}", stderr(&out));
    let said = stdout(&out);
    assert!(said.starts_with(&added), "{said}");
    assert!(said.contains("polarized-headless switch"), "{said}");
    let characters = stdout(&run(&["--data-dir", dir, "characters"]));
    assert!(characters.contains("switched on in no map"), "{characters}");
}

#[test]
fn switch_is_refused_on_an_ungated_map() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let dir = data.to_str().unwrap();
    let out = run(&["--data-dir", dir, "join", &invite(false)]);
    assert!(out.status.success(), "{}", stderr(&out));
    let map = MapId([7; 16]).to_string();

    let out = run(&["--data-dir", dir, "switch", &map, "Arr Glarks", "on"]);

    assert!(!out.status.success());
    assert!(stderr(&out).contains("ungated"), "{}", stderr(&out));
}

#[test]
fn characters_lists_none_before_a_login() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let dir = data.to_str().unwrap();
    let out = run(&["--data-dir", dir, "join", &invite(false)]);
    assert!(out.status.success(), "{}", stderr(&out));

    let out = run(&["--data-dir", dir, "characters"]);

    assert!(out.status.success(), "{}", stderr(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("polarized-headless login"), "{stdout}");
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
