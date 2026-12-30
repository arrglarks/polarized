// The web layout (#688): how a test shows it, and stand-in maps for it.

import { push } from "./corners.js";
import { paste, SMALLER_SCAN } from "./scans.js";
import { waitForWritten } from "./storage.js";
import {
  addHome,
  card,
  createMap,
  panel,
  searchAndPick,
  waitForCard,
  waitForGhosts,
  waitUntil,
} from "./ui.js";

const JITA = 30000142;
const J214534 = 31000100;

/** Has the app show the web from now on, and restarts it. Members can't choose
 * it yet, so this sets what is saved. Use it within `restoringSettings`. */
export async function showWeb(app) {
  await app.browser.execute(() => localStorage.setItem("polarized.layout", "web"));
  await waitForWritten(app.browser, { layout: "web" });
  return app.restart();
}

/** Creates a map with a system, a connection and an unknown system: what
 * stand-ins for more of them are made from. */
export async function createParts(browser, name) {
  await createMap(browser, name);
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
  await waitForCard(browser, J214534);
  await paste(browser, SMALLER_SCAN);
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
}

/** The active map as Rust has it, made by `createParts`. */
export async function partsOf(browser) {
  const { map } = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
  return map;
}

/**
 * A stand-in map made of `map`'s parts. `systems` are IDs, the first of them
 * the home; `connections` and `unknowns` say what is different about each.
 */
export function standIn(map, { systems, connections, unknowns = [], ...more }) {
  const line = { estimate: null, size: null, size_inferred: false, warning: false };
  const [system, connection, unknown] = [map.systems[0], map.connections[0], map.unknowns[0]];
  return {
    ...map,
    homes: [systems[0]],
    selected: null,
    systems: systems.map((id) => ({
      ...system, id, name: `S${id}`, home: id === systems[0], pinned: false, hub: false, signatures: [],
    })),
    connections: connections.map((c) => ({ ...connection, ...line, ...c })),
    unknowns: unknowns.map((u) => ({ ...unknown, ...line, ...u })),
    ...more,
  };
}

/** Where the map has each card, by its ID, as `x,y` in the map's own px. */
export function places(browser) {
  return browser.execute(() =>
    Object.fromEntries(
      [...document.querySelectorAll(".svelte-flow__node:not(.leaving)")].map((node) => {
        const { e, f } = new DOMMatrix(node.style.transform);
        return [node.dataset.id, `${e},${f}`];
      }),
    ),
  );
}

/** Pushes `map` and waits until exactly its `cards` (IDs) show. */
export async function showMap(browser, map, cards) {
  await push(browser, "active-map-view", { map });
  const want = [...cards].map(String).sort().join();
  let last;
  await waitUntil(
    browser,
    async () => (last = Object.keys(await places(browser)).sort().join()) === want,
    () => `the cards never were ${want}; last: ${last}`,
    { timeout: 30_000 },
  );
}

/**
 * Has the web's worker get no order from now on, as if it took that long to
 * work one out. `letGo` lets it have them.
 */
export function holdWeb(browser) {
  return browser.execute(() => {
    const post = Worker.prototype.postMessage;
    window.__orders = [];
    Worker.prototype.postMessage = function (...order) {
      window.__orders.push(() => post.apply(this, order));
    };
    window.__holdNoMore = () => (Worker.prototype.postMessage = post);
  });
}

/** Lets the worker have the order it waits for. The next one waits again,
 * unless this is the `last` to be held. */
export function letGo(browser, { last = false } = {}) {
  return browser.execute((last) => {
    if (last) window.__holdNoMore();
    for (const order of window.__orders.splice(0)) order();
  }, last);
}

/** Waits until the message over the map says `text`; "" is no message. */
export async function waitForMessage(browser, text) {
  let last;
  await waitUntil(
    browser,
    async () => (last = await browser.execute(() => document.querySelector("p.message")?.textContent)) === text,
    () => `the map's message never was "${text}"; last: "${last}"`,
  );
}
