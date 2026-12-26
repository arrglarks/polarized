//! Asking the user for a folder, in the system's own dialog (F9 of #541).
//!
//! The dialog is `rfd`'s, not that of Tauri's plugin, which would let the UI
//! open it too and bring in a plugin for the file system. On Linux it is the
//! desktop portal's, or Zenity's where there is none.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use tauri::Manager;

/// Asks the user for a folder: the system's dialog in the app, a stand-in
/// in tests.
pub trait FolderPicker: Send + Sync + 'static {
    /// Shows a dialog titled `title` that starts in `start`, whether or not
    /// that is there, and waits for the user. `None` if they cancel it. An
    /// error is why there was no dialog.
    ///
    /// Called on a thread of its own, which nothing else waits for.
    fn pick_folder(&self, title: &str, start: Option<&Path>) -> Result<Option<PathBuf>, String>;
}

/// A picker that is always cancelled, without a dialog.
pub(crate) struct NoFolderPicker;

impl FolderPicker for NoFolderPicker {
    fn pick_folder(&self, _: &str, _: Option<&Path>) -> Result<Option<PathBuf>, String> {
        Ok(None)
    }
}

/// The system's own dialog, in front of the app's window.
pub struct SystemFolderPicker {
    app: tauri::AppHandle,
}

impl SystemFolderPicker {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl FolderPicker for SystemFolderPicker {
    fn pick_folder(&self, title: &str, start: Option<&Path>) -> Result<Option<PathBuf>, String> {
        let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
        if let Some(start) = start.and_then(existing_folder) {
            dialog = dialog.set_directory(start);
        }
        // Only the main thread may open a dialog on a Mac. It doesn't wait
        // for the answer, or the window would freeze.
        let (opened, answer) = mpsc::channel();
        let app = self.app.clone();
        self.app
            .run_on_main_thread(move || {
                if let Some(window) = app.webview_windows().values().next() {
                    dialog = dialog.set_parent(window);
                }
                let _ = opened.send(dialog.pick_folder());
            })
            .map_err(|e| e.to_string())?;
        let answer = answer.recv().map_err(|_| "the app is quitting")?;
        let picked = tauri::async_runtime::block_on(answer);
        Ok(picked.map(|folder| folder.path().to_owned()))
    }
}

/// `folder`, or the closest one above it that is there: Windows and Zenity
/// don't start in one that isn't.
#[cfg(not(target_os = "macos"))]
fn existing_folder(folder: &Path) -> Option<&Path> {
    folder.ancestors().find(|folder| folder.is_dir())
}

/// `folder`. The dialog copes with one that isn't there, and looking would
/// have macOS ask the user for permission (F3).
#[cfg(target_os = "macos")]
fn existing_folder(folder: &Path) -> Option<&Path> {
    Some(folder)
}
