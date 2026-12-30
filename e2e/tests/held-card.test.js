// #688 D42: while an update plays, the view moves along with one card, which
// so stays where it is on screen: the hub being unfolded or folded, or else
// the selected system, or else the home nearest to the middle. A move of the
// user's own always wins. `motion.test.ts` has every case; here the real page
// shows that the card and the view move in the same frame.

import { push } from "../lib/corners.js";
import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  createMap,
  panel,
  pickSetting,
  restoringSettings,
  searchAndPick,
  viewport,
  waitForCard,
  waitForPanel,
  waitForRest,
} from "../lib/ui.js";
import { waitUntil } from "../lib/waitUntil.js";

const JITA = 30000142;
const AMARR = 30002187;

/** Notes where `systemId`'s card is on screen in every frame from now on, and
 * where it is on the map. */
function watch(browser, systemId) {
  return browser.execute((id) => {
    const seen = (window.__seen = { left: [], top: [], map: new Set() });
    const look = () => {
      if (window.__seen !== seen) return;
      const element = document.querySelector(`.svelte-flow__node[data-id="${id}"]`);
      const { left, top } = element.getBoundingClientRect();
      seen.left.push(left);
      seen.top.push(top);
      seen.map.add(element.style.transform);
      requestAnimationFrame(look);
    };
    look();
  }, String(systemId));
}

/** How far the watched card went on screen, in px, and whether it got another
 * place on the map. */
async function watched(browser) {
  await waitForRest(browser);
  return browser.execute(async () => {
    // At least one look at the map at rest: with reduced motion that is all.
    for (let i = 0; i < 2; i++) await new Promise(requestAnimationFrame);
    const { left, top, map } = window.__seen;
    window.__seen = null;
    const spread = (all) => Math.max(...all) - Math.min(...all);
    return { off: Math.hypot(spread(left), spread(top)), moved: map.size > 1 };
  });
}

/** The active map with these systems and lines in place of its own, all made
 * from its first system and `line`. The first of `systems` is its home. */
async function standIn(browser, line, { systems, lines, selected = null, dead_ends = [] }) {
  const { map } = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
  return {
    ...map,
    homes: [systems[0]],
    selected,
    systems: systems.map((id, i) => ({
      ...map.systems[0], id, name: `S${id}`, home: i === 0, pinned: false, hub: dead_ends.some((g) => g.hub === id), signatures: [],
    })),
    connections: lines.map(([a, b]) => ({ ...line, id: `${a}:${b}`, a, b })),
    unknowns: [],
    dead_ends,
  };
}

/** A map of Jita and Amarr, connected. Returns their connection. */
async function connected(browser, name) {
  await createMap(browser, name);
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  await searchAndPick(browser, "Connect to a system", "Amarr", await panel(browser));
  await waitForCard(browser, AMARR);
  const { map } = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
  return map.connections[0];
}

appTest("an update leaves the selected system where it is on screen", "held-selected", async (app, browser) => {
  await restoringSettings(app, async () => {
    await connected(browser, "Held");
    const others = ["J214534", "J120335", "Dodixie"];
    for (const how of ["Right", "Left", "Left, with reduced motion"]) {
      await pickSetting(browser, "Side panel", how.split(",")[0]);
      if (how.includes("reduced")) {
        await browser.execute(() => {
          const real = window.matchMedia.bind(window);
          window.matchMedia = (query) => (query.includes("reduced-motion") ? { matches: true } : real(query));
        });
      }
      const { zoom } = await viewport(browser);
      const cards = await browser.execute(() => document.querySelectorAll(".svelte-flow__node").length);
      await watch(browser, JITA);
      await searchAndPick(browser, "Connect to a system", others.shift(), await panel(browser));
      await browser.waitUntil(
        async () => (await browser.execute(() => document.querySelectorAll(".svelte-flow__node").length)) === cards + 1,
        { timeout: 20_000, timeoutMsg: "the new system never showed" },
      );
      const { off, moved } = await watched(browser);
      assert.ok(moved, `Jita's card has the same place on the map, so this shows nothing: ${how}`);
      assert.ok(off < 0.6, `Jita's card moved ${off.toFixed(2)} px on screen: ${how}`);
      assert.equal((await viewport(browser)).zoom, zoom, "an update never zooms");
    }
    await app.shot("held");
  });
});

appTest("a hub stays where it is on screen while it unfolds and folds", "held-hub", async (app, browser) => {
  const line = await connected(browser, "Hub");
  const [home, hub, other] = [1, 2, 3];
  const deadEnds = [10, 11, 12, 13, 14];
  const map = await standIn(browser, line, {
    systems: [home, hub, other, ...deadEnds],
    lines: [[home, other], [home, hub], ...deadEnds.map((id) => [hub, id])],
    // Another one is selected.
    selected: other,
    dead_ends: [{ hub, systems: deadEnds, hs: 0, ls: 0, ns: 0, wh: deadEnds.length }],
  });
  await push(browser, "active-map-view", { map });
  await waitForCard(browser, hub);
  await waitForCard(browser, other);

  const press = async (selector) => {
    await browser.execute((s) => document.querySelector(s).focus(), selector);
    await browser.keys("Enter");
  };
  for (const [selector, name] of [
    [".svelte-flow__node-deadEnds:not(.leaving)", "unfolded"],
    [".folds button", "folded"],
  ]) {
    const { zoom } = await viewport(browser);
    await watch(browser, hub);
    await press(selector);
    const shown = name === "unfolded" ? ".folds button" : ".svelte-flow__node-deadEnds:not(.leaving)";
    await (await browser.$(shown)).waitForExist();
    const { off, moved } = await watched(browser);
    await app.shot(name);
    assert.ok(moved, `the hub has the same place on the map, so this shows nothing: ${name}`);
    assert.ok(off < 0.6, `the hub's card moved ${off.toFixed(2)} px on screen as it was ${name}`);
    assert.equal((await viewport(browser)).zoom, zoom);
  }
});

appTest("a pan or zoom during an update is the user's, and isn't cut short", "held-pan", async (app, browser) => {
  const line = await connected(browser, "Panned");
  const small = await standIn(browser, line, { systems: [1, 2], lines: [[1, 2]], selected: 1 });
  const systems = [1, 2, 3, 4, 5, 6];
  const large = await standIn(browser, line, { systems, lines: systems.slice(1).map((id) => [1, id]), selected: 1 });

  /** Pushes `map` and, once its cards move, has the user do `what`, which the
   * page does itself: a movement is over in ½ s. Returns the view as it was
   * then, and where on the canvas the pointer was. */
  const during = (map, what) =>
    browser.execute(
      async (map, what) => {
        const frame = () => new Promise(requestAnimationFrame);
        const view = () => {
          const { a, e, f } = new DOMMatrix(document.querySelector(".svelte-flow__viewport").style.transform);
          return { zoom: a, x: e, y: f };
        };
        void window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "active-map-view", payload: { map } });
        while (!document.querySelector(".svelte-flow__node[style*='translate:']")) await frame();
        await frame();
        const pane = document.querySelector(".svelte-flow__pane");
        const { left, top } = pane.getBoundingClientRect();
        const event = (type, x, target = pane) =>
          target.dispatchEvent(
            new MouseEvent(type, { bubbles: true, cancelable: true, view: window, clientX: left + x, clientY: top + 20 }),
          );
        const before = view();
        if (what === "drag") {
          event("mousedown", 20);
          event("mousemove", 30, window);
          event("mousemove", 60, window);
          // Held for a while, then on.
          for (let i = 0; i < 10; i++) await frame();
          event("mousemove", 70, window);
          event("mouseup", 70, window);
        } else {
          event("dblclick", 20);
        }
        return { before, pointer: { x: 20, y: 20 } };
      },
      map,
      what,
    );

  await push(browser, "active-map-view", { map: small });
  await waitForCard(browser, 2);
  const { before } = await during(large, "drag");
  await waitForRest(browser);
  const dragged = await viewport(browser);
  const near = (a, b) => Math.abs(a - b) < 0.6;
  assert.ok(near(dragged.x, before.x + 50) && near(dragged.y, before.y), `dragged by 50 px: ${JSON.stringify([before, dragged])}`);
  assert.equal(dragged.zoom, before.zoom);

  // A double-click zooms in for a moment, to twice the size around the pointer.
  const zoomed = await during(small, "double-click");
  await waitForRest(browser);
  const { x, y } = zoomed.pointer;
  const goal = { x: x - (x - zoomed.before.x) * 2, y: y - (y - zoomed.before.y) * 2, zoom: zoomed.before.zoom * 2 };
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await viewport(browser);
      return near(last.x, goal.x) && near(last.y, goal.y) && Math.abs(last.zoom - goal.zoom) < 0.001;
    },
    () => `the zoom to ${JSON.stringify(goal)} was cut short: ${JSON.stringify(last)}`,
  );
});
