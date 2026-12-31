// The harness's own look into the webview's `localStorage` file
// (e2e/lib/storage.js) must not get in the webview's way (#725).

import assert from "node:assert/strict";
import { once } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { start, stop } from "../lib/processes.js";
import { written } from "../lib/storage.js";

/** Writes a setting as WebKit does, and then keeps the file locked, in a
 * process of its own, as locks don't apply within one. */
const WEBVIEW = `
  const { DatabaseSync } = require("node:sqlite");
  const db = new DatabaseSync(process.argv[1]);
  db.exec("PRAGMA locking_mode=EXCLUSIVE; PRAGMA journal_mode=WAL");
  db.exec("CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB NOT NULL ON CONFLICT FAIL)");
  db.prepare("INSERT INTO ItemTable VALUES (?, ?)").run("polarized.layout", Buffer.from("web", "utf16le"));
  db.exec("BEGIN IMMEDIATE; DELETE FROM ItemTable");
  console.log("ready");
  setInterval(() => {}, 1000);
`;

test("what the webview wrote is read without a lock on its file", async () => {
  const dir = mkdtempSync(join(tmpdir(), "polarized-e2e-storage-"));
  const file = join(dir, "test.localstorage");
  assert.deepEqual(written(file), {}, "there is no file yet");
  const webview = start(process.execPath, ["-e", WEBVIEW, file]);
  try {
    await once(webview.stdout, "data");
    assert.deepEqual(written(file), { layout: "web" });
  } finally {
    await stop(webview);
    rmSync(dir, { recursive: true, force: true });
  }
});
