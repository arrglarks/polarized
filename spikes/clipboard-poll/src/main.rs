//! Polls the clipboard every 400 ms from a background thread and prints every change.
//! Run with: RUST_LOG=arboard=trace,clipboard_poll=info cargo run --release

use std::{env, process::Command, thread, time::{Duration, Instant}};

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("arboard=trace"))
        .init();

    for var in ["XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "WAYLAND_DISPLAY", "DISPLAY", "GDK_BACKEND"] {
        println!("{var}={}", env::var(var).unwrap_or_else(|_| "<unset>".into()));
    }
    let xwayland = Command::new("pgrep").arg("-x").arg("Xwayland").output()
        .map(|o| o.status.success()).unwrap_or(false);
    println!("Xwayland running at start: {xwayland}");

    // Poll off the main thread, as the Tauri plugin requires on Linux.
    let poller = thread::spawn(|| {
        let mut clipboard = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => { eprintln!("Clipboard::new failed: {e}"); return; }
        };
        let start = Instant::now();
        let mut last: Option<String> = None;
        let mut last_err: Option<String> = None;
        println!("polling every 400 ms; copy something, then Ctrl+C to stop");
        loop {
            match clipboard.get_text() {
                Ok(text) => {
                    last_err = None;
                    if last.as_deref() != Some(text.as_str()) {
                        report(start.elapsed(), &text);
                        last = Some(text);
                    }
                }
                Err(e) => {
                    let e = e.to_string();
                    if last_err.as_deref() != Some(e.as_str()) {
                        println!("[{:>8.1}s] read error: {e}", start.elapsed().as_secs_f32());
                        last_err = Some(e);
                    }
                }
            }
            thread::sleep(Duration::from_millis(400));
        }
    });
    poller.join().unwrap();
}

fn report(at: Duration, text: &str) {
    let lines = text.lines().count();
    let first = text.lines().next().unwrap_or("");
    // Probe-scanner rows are tab-separated and start with a signature ID like "ABC-123".
    let looks_like_scanner = text.lines().all(|l| {
        let id = l.split('\t').next().unwrap_or("");
        l.contains('\t') && id.len() == 7 && id.as_bytes()[3] == b'-'
    });
    println!(
        "[{:>8.1}s] CHANGE: {} bytes, {lines} line(s), scanner-like={looks_like_scanner}, first line: {first:?}",
        at.as_secs_f32(),
        text.len(),
    );
}
