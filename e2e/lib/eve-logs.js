// A stand-in for an EVE client that writes a character's Local chat log, as
// `polarized_eve_logs::fake` does for the Rust tests: UTF-16LE, with a byte
// order mark at the start of the file and of every line.

import { appendFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { waitUntil } from "./ui.js";

/** The client starts a file at each login to EVE. */
export class FakeLog {
  /** Starts character `id`'s file in the logs folder `logs`, with its header. */
  constructor(logs, id, listener) {
    const started = eveTime();
    const folder = join(logs, "Chatlogs");
    mkdirSync(folder, { recursive: true });
    this.path = join(folder, `Local_${started.replace(/[.:]/g, "").replace(" ", "_")}_${id}.txt`);
    const ruler = `${" ".repeat(8)}${"-".repeat(63)}\n\n`;
    const fields = Object.entries({
      "Channel ID:": "local",
      "Channel Name:": "Local",
      "Listener:": listener,
      "Session started:": started,
    }).map(([key, value]) => `${" ".repeat(10)}${key.padEnd(17)}${value}\n`);
    this.#write(`\uFEFF\r\n\r\n\n\n${ruler}${fields.join("")}${ruler}`);
  }

  /** Writes that the character arrived in the system named `system`, now. */
  arrive(system) {
    this.#write(`\uFEFF[ ${eveTime()} ] EVE System > Channel changed to Local : ${system}\r\n`);
  }

  #write(text) {
    appendFileSync(this.path, text, "utf16le");
  }
}

/** Now as the client writes it, in UTC: `2026.08.27 19:25:21`. */
function eveTime() {
  return new Date().toISOString().slice(0, 19).replace(/-/g, ".").replace("T", " ");
}

/**
 * Logs character `id` in to EVE in `system` (`{ id, name }`), which is on
 * the map, and waits until the app shows it there: it follows the log then.
 * ESI must say something else until then. Returns the log.
 */
export async function logInToEve(app, browser, { id, name }, system) {
  let log;
  let tries = 0;
  let started = 0;
  await waitUntil(
    browser,
    async () => {
      // What was in a log when the app first looked for one is old and moves
      // nobody. The app may look only now, but the next file is new then.
      if (Date.now() - started > 6000) {
        log = new FakeLog(app.eveLogs, id, name);
        log.arrive(system.name);
        started = Date.now();
        tries += 1;
      }
      return isShownIn(browser, name, system.id);
    },
    () => `the app never followed ${name}'s log, though ${tries} were started`,
    { timeout: 30000 },
  );
  return log;
}

/** Whether the character `name` is on `systemId`'s card (asking the page, as `waitForConnection` does). */
function isShownIn(browser, name, systemId) {
  return browser.execute(
    (id, name) =>
      document
        .querySelector(`.svelte-flow__node[data-id="${id}"] .characters`)
        ?.textContent.includes(name) ?? false,
    String(systemId),
    name,
  );
}
