//! Prints the system clipboard's text, for the end-to-end tests (`/e2e`):
//! how a test reads the invite one app copied, to paste it into another.

fn main() {
    let mut clipboard = arboard::Clipboard::new().expect("a clipboard to connect to");
    let text = clipboard.get_text().expect("the clipboard holds text");
    print!("{text}");
}
