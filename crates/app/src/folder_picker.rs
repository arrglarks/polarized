//! Asking the user for a folder, in the system's own dialog (F9 of #541).
//!
//! On Windows and a Mac `rfd` opens it, as it does for Tauri's plugin, which
//! would bring in one for the file system too. On Linux it is GTK's own, which
//! is there with the webview. `rfd` would need the desktop portal or Zenity,
//! which many tiling window managers lack, and couldn't tell that from a
//! cancelled dialog.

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
        let title = title.to_owned();
        let start = start.and_then(existing_folder).map(Path::to_owned);
        let (answer, answered) = mpsc::channel();
        let app = self.app.clone();
        // Only the main thread may open a dialog. It doesn't wait for the
        // answer, or the window would freeze.
        self.app
            .run_on_main_thread(move || {
                let window = app.webview_windows().into_values().next();
                open_dialog(window, title, start, answer);
            })
            .map_err(|e| e.to_string())?;
        answered.recv().map_err(|_| "the app is quitting".into())
    }
}

/// Opens the dialog in front of `window`, starting in `start`. What the user
/// picks goes to `answer`, or `None` if they cancel.
#[cfg(target_os = "linux")]
fn open_dialog(
    window: Option<tauri::WebviewWindow>,
    title: String,
    start: Option<PathBuf>,
    answer: mpsc::Sender<Option<PathBuf>>,
) {
    use gtk::prelude::*;

    let window = window.and_then(|window| window.gtk_window().ok());
    let action = gtk::FileChooserAction::SelectFolder;
    let dialog = gtk::FileChooserNative::new(Some(&title), window.as_ref(), action, None, None);
    dialog.set_modal(true);
    if let Some(start) = start {
        dialog.set_current_folder(start);
    }
    gtk::glib::MainContext::default().spawn_local(async move {
        let is_picked = dialog.run_future().await == gtk::ResponseType::Accept;
        let _ = answer.send(dialog.filename().filter(|_| is_picked));
        dialog.destroy();
    });
}

#[cfg(not(target_os = "linux"))]
fn open_dialog(
    window: Option<tauri::WebviewWindow>,
    title: String,
    start: Option<PathBuf>,
    answer: mpsc::Sender<Option<PathBuf>>,
) {
    let mut dialog = rfd::AsyncFileDialog::new().set_title(title);
    if let Some(window) = &window {
        dialog = dialog.set_parent(window);
    }
    if let Some(start) = start {
        dialog = dialog.set_directory(start);
    }
    let picked = dialog.pick_folder();
    tauri::async_runtime::spawn(async move {
        let picked = picked.await;
        let _ = answer.send(picked.map(|folder| folder.path().to_owned()));
    });
}

/// `folder`, or the closest one above it that is there, as the dialog
/// starts anywhere else if it isn't.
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
