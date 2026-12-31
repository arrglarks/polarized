// What the webview has written down of its `localStorage`. It does so up to
// a second or more after the page sets a value, and a restart before that
// loses the value, so a test waits for it here.

import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { waitUntil, WRITE_TIMEOUT } from "./waitUntil.js";

// WebKitGTK's, in the app's data folder: `--e2e-data-dir` doesn't move it.
const FILE = join(
  process.env.XDG_DATA_HOME ?? join(homedir(), ".local/share"),
  "io.github.arrglarks.polarized/localstorage/tauri_localhost_0.localstorage",
);

/**
 * Each key the app has on disk, without its "polarized.", and its value.
 * `null` if they can't be read now, as while the webview writes.
 *
 * This reads a copy, as SQLite would lock the webview's own file. WebKit
 * doesn't wait for a lock: if it meets one as it creates the file, it drops
 * the value it was about to write, and never tries again (#725).
 */
export function written(file = FILE) {
  if (!existsSync(file)) return {};
  const dir = mkdtempSync(join(tmpdir(), "polarized-e2e-storage-"));
  let db;
  try {
    // Commits are in the log (`-wal`) until SQLite moves them to the file and
    // empties the log. If the log is the same before and after the file is
    // read, the two belong together.
    const log = logOf(file);
    const copy = join(dir, "copy");
    writeFileSync(copy, readFileSync(file));
    if (!log.equals(logOf(file))) return null;
    writeFileSync(`${copy}-wal`, log);
    db = new DatabaseSync(copy);
    const rows = db.prepare("SELECT key, value FROM ItemTable").all();
    return Object.fromEntries(
      rows.map(({ key, value }) => [key.replace(/^polarized\./, ""), Buffer.from(value).toString("utf16le")]),
    );
  } catch {
    return null;
  } finally {
    db?.close();
    rmSync(dir, { recursive: true, force: true });
  }
}

/** What is in SQLite's log for `file`; nothing if there is none. */
function logOf(file) {
  const log = `${file}-wal`;
  return existsSync(log) ? readFileSync(log) : Buffer.alloc(0);
}

/** Waits until each of `values`' keys is on disk with its value, or, for
 * `null`, isn't there. */
export async function waitForWritten(browser, values) {
  let last;
  await waitUntil(
    browser,
    () => {
      last = written();
      return last !== null && Object.entries(values).every(([key, value]) => (last[key] ?? null) === value);
    },
    () => `the webview never wrote ${JSON.stringify(values)}; last: ${JSON.stringify(last)}`,
    { timeout: WRITE_TIMEOUT },
  );
}
