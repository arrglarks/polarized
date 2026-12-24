// A fake zKillboard for kills (#498): it serves the live feed's pointer and
// numbered files, as `polarized_zkillboard::fake` does for the Rust tests.
// The app never asks the real one.

import { createServer } from "node:http";

/** The newest number before a test publishes anything. Every number up to it has an old file. */
const FIRST = 1000;

export class FakeZkillboard {
  static async start() {
    const zkillboard = new FakeZkillboard();
    zkillboard.files = new Map();
    /** The path of every request so far. */
    zkillboard.requests = [];
    /** How every request is refused, while it is (`refuse`). */
    zkillboard.refusal = null;
    zkillboard.started = Date.now();
    zkillboard.server = createServer((request, response) => {
      zkillboard.requests.push(request.url);
      if (zkillboard.refusal !== null) {
        const { status, retryAfter } = zkillboard.refusal;
        response.writeHead(status, retryAfter === null ? {} : { "Retry-After": String(retryAfter) });
        response.end("{}");
        return;
      }
      const file = zkillboard.#serve(request.url);
      response.writeHead(file === null ? 404 : 200, { "Content-Type": "application/json" });
      response.end(JSON.stringify(file ?? {}));
    });
    await new Promise((done, failed) => {
      zkillboard.server.once("error", failed);
      zkillboard.server.listen(0, "127.0.0.1", done);
    });
    zkillboard.url = `http://127.0.0.1:${zkillboard.server.address().port}/`;
    return zkillboard;
  }

  get #newest() {
    return FIRST + this.files.size;
  }

  /**
   * Publishes a kill in `system`, `minutesAgo`, uploaded now: by players
   * unless `npc`, of a Rifter unless `shipType` says otherwise. Returns its
   * killmail ID.
   */
  publish({ system, minutesAgo = 0, shipType = 587, npc = false, value = 1_000_000 }) {
    const number = this.#newest + 1;
    const id = 130_000_000 + number;
    this.files.set(number, file(number, id, system, Date.now() - minutesAgo * 60_000, Date.now(), shipType, npc, value));
    return id;
  }

  /**
   * Refuses every request from now on with `status`, asking for a wait of
   * `retryAfter` seconds unless that is null. A 429 or 403 is a block.
   */
  refuse(status, retryAfter = null) {
    this.refusal = { status, retryAfter };
  }

  /** Serves the feed again. */
  recover() {
    this.refusal = null;
  }

  #serve(url) {
    if (url === "/ephemeral/sequence.json") return { sequence: this.#newest };
    const number = Number(/^\/ephemeral\/(\d+)\.json$/.exec(url)?.[1] ?? NaN);
    if (this.files.has(number)) return this.files.get(number);
    if (!(number <= FIRST)) return null;
    // Uploaded half a day before the test, in Jita.
    const old = this.started - 12 * 3_600_000;
    return file(number, number, 30000142, old, old, 587, false, 1);
  }

  stop() {
    this.server.close();
    this.server.closeAllConnections();
  }
}

/** A file of the feed, with the fields the app reads. */
function file(number, id, system, killedAt, uploadedAt, shipType, npc, value) {
  return {
    killmail_id: id,
    esi: {
      killmail_id: id,
      killmail_time: new Date(killedAt).toISOString().replace(/\.\d+Z$/, "Z"),
      solar_system_id: system,
      victim: { ship_type_id: shipType },
    },
    zkb: { npc, totalValue: value },
    uploaded_at: Math.floor(uploadedAt / 1000),
    sequence_id: number,
  };
}
