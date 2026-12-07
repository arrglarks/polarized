//! A fake EVE SSO and ESI for the end-to-end tests (`/e2e`): prints its URL
//! on the first line of stdout, then serves until killed. Pass the URL to an
//! app built with the `e2e` feature as `--e2e-fake-eve <url>`.
//!
//! Tests steer it over HTTP with form posts:
//!
//! - `POST /fake/will-log-in` `id`, `name`: the next login logs in this
//!   character.
//! - `POST /fake/character` `id`, `system`[, `online`]: ESI reports the
//!   character in space in that system.

use std::io::Write;

use polarized_esi::fake::FakeSso;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let sso = FakeSso::start().await;
    let mut stdout = std::io::stdout();
    writeln!(stdout, "{}", sso.url()).expect("stdout is writable");
    stdout.flush().expect("stdout is writable");
    std::future::pending::<()>().await;
}
