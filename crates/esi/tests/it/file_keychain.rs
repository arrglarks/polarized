//! The always-on member's token store: gate logins' refresh tokens in a
//! file only its user can read (ADR 0001), never a tracking login's.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;

use polarized_esi::{FileKeychain, Keychain, KeychainError, RefreshToken};

const ARR: u64 = 2112625428;
const BEE: u64 = 2112000001;

fn token(secret: &str) -> RefreshToken {
    RefreshToken::new(secret.to_owned())
}

fn mode(path: &std::path::Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_gate_login_is_kept_in_a_file_only_its_user_can_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gate-logins");
    let store = FileKeychain::new(&path);

    store.save_gate(ARR, &token("arr-refresh")).unwrap();
    store.save_gate(BEE, &token("bee-refresh")).unwrap();

    assert_eq!(mode(&path), 0o600);
    // Another process (a later run) reads what this one wrote.
    let again = FileKeychain::new(&path);
    assert_eq!(again.load_gate(ARR).unwrap(), Some(token("arr-refresh")));
    assert_eq!(again.load_gate(BEE).unwrap(), Some(token("bee-refresh")));
    assert_eq!(again.load_gate(1).unwrap(), None);
}

#[test]
fn a_gate_login_saved_again_replaces_the_old_one_and_deleting_removes_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = FileKeychain::new(dir.path().join("gate-logins"));
    store.save_gate(ARR, &token("old")).unwrap();
    store.save_gate(ARR, &token("new")).unwrap();
    assert_eq!(store.load_gate(ARR).unwrap(), Some(token("new")));

    store.delete_gate(ARR).unwrap();
    store.delete_gate(ARR).unwrap();

    assert_eq!(store.load_gate(ARR).unwrap(), None);
}

#[test]
fn no_file_yet_means_no_gate_logins() {
    let dir = tempfile::tempdir().unwrap();
    let store = FileKeychain::new(dir.path().join("gate-logins"));
    assert_eq!(store.load_gate(ARR).unwrap(), None);
    store.delete_gate(ARR).unwrap();
}

#[test]
fn a_file_other_users_can_read_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gate-logins");
    let store = FileKeychain::new(&path);
    store.save_gate(ARR, &token("arr-refresh")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

    let refused = store.load_gate(ARR).unwrap_err();

    assert!(matches!(refused, KeychainError::File(_)), "{refused:?}");
    let message = refused.to_string();
    assert!(message.contains("other users can read"), "{message}");
    assert!(message.contains("chmod 600"), "{message}");
    assert!(message.contains(&path.display().to_string()), "{message}");
    // Nor is it written to.
    assert!(store.save_gate(BEE, &token("bee-refresh")).is_err());
    assert_eq!(mode(&path), 0o644);
}

#[test]
fn a_file_other_users_can_write_to_is_refused_saying_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gate-logins");
    let store = FileKeychain::new(&path);
    store.save_gate(ARR, &token("arr-refresh")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o620)).unwrap();

    let refused = store.load_gate(ARR).unwrap_err();

    let message = refused.to_string();
    assert!(message.contains("other users can write to it"), "{message}");
    assert!(!message.contains("can read"), "{message}");
    assert!(message.contains("chmod 600"), "{message}");
    assert!(store.save_gate(BEE, &token("bee-refresh")).is_err());
    assert_eq!(mode(&path), 0o620);
}

#[test]
fn a_file_another_user_owns_is_refused() {
    use std::os::unix::fs::MetadataExt;
    // /etc/hosts is root's everywhere this runs.
    let path = std::path::Path::new("/etc/hosts");
    let me = tempfile::tempfile().unwrap().metadata().unwrap().uid();
    if std::fs::metadata(path).unwrap().uid() == me {
        return; // Running as root: nothing here is another user's.
    }
    let store = FileKeychain::new(path);

    let refused = store.load_gate(ARR).unwrap_err();

    let message = refused.to_string();
    assert!(message.contains("another user"), "{message}");
    assert!(message.contains("/etc/hosts"), "{message}");
}

#[test]
fn a_tracking_login_can_not_be_stored() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gate-logins");
    let store = FileKeychain::new(&path);

    let refused = store.save(ARR, &token("tracking-refresh")).unwrap_err();

    assert!(
        refused.to_string().contains("tracking"),
        "{refused}: says why"
    );
    assert_eq!(store.load(ARR).unwrap(), None);
    assert!(!path.exists(), "nothing was written");
    // Logging a character out deletes both; there is no tracking one.
    store.delete(ARR).unwrap();
}
