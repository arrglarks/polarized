//! A fake EVE SSO and ESI for the end-to-end tests (`/e2e`): prints its URL
//! on the first line of stdout, then serves until killed. Pass the URL to an
//! app built with the `e2e` feature as `--e2e-fake-eve <url>`.
//!
//! Tests steer it over HTTP with form posts:
//!
//! - `POST /fake/will-log-in` `id`, `name`[, `granted`]: the next login
//!   logs in this character, and gets only the scopes in `granted` (with
//!   spaces between), as one made by an earlier version did.
//! - `POST /fake/character` `id`, `system`[, `online`]: ESI reports the
//!   character in space in that system.
//! - `POST /fake/affiliation` `id`, `corporation`[, `alliance`]:
//!   `/characters/affiliation` reports the character in that corporation
//!   (and alliance). A character never put anywhere is an invalid ID there.
//! - `POST /fake/name` `id`, `category` (`character`, `corporation` or
//!   `alliance`), `name`: `/universe/names` and `/universe/ids` know the ID
//!   by that name.
//!   Several IDs may share a name, to test an exact name that matches more
//!   than one.
//! - `POST /fake/public-down` `down` (`true` or `false`): while down, the
//!   public routes (`/characters/affiliation`, `/universe/names`,
//!   `/universe/ids`) answer 503.
//! - `POST /fake/characters-down` `down` (`true` or `false`): while down, the
//!   routes about a character (`/characters/{id}/location`, `online` and
//!   `ship`) answer 503.
//! - `POST /fake/revoke` `id`: revokes the character's logins.
//! - `POST /fake/access-lifetime` `secs`: access tokens issued from now
//!   live that long, so gate tokens are renewed sooner.
//!
//! A bad parameter gets a 400 with `{ "error": … }`.
//!
//! It also serves what gated maps need: the public routes above, tokens
//! narrowed to `publicData` (a refresh with that `scope`) and
//! `GET /oauth/jwks`. Every fake signs with the same test key, so a gate
//! token from one app's fake verifies on another's.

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
