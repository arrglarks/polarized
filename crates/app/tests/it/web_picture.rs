//! The web's picture of each map is kept for the UI and goes with the map
//! (#688 D30, D31).

use std::path::Path;

use crate::common::kill_world::released;
use crate::common::{Recorder, offline_login};
use polarized_app::topic::{LeaveOutcome, UiMapId};
use polarized_app::{ErrorKind, Shell};

async fn open(dir: &Path) -> Shell<Recorder> {
    Shell::open(dir, Recorder::default(), offline_login())
        .await
        .unwrap()
}

/// Whether `text` is in any file under the data directory `dir`. The app's
/// `LOCK` is left out: Windows refuses to read it while the app is open.
fn is_on_disk(dir: &Path, text: &str) -> bool {
    is_under(dir, text, &dir.join("LOCK"))
}

fn is_under(dir: &Path, text: &str, lock: &Path) -> bool {
    std::fs::read_dir(dir).unwrap().any(|entry| {
        let path = entry.unwrap().path();
        if path == lock {
            return false;
        }
        if path.is_dir() {
            return is_under(&path, text, lock);
        }
        let bytes = std::fs::read(&path).unwrap();
        bytes.windows(text.len()).any(|w| w == text.as_bytes())
    })
}

#[tokio::test]
async fn each_maps_picture_is_there_again_after_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let alt = shell.create_map("Alt".into()).await.unwrap();
    let third = shell.create_map("Third".into()).await.unwrap();
    for (map, picture) in [(&home, "old"), (&alt, "alt's"), (&home, "home's")] {
        let saved = shell.save_web_picture(map.clone(), picture.into()).await;
        saved.unwrap();
    }
    shell.shutdown().await;
    drop(shell);
    released(tmp.path()).await;

    let shell = open(tmp.path()).await;
    let picture = async |map: &UiMapId| shell.get_web_picture(map.clone()).await.unwrap();
    assert_eq!(picture(&home).await.as_deref(), Some("home's"));
    assert_eq!(picture(&alt).await.as_deref(), Some("alt's"));
    assert_eq!(picture(&third).await, None);
    shell.shutdown().await;
}

#[tokio::test]
async fn leaving_a_map_deletes_its_picture_and_no_other() {
    let tmp = tempfile::tempdir().unwrap();
    let shell = open(tmp.path()).await;
    let home = shell.create_map("Home".into()).await.unwrap();
    let alt = shell.create_map("Alt".into()).await.unwrap();
    for (map, picture) in [(&home, "home's picture"), (&alt, "alt's picture")] {
        let saved = shell.save_web_picture(map.clone(), picture.into()).await;
        saved.unwrap();
    }
    assert!(is_on_disk(tmp.path(), "home's picture"));

    let left = shell.leave_map(home.clone()).await.unwrap();
    assert_eq!(left, LeaveOutcome::Left);
    assert!(!is_on_disk(tmp.path(), "home's picture"));
    assert!(is_on_disk(tmp.path(), "alt's picture"));

    // One the UI saves too late is refused.
    let late = shell.save_web_picture(home.clone(), "home's picture".into());
    assert_eq!(late.await.unwrap_err().kind, ErrorKind::UnknownMap);
    let gone = shell.get_web_picture(home).await;
    assert_eq!(gone.unwrap_err().kind, ErrorKind::UnknownMap);
    assert!(!is_on_disk(tmp.path(), "home's picture"));
    shell.shutdown().await;
}
