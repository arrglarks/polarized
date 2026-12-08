//! Puts its first argument on the system clipboard and keeps it there until
//! stdin closes, for the end-to-end tests (`/e2e`). On X11 a clipboard's
//! text lives in the process that set it, so this one has to stay up while
//! the app reads it. Prints `ready` once the text is on the clipboard.

use std::io::{Read, Write};

fn main() {
    let text = std::env::args()
        .nth(1)
        .expect("usage: set_clipboard <text>");
    let mut clipboard = arboard::Clipboard::new().expect("a clipboard to connect to");
    clipboard.set_text(text).expect("the clipboard takes text");
    println!("ready");
    std::io::stdout().flush().expect("stdout is writable");
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    drop(clipboard);
}
