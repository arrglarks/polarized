# Testing

A test passes or fails by what the code does, on a machine of any speed. Each rule below comes from tests that turned CI red without a fault in the app; the issues have the details.

## Writing a test that waits

- **Wait for the state you assert.** The UI shows one state before the next push brings another, so retry the check itself: `browser.waitUntil`, or a `waitFor…` helper from `e2e/lib/ui.js`; `eventually` in Rust. A plain `assert.equal(await …)` is for what an earlier wait has already settled (#292).
- **Wait for something only your action can cause.** A status or element from before the action can satisfy the wait too. After an edit, wait for the `Status::Changed` with its heads and then `Synced`, or for the peer to hold the edit (#470). After switching maps, wait for a card that only the new map has (#469).
- **A native control shows the user's choice before the app has taken it.** A `<select>` has the picked option at once, before the app has heard of it. Wait for what the app says instead: `waitForSwitcher` reads the name drawn over the map switcher (#564).
- **The clipboard outlives the step that filled it.** What an earlier step copied satisfies the wait for the next copy, and may be the same text, so waiting for a change doesn't work either. Put something else there first, as `copyInvite` does (#564).
- **Look up elements that are being redrawn from inside the page**, with `browser.execute`, as `waitForConnection` and `waitForPanel` do. WebKitWebDriver's own lookup can fail with a stale element. For an element that is going away, use `waitForGone` with its CSS selector (#668).
- **Check order and spacing, which hold at any speed.** For "at most once a second", check that pushes are a window apart; how many there are depends on the machine (#483).
- **Use simulated time where the test allows it:** `#[tokio::test(start_paused = true)]`. Tests with real sockets, threads or HTTP fakes need real time. Under simulated time, let messages arrive before time moves on, as `KillWorld::settle` does (#513).
- **Allow for a slow disk.** A single write can take seconds on a busy machine, and a session reads nothing from its peer meanwhile. `shutdown()` gives up after 5 s, so wait until `LOCK` is free before opening a data directory again, as `KillWorld::open_options` does (#513). End to end, a wait for something that is written to disk first takes `WRITE_TIMEOUT` (`e2e/lib/waitUntil.js`); any other keeps the default limit (#564). Rust tests that use runtime's `fixtures` feature write map and installation files without fsync, so on your machine they hardly ever meet a slow disk (#707); the app and the end-to-end tests do fsync.
- **Wait for the save before a restart.** `restart()` kills the app, so what is still being written is lost. Most changes show once they are saved, but a switch to another map shows first: wait with `waitForSwitchSaved`. The webview writes its settings later too: wait with `waitForWritten` (#564).
- **Look without touching.** A check that runs while the app works can break what it checks. SQLite locks a file even to read it, and WebKit drops a setting when it meets that lock, so `waitForWritten` reads a copy of the file (#725).
- **Cause failures in a way that works everywhere.** Root ignores folder permissions (#488), Windows takes about 2 s to refuse a connection (#293), and Windows locks files that are open.

`PATIENCE` and other timeouts only bound a failure. When a wait times out, find what it was waiting for before raising the limit.

## Where an integration test goes

In `crates/<crate>/tests/it/`, one module per file, listed in `main.rs`. That makes one binary per crate: every file directly in `tests/` is linked on its own, and cargo runs the binaries one after another. A test that changes its whole process (umask, environment, working directory) gets its own file in `tests/`, as `crates/headless/tests/permissions.rs` does. A crate with a single test file needs no `it/`.

## Before you open the PR

Overlapping branches are combined first (`AGENTS.md`, Overlapping branches), so that the runs count for the code that merges.

Run a test 20 times if its waiting is new or changed:

- a new test that waits;
- a test where you changed what a wait waits for, or the action before it;
- for a changed wait in a shared helper, such as `e2e/lib/ui.js`, two or three tests that use it.

A test that only got another selector, label or expected text runs once, with the full suite.

- Rust: `scripts/repeat-test.sh -p <crate> --test it <file>::<test name>`
- End-to-end: `scripts/e2e-linux.sh --repeat 20 '<test name>|<test name>'`. Put all the tests in one command, by their full names: the pattern is a regular expression over every test, so `200%` also picks tests from other areas. The script lists the tests it matched after the first run that passes.

Done when all 20 pass. Say so in the PR.

## When CI fails on a test your change doesn't touch

It is a flake, or a bug in the app that shows up now and then (#371 was one). A rerun may unblock your PR, but the failure still gets handled:

1. Search the issues for the test's name. `scripts/flaky-tests.mjs` shows how often it failed, on which branches, and its issue.
2. No open issue: create one, titled `Flaky on CI: <test name>`, with the run's link, the error and the label `needs-triage`. A closed one that covers it: reopen it with the new run.
3. Fix the test or the app within a day of the first failure. Otherwise quarantine the test, linking the open issue: `#[ignore = "flaky: #123"]` in Rust, `{ skip: "flaky: #123" }` as the last argument of `appTest` or `sharedTest`. The issue stays open until the test runs again.
