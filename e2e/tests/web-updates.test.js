// #688 section 6 and 7: while the web works out a picture the old one stays
// as usable as ever, and then everything plays as one update. `webDrawing.test.ts`
// has every case of what waits and what is dropped; here is the real page.

import { push } from "../lib/corners.js";
import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  createMap,
  fitView,
  panel,
  restoringSettings,
  searchAndPick,
  switchTo,
  viewport,
  waitForCard,
  waitForConnection,
  waitForFocus,
  waitForPanel,
  waitForRest,
  waitForSwitcher,
  waitForText,
  waitUntil,
} from "../lib/ui.js";
import { WRITE_TIMEOUT } from "../lib/waitUntil.js";
import { watch, watched } from "../lib/watch.js";
import { createParts, holdWeb, letGo, partsOf, places, showMap, showWeb, standIn, waitForMessage } from "../lib/web.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;

const cardsOf = async (browser) => Object.keys(await places(browser)).sort();

/** Waits until the map's cards are exactly `ids`. */
async function waitForCards(browser, ids) {
  let last;
  await waitUntil(
    browser,
    async () => (last = (await cardsOf(browser)).join()) === ids.map(String).sort().join(),
    () => `the cards never were ${ids}; last: ${last}`,
  );
}

/** The element on the map that `selector` finds first. */
const onMap = (browser, selector) => browser.$(`#map-canvas ${selector}`);

appTest("while the web is worked out, the old picture stays usable and up to date", "web-waits", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Waiting");
    browser = await showWeb(app);
    await waitForConnection(browser, JITA, J214534);
    await waitForMessage(browser, "");
    const before = await cardsOf(browser);
    await (await card(browser, JITA)).click();
    await waitForPanel(browser, "System Jita");
    // So that no card is behind the panel.
    await fitView(browser);
    const { zoom } = await viewport(browser);

    // A system is added.
    await holdWeb(browser);
    await searchAndPick(browser, "Connect to a system", "Amarr", await panel(browser));
    await waitForMessage(browser, "Arranging the map…");
    assert.deepEqual(await cardsOf(browser), before, "what comes waits for the picture");
    await app.shot("arranging");

    // It can be panned.
    const from = await viewport(browser);
    await browser
      .action("pointer")
      .move({ ...(await emptySpot(browser)), origin: "viewport" })
      .down()
      .move({ x: -20, y: 25, origin: "pointer", duration: 100 })
      .up()
      .perform();
    const to = await viewport(browser);
    assert.deepEqual([Math.round(to.x - from.x), Math.round(to.y - from.y)], [-20, 25]);

    // It can be clicked and edited, and says what has changed.
    await (await card(browser, J214534)).click();
    await waitForPanel(browser, "System J214534");
    const label = await (await panel(browser)).$('.//label[span[normalize-space(.)="Label"]]/input');
    await label.setValue("Staging");
    await browser.keys("Enter");
    await waitForText(browser, await card(browser, J214534), /Staging/, WRITE_TIMEOUT);
    await clickConnection(browser, JITA, J214534);
    await waitForPanel(browser, "Connection Jita to J214534");

    const map = await partsOf(browser);
    assert.ok(map.systems.some((s) => s.id === AMARR), "Amarr is on the map by now");
    // A peer removes the unknown system, and says how long the line lives.
    const now = Date.now();
    const hours = (h) => now + h * 60 * 60 * 1000;
    await push(browser, "active-map-view", {
      map: {
        ...map,
        unknowns: [],
        connections: map.connections.map((c) =>
          c.b === J214534 || c.a === J214534
            ? {
                ...c,
                size: "L",
                estimate: { eol4h_at: hours(-1), eol1h_at: hours(2), expires_at: hours(3) },
                reported: { ...c.reported, mass: { mass: "Critical", at: 0 } },
              }
            : c,
        ),
      },
    });
    await waitForText(browser, await onMap(browser, ".connection-label"), /^L · (3h|2h)/);
    assert.ok(await (await onMap(browser, ".svelte-flow__edge-path.mass-critical")).isExisting());
    const kills = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_kills"));
    const presence = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_presence"));
    await push(browser, "kills", {
      ...kills, systems: [{ system_id: J214534, count: 7, latest_at: now, newest: [] }],
    });
    await push(browser, "presence", {
      ...presence,
      characters: [{
        character_id: 1, name: "Some Pilot", ours: false, online: true, system_id: J214534, system_name: null,
        ship_type_name: "Heron", ship_name: null, location_hidden: false, ship_hidden: false, last_heard_at: now, stale: false,
      }],
    });
    await waitForText(browser, await (await card(browser, J214534)).$(".kills .count"), /^7$/);
    await waitForText(browser, await (await card(browser, J214534)).$(".characters"), /Some Pilot/);
    assert.deepEqual(await cardsOf(browser), before, "what goes waits for the picture");
    await app.shot("up-to-date");

    // What came in the meantime is a second update, after the first.
    await letGo(browser);
    await waitForCards(browser, [...before, AMARR]);
    await waitForMessage(browser, "Arranging the map…");
    await letGo(browser, { last: true });
    await waitForCards(browser, [JITA, J214534, AMARR]);
    await waitForMessage(browser, "");
    await waitForRest(browser);
    assert.equal((await viewport(browser)).zoom, zoom, "a change never zooms the map");
    await app.shot("arranged");
  });
});

/** A spot on the page with nothing over the map's background. */
function emptySpot(browser) {
  return browser.execute(() => {
    const pane = document.querySelector(".svelte-flow__pane");
    const { left, top, right, bottom } = pane.getBoundingClientRect();
    for (let y = top + 30; y < bottom - 30; y += 20) {
      for (let x = left + 30; x < right - 80; x += 20) {
        if (document.elementFromPoint(x, y) === pane) return { x: Math.round(x), y: Math.round(y) };
      }
    }
    throw new Error("no spot of the map is free");
  });
}

appTest("changes during a calculation play as one, and one dropped shows on no other map", "web-drops", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Other");
    await addHome(browser, "Amarr", AMARR);
    await createParts(browser, "Busy");
    browser = await showWeb(app);
    await waitForConnection(browser, JITA, J214534);
    const parts = await partsOf(browser);
    const chain = (count) => {
      const systems = Array.from({ length: count }, (_, i) => i + 1);
      return standIn(parts, { systems, connections: systems.slice(1).map((b) => ({ id: `${b - 1}:${b}`, a: b - 1, b })) });
    };
    await showMap(browser, chain(2), [1, 2]);

    await holdWeb(browser);
    for (const count of [3, 4, 5]) await push(browser, "active-map-view", { map: chain(count) });
    await waitForMessage(browser, "Arranging the map…");
    // Every set of cards the map has from now on.
    await browser.execute(() => {
      const seen = (window.__sets = []);
      const look = () => {
        const ids = [...document.querySelectorAll(".svelte-flow__node:not(.leaving)")].map((n) => n.dataset.id);
        if (seen.at(-1) !== ids.sort().join()) seen.push(ids.join());
        requestAnimationFrame(look);
      };
      look();
    });
    await letGo(browser);
    await waitForCards(browser, [1, 2, 3]);
    await waitForMessage(browser, "Arranging the map…");
    await letGo(browser);
    await waitForCards(browser, [1, 2, 3, 4, 5]);
    // Noted a frame later.
    await browser.waitUntil(() => browser.execute(() => window.__sets.at(-1) === "1,2,3,4,5"));
    assert.deepEqual(await browser.execute(() => window.__sets), ["1,2", "1,2,3", "1,2,3,4,5"]);

    // The map is left during a calculation.
    await push(browser, "active-map-view", { map: chain(6) });
    await waitForMessage(browser, "Arranging the map…");
    await browser.execute(() => (window.__sets.length = 0));
    await switchTo(browser, "Other");
    await waitForSwitcher(browser, ["Busy", "Other"], "Other");
    // A first drawing shows nothing but its message.
    await waitForMessage(browser, "Drawing the map…");
    assert.deepEqual(await cardsOf(browser), []);
    await app.shot("drawing");
    await letGo(browser, { last: true });
    await waitForCard(browser, AMARR);
    await waitForMessage(browser, "");
    await browser.waitUntil(() => browser.execute((amarr) => window.__sets.at(-1) === amarr, String(AMARR)));
    const seen = await browser.execute(() => window.__sets);
    assert.deepEqual(seen.filter((ids) => ids !== "1,2,3,4,5"), ["", String(AMARR)]);
  });
});

appTest("in the web a hub stays in place while it unfolds and folds, and the old picture is back", "web-hub", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Hub");
    browser = await showWeb(app);
    await waitForConnection(browser, JITA, J214534);
    const [home, hub, ...others] = [1, 2, 3, 4, 5, 6, 7];
    const deadEnds = [10, 11, 12, 13, 14, 15, 16, 17];
    const lines = [[home, hub], ...others.map((id) => [home, id]), ...others.map((id) => [id, id + 20]), ...deadEnds.map((id) => [hub, id])];
    const map = standIn(await partsOf(browser), {
      systems: [home, hub, ...others, ...others.map((id) => id + 20), ...deadEnds],
      connections: lines.map(([a, b]) => ({ id: `${a}:${b}`, a, b, size: "L" })),
      dead_ends: [{ hub, systems: deadEnds, hs: 0, ls: 0, ns: 0, wh: deadEnds.length }],
      // Another one is selected.
      selected: others[0],
    });
    const folded = [home, hub, ...others, ...others.map((id) => id + 20), `group:${hub}`];
    const unfolded = [...folded.slice(0, -1), ...deadEnds];
    await showMap(browser, map, folded);
    await fitView(browser);
    await waitForRest(browser);
    const ways = () =>
      browser.execute(() =>
        [...document.querySelectorAll(".svelte-flow__edge")]
          .map((edge) => `${edge.dataset.id} ${edge.querySelector(".svelte-flow__edge-path").getAttribute("d")}`)
          .sort(),
      );
    const picture = [await places(browser), await ways()];
    const { zoom } = await viewport(browser);
    await app.shot("folded");

    const group = '.svelte-flow__node-deadEnds:not(.leaving)';
    for (const [press, shows, cards] of [
      [group, "Fold S2's 8 dead ends", unfolded],
      [".folds button", null, folded],
    ]) {
      await holdWeb(browser);
      await watch(browser, hub);
      await browser.execute((s) => document.querySelector(s).focus(), press);
      await browser.keys("Enter");
      // It takes longer than focus is waited for otherwise.
      await waitForMessage(browser, "Arranging the map…");
      await browser.pause(700);
      await letGo(browser, { last: true });
      await waitForCards(browser, cards);
      const { off, moved } = await watched(browser);
      assert.ok(!moved, "the hub got another place on the map");
      assert.ok(off < 0.6, `the hub's card moved ${off.toFixed(2)} px on screen`);
      assert.equal((await viewport(browser)).zoom, zoom);
      if (shows) {
        await waitForFocus(browser, shows);
        await app.shot("unfolded");
      } else {
        await browser.waitUntil(
          () => browser.execute((group) => document.activeElement === document.querySelector(group), group),
          { timeoutMsg: "focus never went to the folded dead ends" },
        );
      }
    }
    assert.deepEqual([await places(browser), await ways()], picture, "the old picture isn't back");
  });
});

appTest("lines that move in the web keep their gaps where they are drawn", "web-moving-gaps", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Moving");
    browser = await showWeb(app);
    await waitForConnection(browser, JITA, J214534);
    // Six systems, all connected with each other, can't be drawn without
    // crossings, and move when one more comes.
    const parts = await partsOf(browser);
    const all = (count) => {
      const systems = Array.from({ length: count }, (_, i) => i + 1);
      const connections = systems.flatMap((a) => systems.filter((b) => b > a).map((b) => ({ id: `${a}:${b}`, a, b })));
      return standIn(parts, { systems, connections });
    };
    await showMap(browser, all(6), [1, 2, 3, 4, 5, 6]);
    await fitView(browser);
    // Time goes 50 times slower for the page, so that the update is seen on
    // its way however long a frame takes.
    await browser.execute(() => {
      const real = performance.now.bind(performance);
      const from = real();
      window.__realTime = () => (performance.now = real);
      performance.now = () => from + (real() - from) / 50;
    });
    await push(browser, "active-map-view", { map: all(7) });
    await waitForCards(browser, [1, 2, 3, 4, 5, 6, 7]);
    /** What of each line is drawn, and how far that starts and ends from
     * where the whole line does. */
    const lines = () =>
      browser.execute(() => {
        const ends = (d) => {
          const spots = d.match(/-?[\d.e-]+,-?[\d.e-]+/g).map((at) => at.split(",").map(Number));
          return [spots[0], spots.at(-1)];
        };
        return [...document.querySelectorAll(".svelte-flow__edge:not(.leaving)")].map((edge) => {
          const [whole, drawn] = [".svelte-flow__edge-interaction", ".svelte-flow__edge-path"].map((s) =>
            edge.querySelector(s).getAttribute("d"));
          const [p, q] = [ends(whole), ends(drawn)];
          return { id: edge.dataset.id, whole, gap: whole !== drawn, off: Math.max(...[0, 1].map((i) => Math.hypot(p[i][0] - q[i][0], p[i][1] - q[i][1]))) };
        });
      });
    const seen = [];
    await waitUntil(
      browser,
      async () => {
        const now = await lines();
        const before = seen.at(-1);
        if (now.every((l, i) => l.whole === before?.[i].whole)) return false;
        seen.push(now);
        return seen.length === 4;
      },
      () => `the lines were on their way only ${seen.length} times`,
    );
    await browser.execute(() => window.__realTime());
    await waitForRest(browser);
    for (const at of seen) {
      const gapped = at.filter((l) => l.gap);
      assert.ok(gapped.length > 0, "no line has a gap on its way");
      // But for a gap right beside a card.
      for (const { id, off } of gapped) assert.ok(off < 50, `line ${id} is drawn ${off.toFixed()} px from where it is`);
    }
  });
});
