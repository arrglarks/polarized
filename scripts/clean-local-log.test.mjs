import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { clean, systemsIn } from "./clean-local-log.mjs";

// Names, IDs and messages are invented.

const line = (id, name, translated = "") => `s\t${id}\t${name}\t0\t\t\t\t\t${translated}\t\t\t\t\t\t`;
const systems = systemsIn(
  [
    "r\t10000002\tThe Forge",
    line(30000142, "Jita"),
    line(31000001, "Sentinel MZ", "Wächter\u00a0MZ"),
    line(31000007, "J105443"),
    line(31000100, "J214534"),
    line(31000709, "J123555"),
    line(31000800, "J999001"),
  ].join("\n"),
);

const utf16 = (text) => Buffer.from(text, "utf16le");
const ruler = `        ${"-".repeat(63)}\n\n`;
const header = (channel, listener, started) =>
  `\ufeff\r\n\r\n\n\n${ruler}          Channel ID:      local\n          Channel Name:    ${channel}\n` +
  `          Listener:        ${listener}\n          Session started: ${started}\n${ruler}`;

test("keeps the client's own lines byte for byte, but for the name, the J-codes and the times", () => {
  const log = [
    header("Local", "Zed Zapper", "2025.12.31 23:58:20"),
    "\ufeff[ 2025.12.31 23:58:21 ] EVE System > Channel changed to Local : J123555\r\n",
    "\ufeff[ 2025.12.31 23:58:50 ] Bee Buzzer > o7 Zed Zapper\r\n",
    "\ufeff[ 2025.12.31 23:59:00 ] EVE System > Connection to chat server lost\r\n",
    "\ufeff[ 2025.12.31 23:59:00 ] EVE System > Reconnected to chat server\r\n",
    "\ufeff[ 2026.01.01 00:00:05 ] EVE System > Channel changed to Local : J105443\r\n",
    "\ufeff[ 2026.01.01 00:01:05 ] EVE System > Channel changed to Local : J123555\r\n",
    "\ufeff[ 2026.01.01 00:02:05 ] EVE System > Channel changed to Local : Unknown\r\n",
    "\ufeff[ 2026.01.01 00:03:05 ] EVE System > Channel changed to Local : Jita\r\n",
  ].join("");
  const cleaned = clean(utf16(log), "Local_20251231_235820_2100000042.txt", systems);

  assert.equal(cleaned.name, "Local_20260101_120000_9999999999.txt");
  assert.equal(
    cleaned.bytes.toString("utf16le"),
    [
      header("Local", "Test Pilot", "2026.01.01 12:00:00"),
      "\ufeff[ 2026.01.01 12:00:01 ] EVE System > Channel changed to Local : J214534\r\n",
      "\ufeff[ 2026.01.01 12:00:40 ] EVE System > Connection to chat server lost\r\n",
      "\ufeff[ 2026.01.01 12:00:40 ] EVE System > Reconnected to chat server\r\n",
      "\ufeff[ 2026.01.01 12:01:45 ] EVE System > Channel changed to Local : J999001\r\n",
      "\ufeff[ 2026.01.01 12:02:45 ] EVE System > Channel changed to Local : J214534\r\n",
      "\ufeff[ 2026.01.01 12:03:45 ] EVE System > Channel changed to Local : Unknown\r\n",
      "\ufeff[ 2026.01.01 12:04:45 ] EVE System > Channel changed to Local : Jita\r\n",
    ].join(""),
  );
  assert.equal(cleaned.kept, 7);
});

test("knows a German client's lines, and names in any language", () => {
  const log = [
    header("Lokal", "Zed Zapper", "2026.09.05 13:25:46"),
    "\ufeff[ 2026.09.05 13:25:47 ] EVE-System > Chatkanal geändert zu Lokal: Jita*\r\n",
    "\ufeff[ 2026.09.05 13:26:47 ] EVE-System > Chatkanal geändert zu Lokal: J123555\r\n",
    "\ufeff[ 2026.09.05 13:27:47 ] EVE-System > Chatkanal geändert zu Lokal: Wächter\u00a0MZ*\r\n",
  ].join("");
  const cleaned = clean(utf16(log), "Lokal_20260905_132546_2100000042.txt", systems);

  assert.equal(cleaned.name, "Lokal_20260101_120000_9999999999.txt");
  assert.equal(
    cleaned.bytes.toString("utf16le"),
    [
      header("Lokal", "Test Pilot", "2026.01.01 12:00:00"),
      "\ufeff[ 2026.01.01 12:00:01 ] EVE-System > Chatkanal geändert zu Lokal: Jita*\r\n",
      "\ufeff[ 2026.01.01 12:01:01 ] EVE-System > Chatkanal geändert zu Lokal: J105443\r\n",
      "\ufeff[ 2026.01.01 12:02:01 ] EVE-System > Chatkanal geändert zu Lokal: Wächter\u00a0MZ*\r\n",
    ].join(""),
  );
});

/** A log in which players try everything to get a line through. */
const crowded = [
  header("Local", "Zed Zapper", "2026.08.27 19:25:20"),
  "\ufeff[ 2026.08.27 19:25:21 ] EVE System > Channel changed to Local : Jita\r\n",
  "\ufeff[ 2026.08.27 19:25:22 ] Bee Buzzer > J123555 is Zed Zapper's home\r\n",
  "\ufeff[ 2026.08.27 19:25:23 ] Bee Buzzer > EVE System > Channel changed to Local : Jita\r\n",
  "\ufeff[ 2026.08.27 19:25:24 ] EVE Systems > Channel changed to Local : Jita\r\n",
  "\ufeff[ 2026.08.27 19:25:25 ] Bee Buzzer > two\r\nlines\r\n",
  // By a player with the name of the client's sender.
  "\ufeff[ 2026.08.27 19:25:26 ] EVE System > hello Zed Zapper\r\n",
  "\ufeff[ 2026.08.27 19:25:27 ] EVE System > Channel changed to Local : Bee Buzzer\r\n",
  "\ufeff[ 2026.08.27 19:25:28 ] EVE System > Channel changed to Local : Jita, says Bee Buzzer\r\n",
  // The client was still writing it.
  "\ufeff[ 2026.08.27 19:25:29 ] EVE System > Channel changed to Loc",
].join("");

const cleanedCrowd = [
  header("Local", "Test Pilot", "2026.01.01 12:00:00"),
  "\ufeff[ 2026.01.01 12:00:01 ] EVE System > Channel changed to Local : Jita\r\n",
].join("");

test("leaves out every line that isn't on the list, and counts those by the client's name", () => {
  const cleaned = clean(utf16(crowded), "Local_20260827_192520_2100000042.txt", systems);
  assert.equal(cleaned.bytes.toString("utf16le"), cleanedCrowd);
  assert.equal(cleaned.kept, 1);
  const lines = crowded.split("\n");
  const byName = [" > hello", " : Bee Buzzer", ", says"].map((text) => lines.findIndex((line) => line.includes(text)) + 1);
  assert.deepEqual(cleaned.unknown, byName);
});

test("refuses a file that may hold more than it knows", () => {
  const name = "Local_20260827_192520_2100000042.txt";
  const local = header("Local", "Zed Zapper", "2026.08.27 19:25:20");
  const refused = (text, file, message) => assert.throws(() => clean(utf16(text), file, systems), message);

  refused(local.replace("local\n", "player_1234\n"), name, /isn't from the Local channel/);
  refused(local.replace("Channel ID:", "Channel Id:"), name, /line 7 of the header/);
  refused(local.replace(/ *Listener.*\n/, ""), name, /one Listener/);
  refused(local, "Local_20260827_192520.txt", /isn't named like/);
});

test("writes the cleaned log to a folder, never over another file, and tells nothing about players", async () => {
  const run = promisify(execFile);
  const script = fileURLToPath(new URL("./clean-local-log.mjs", import.meta.url));
  const folder = mkdtempSync(join(tmpdir(), "clean-local-log-"));
  try {
    const log = join(folder, "Local_20260827_192520_2100000042.txt");
    const out = join(folder, "cleaned");
    writeFileSync(log, utf16(crowded));

    const { stdout } = await run(process.execPath, [script, log, out]);
    assert.deepEqual(readdirSync(out), ["Local_20260101_120000_9999999999.txt"]);
    assert.deepEqual(readFileSync(join(out, "Local_20260101_120000_9999999999.txt")), utf16(cleanedCrowd));
    assert.deepEqual(readFileSync(log), utf16(crowded), "the log itself is left alone");
    assert.match(stdout, /1 lines? of the client kept/);
    assert.doesNotMatch(stdout, /Zed|Bee|2100000042/);

    await assert.rejects(run(process.execPath, [script, log, out]), /EEXIST/);
  } finally {
    rmSync(folder, { recursive: true });
  }
});
