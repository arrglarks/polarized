//! Reading probe-scanner pastes from the clipboard without Ctrl+V (#13).
//!
//! [`Shell::watch_clipboard`](crate::Shell::watch_clipboard) reads the
//! clipboard's text every [`CLIPBOARD_POLL`] on a thread of its own, and at
//! once when the window gains focus. [`Seen`] makes sure each text is
//! handled once.
//!
//! On GNOME Wayland, which has no data-control protocol, `arboard` falls
//! back to X11 through Xwayland by itself; `GDK_BACKEND=x11` isn't needed
//! and shouldn't be recommended.

use std::time::Duration;

/// How often the clipboard is read.
pub const CLIPBOARD_POLL: Duration = Duration::from_millis(400);

/// Where the clipboard's text comes from: the system clipboard in the app,
/// a fake in tests.
pub trait Clipboard: Send + 'static {
    /// The clipboard's text, or `None` if it holds none (such as an image,
    /// or nothing). An error is worth retrying later.
    fn read_text(&mut self) -> Result<Option<String>, String>;

    /// Puts `text` on the clipboard, such as an invite.
    fn write_text(&mut self, text: &str) -> Result<(), String>;
}

/// The system clipboard, through `arboard`. Connecting to it is retried on
/// every read until it works.
#[derive(Default)]
pub struct SystemClipboard {
    clipboard: Option<arboard::Clipboard>,
}

impl SystemClipboard {
    fn connected(&mut self) -> Result<&mut arboard::Clipboard, String> {
        if self.clipboard.is_none() {
            self.clipboard = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        Ok(self.clipboard.as_mut().expect("connected just now"))
    }
}

impl Clipboard for SystemClipboard {
    fn write_text(&mut self, text: &str) -> Result<(), String> {
        // On X11 the text is served for as long as this clipboard lives,
        // which is as long as the clipboard thread: until the app quits.
        let written = self.connected()?.set_text(text);
        written.map_err(|e| {
            self.clipboard = None;
            e.to_string()
        })
    }

    fn read_text(&mut self) -> Result<Option<String>, String> {
        let clipboard = self.connected()?;
        match clipboard.get_text() {
            Ok(text) => Ok(Some(text)),
            Err(arboard::Error::ContentNotAvailable) => Ok(None),
            Err(e) => {
                // Connect again next time, in case the connection broke.
                self.clipboard = None;
                Err(e.to_string())
            }
        }
    }
}

/// What the clipboard poller remembers so each clipboard text is handled
/// once.
///
/// Texts are compared ignoring `\r`, since the UI's paste event and the
/// clipboard may disagree on line endings.
#[derive(Debug, Default)]
pub(crate) struct Seen {
    /// The text last read or handled, without `\r`.
    last: Option<String>,
}

fn without_cr(text: &str) -> String {
    text.replace('\r', "")
}

impl Seen {
    /// The clipboard was read and holds `text` (`None`: no text). Returns
    /// the text if it is new, i.e. not what was last read or handled.
    pub(crate) fn read(&mut self, text: Option<String>) -> Option<String> {
        let key = text.as_deref().map(without_cr);
        if key == self.last {
            return None;
        }
        self.last = key;
        text
    }

    /// `text` was handled some other way (Ctrl+V), so the poller shouldn't
    /// handle it again.
    pub(crate) fn handled(&mut self, text: &str) {
        self.last = Some(without_cr(text));
    }
}

#[cfg(test)]
mod tests {
    use super::Seen;

    fn read(seen: &mut Seen, text: &str) -> Option<String> {
        seen.read(Some(text.to_owned()))
    }

    #[test]
    fn the_same_text_is_new_only_once() {
        let mut seen = Seen::default();
        assert_eq!(read(&mut seen, "scan"), Some("scan".into()));
        assert_eq!(read(&mut seen, "scan"), None);
        assert_eq!(read(&mut seen, "scan"), None);
    }

    #[test]
    fn copying_the_same_text_again_after_something_else_is_new() {
        let mut seen = Seen::default();
        read(&mut seen, "scan");
        assert_eq!(read(&mut seen, "hello"), Some("hello".into()));
        assert_eq!(read(&mut seen, "scan"), Some("scan".into()));
        read(&mut seen, "hello");
        assert_eq!(seen.read(None), None, "no text is never new");
        assert_eq!(
            read(&mut seen, "hello"),
            Some("hello".into()),
            "an image came between"
        );
    }

    #[test]
    fn text_pasted_with_ctrl_v_isnt_new_to_the_poller() {
        let mut seen = Seen::default();
        read(&mut seen, "hello");
        seen.handled("scan");
        assert_eq!(read(&mut seen, "scan"), None);
    }

    #[test]
    fn line_endings_dont_make_text_new() {
        let mut seen = Seen::default();
        seen.handled("a\nb\n");
        assert_eq!(read(&mut seen, "a\r\nb\r\n"), None);
    }
}
