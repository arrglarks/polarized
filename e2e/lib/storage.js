// What the webview has written down of its `localStorage`. It does so up to
// a second or more after the page sets a value, and a restart before that
// loses the value, so a test waits for it here.

import { existsSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { waitUntil, WRITE_TIMEOUT } from "./waitUntil.js";

// WebKitGTK's, in the app's data folder: `--e2e-data-dir` doesn't move it.
const FILE = join(
  process.env.XDG_DATA_HOME ?? join(homedir(), ".local/share"),
  "io.github.arrglarks.polarized/localstorage/tauri_localhost_0.localstorage",
);

/** Each key the app has on disk, without its "polarized.", and its value.
 * `null` if they can't be read now, as while the webview writes. */
function written() {
  if (!existsSync(FILE)) return {};
  let db;
  try {
    db = new DatabaseSync(FILE, { readOnly: true });
    const rows = db.prepare("SELECT key, value FROM ItemTable").all();
    return Object.fromEntries(
      rows.map(({ key, value }) => [key.replace(/^polarized\./, ""), Buffer.from(value).toString("utf16le")]),
    );
  } catch {
    return null;
  } finally {
    db?.close();
  }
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
