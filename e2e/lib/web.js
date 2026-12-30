// The web layout (#688): how a test shows it, and stand-in maps for it.

import { push } from "./corners.js";
import { paste, SMALLER_SCAN } from "./scans.js";
import { waitForWritten } from "./storage.js";
import {
  addHome,
  card,
  createMap,
  fitView,
  panel,
  pickSetting,
  searchAndPick,
  waitForCard,
  waitForConnection,
  waitForGhosts,
  waitForGone,
  waitForRest,
  waitUntil,
} from "./ui.js";

const JITA = 30000142;
const J214534 = 31000100;

/** Has the app show the web from now on, and restarts it, so that the map
 * opens as a web. This sets what picking Web in Settings saves. Use it within
 * `restoringSettings`. */
export async function showWeb(app) {
  await app.browser.execute(() => localStorage.setItem("polarized.layout", "web"));
  await waitForWritten(app.browser, { layout: "web" });
  return app.restart();
}

/** Picks the layout, "Tree" or "Web", in Settings, and waits until the map
 * shows in it. */
export async function pickLayout(browser, layout) {
  await pickSetting(browser, "Layout", layout);
  await waitForLayout(browser, layout);
}

/**
 * Waits until the map shows as a "Tree" or a "Web". A canvas that has just been
 * rebuilt hides its cards until it has measured them, and only then, as they
 * show, is the map fitted: before that it has the view of the other layout.
 */
export async function waitForLayout(browser, layout) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(() => {
        const cards = [...document.querySelectorAll(".svelte-flow__node")];
        return {
          layout: document.querySelector(".canvas.web") ? "Web" : "Tree",
          cards: cards.length,
          hidden: cards.filter((card) => getComputedStyle(card).visibility === "hidden").length,
        };
      });
      return last.layout === layout && last.cards > 0 && last.hidden === 0;
    },
    () => `the map never showed as a ${layout}; last: ${JSON.stringify(last)}`,
  );
}

/** Whether the map shows as a web. */
export function showsWeb(browser) {
  return browser.execute(() => document.querySelector(".canvas.web") !== null);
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

/** The active map as Rust has it, made by `createParts` or in a like way. */
export async function partsOf(browser) {
  const { map } = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
  return map;
}

/**
 * A stand-in map made of `map`'s parts. `systems` are IDs, the first of them
 * the home; `connections` and `unknowns` say what is different about each.
 * Anything else is as given.
 */
export function standIn(map, { systems, connections, unknowns = [], dead_ends = [], ...more }) {
  const line = { estimate: null, size: null, size_inferred: false, warning: false };
  const [system, connection, unknown] = [map.systems[0], map.connections[0], map.unknowns[0]];
  return {
    ...map,
    homes: [systems[0]],
    selected: null,
    systems: systems.map((id) => ({
      ...system, id, name: `S${id}`, home: id === systems[0], pinned: false, signatures: [],
      hub: dead_ends.some((g) => g.hub === id),
    })),
    connections: connections.map((c) => ({ ...connection, ...line, ...c })),
    unknowns: unknowns.map((u) => ({ ...unknown, ...line, ...u })),
    dead_ends,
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

/** Shows the web of a map whose home, system 1, is one of a square. The
 * corners come one by one, so that drawn from scratch it looks different.
 * `withTail` has one more system. */
export async function showSquare(app, name) {
  await createParts(app.browser, name);
  const browser = await showWeb(app);
  await waitForConnection(browser, JITA, J214534);
  const parts = await partsOf(browser);
  const mapOf = (systems, lines) =>
    standIn(parts, { systems, connections: lines.map(([a, b]) => ({ id: `${a}:${b}`, a, b })) });
  await showMap(browser, mapOf([1, 2], [[1, 2]]), [1, 2]);
  await showMap(browser, mapOf([1, 2, 3], [[1, 2], [2, 3]]), [1, 2, 3]);
  await showMap(browser, mapOf([1, 2, 3, 4], [[1, 2], [2, 3], [3, 4]]), [1, 2, 3, 4]);
  // This changes no card, so it is there once its line is.
  const square = [[1, 2], [2, 3], [3, 4], [1, 4]];
  await push(browser, "active-map-view", { map: mapOf([1, 2, 3, 4], square) });
  await waitForConnection(browser, 1, 4);
  await waitForRest(browser);
  await fitView(browser);
  await waitForGone(browser, ".svelte-flow .marked", { timeoutMsg: "the new line stayed marked" });
  return { browser, withTail: mapOf([1, 2, 3, 4, 5], [...square, [4, 5]]) };
}

/**
 * Has the web's worker get no order from now on, as if it took that long to
 * work one out. `letGo` lets it have them.
 */
export function holdWeb(browser) {
  return browser.execute(() => {
    const { postMessage, terminate } = Worker.prototype;
    window.__orders = [];
    /** The workers that have an order and haven't answered. */
    window.__atWork = new Set();
    const stopped = new WeakSet();
    Worker.prototype.postMessage = function (...order) {
      window.__orders.push(() => {
        if (!stopped.has(this)) {
          window.__atWork.add(this);
          // The app listens too, and the page has changed before the next task.
          this.addEventListener("message", () => setTimeout(() => window.__atWork.delete(this)), { once: true });
        }
        postMessage.apply(this, order);
      });
    };
    Worker.prototype.terminate = function () {
      stopped.add(this);
      window.__atWork.delete(this);
      terminate.call(this);
    };
    window.__holdNoMore = () => (Worker.prototype.postMessage = postMessage);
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

/** Waits until every order that `letGo` has let the worker have is answered,
 * and the answer shows, or can't be any more as the worker was stopped. */
export async function waitForWorkers(browser) {
  await waitUntil(
    browser,
    () => browser.execute(() => window.__atWork.size === 0),
    () => "the web's worker never answered",
  );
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
