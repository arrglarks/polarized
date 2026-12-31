// #688: the web layout in the real app, worked out in a web worker under the
// app's content security policy. Its rules are checked in the UI's own tests.

import { readFileSync } from "node:fs";
import saved from "../../crates/app/ui/src/lib/testMaps/15-three-loops.ts";
import { play } from "../../crates/app/ui/src/lib/web/bench/model.ts";
import { appTest } from "../lib/harness.js";
import {
  assert,
  clickConnection,
  clickGhostLine,
  clickMiddleOf,
  fitView,
  invoke,
  pickSetting,
  restoringSettings,
  spotOnLine,
  waitForConnection,
  waitForGhosts,
  waitForGone,
  waitForNotice,
  waitForOpenRow,
  waitForPanel,
  waitForRest,
  waitUntil,
} from "../lib/ui.js";
import { createParts, partsOf, places, showMap, showWeb, standIn } from "../lib/web.js";

const H = 60 * 60 * 1000;

/** The places saved for the test map, one set per step. */
function savedPlaces() {
  const file = new URL("../../crates/app/ui/src/lib/web/bench/places/15-three-loops.txt", import.meta.url);
  const [, ...steps] = readFileSync(file, "utf8").split(/^# .*\n/m);
  return steps.map((step) => Object.fromEntries(step.trim().split("\n").map((line) => line.split("  "))));
}

/** How each line and label of the map is drawn, but for its way and its text. */
function looks(browser) {
  return browser.execute(() => {
    const of = (el, ...names) => names.map((name) => `${name} ${getComputedStyle(el)[name]}`).join(", ");
    const lines = [...document.querySelectorAll(".svelte-flow__edge")].map((edge) => {
      const path = edge.querySelector(".svelte-flow__edge-path");
      const style = of(path, "stroke", "strokeWidth", "strokeDasharray", "opacity", "strokeOpacity", "animationName");
      return `${edge.dataset.id}: ${style}, all of it ${of(edge, "opacity")}`;
    });
    const labels = [...document.querySelectorAll(".svelte-flow__edge-label")].map(
      (label) => `a label: ${of(label, "color", "fontWeight", "opacity")}`,
    );
    return [...lines, ...labels].sort();
  });
}

/** Moves the pointer to `at`, a spot on the page. */
async function pointAt(browser, { x, y }) {
  await browser.action("pointer").move({ x, y, origin: "viewport" }).perform(true);
}

appTest("the web's cards are where they were saved, update after update", "web-places", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Loops");
    browser = await showWeb(app);
    await waitForConnection(browser, 30000142, 31000100);
    const map = await partsOf(browser);
    const steps = savedPlaces();
    const shapes = play(saved);
    assert.equal(steps.length, shapes.length);
    for (const [i, { homes, systems, connections, unknowns }] of shapes.entries()) {
      const wormhole = (sig_id) => ({ ...map.connections[0].a_wormhole, sig_id });
      const shown = standIn(map, {
        systems,
        connections: connections.map(({ id, a, b, collapsed, a_sig }) => (
          { id, a, b, collapsed, a_wormhole: wormhole(a_sig ?? null), b_wormhole: wormhole(null) })),
        unknowns: unknowns.map((u) => ({ ...u, expires_at: Date.now() + 9 * H })),
        homes,
      });
      await showMap(browser, shown, Object.keys(steps[i]));
      let last;
      await waitUntil(
        browser,
        async () => JSON.stringify(sorted((last = await places(browser)))) === JSON.stringify(sorted(steps[i])),
        () => `step ${i}'s cards never were in their places; last: ${JSON.stringify(last)}`,
      );
      if (i === 0) {
        // It has been drawn for another map until now, and is fitted by hand.
        await fitView(browser);
        await app.shot("start");
      }
    }
    await fitView(browser);
    await app.shot("end");
  });
});

const sorted = (places) => Object.entries(places).sort(([p], [q]) => (p < q ? -1 : 1));

/** Every state a line can be in, each on a connection of system 1. */
function everyState(map) {
  const now = Date.now();
  const at = (hours) => ({ eol4h_at: now + (hours - 4) * H, eol1h_at: now + (hours - 1) * H, expires_at: now + hours * H });
  const mass = (mass) => ({ reported: { ...map.connections[0].reported, mass: { mass, at: 0 } } });
  const states = {
    10: { estimate: at(20), size: "L" },
    11: mass("Reduced"),
    12: mass("Critical"),
    13: { estimate: at(3) },
    14: { estimate: at(0.5) },
    15: { estimate: at(-1) },
    16: { collapsed: true },
    17: { eve_scout_entry: "1" },
    18: { a_wormhole: { ...map.connections[0].a_wormhole, conflict: true } },
    // On the picked route, about to be removed, and to a hub.
    19: {}, 20: {}, 21: {},
  };
  const systems = Object.keys(states).map(Number);
  const removal = {
    connection: "1:20", from: 1, to: 20, sig_id: null, systems: [20], connections: ["1:20"], lone_pins: [],
    characters: [], signatures: 0,
  };
  const shown = standIn(map, {
    systems: [1, ...systems, 22, 23],
    connections: [
      ...systems.map((b) => ({ id: `1:${b}`, a: 1, b, ...states[b] })),
      ...[22, 23].map((b) => ({ id: `21:${b}`, a: 21, b, eve_scout_entry: String(b) })),
    ],
    unknowns: [{ system: 1, sig_id: "ABC-123", expires_at: now + 9 * H, size: "M" }],
    dead_ends: [{ hub: 21, systems: [22, 23], hs: 0, ls: 0, ns: 0, wh: 2 }],
    removal,
  });
  return { shown, cards: [1, ...systems, "group:21", "unknown:1/ABC-123"] };
}

/** Pushes a picked route that goes over `connection`, from its system `a` to `b`. */
async function pickRoute(browser, connection, a, b) {
  await browser.execute(
    async (id, a, b) => {
      const { invoke } = window.__TAURI_INTERNALS__;
      const topic = await invoke("get_destinations");
      const hole = { kind: "Connection", size: "M", mass: null, doubtful: false, estimate: null, sig_id: "ABC-123" };
      const systems = [a, b].map((system_id, i) => ({
        system_id, system_name: `S${system_id}`, region: "The Forge", security: "0.9", class: "HS", space: "HighSec",
        entered: i === 0 ? null : { ...hole, id },
      }));
      const list = [{ ...topic.list[0], system_id: b, is_start: false }];
      const picked = { system_id: b, main: { systems, notes: [] }, doubtful: null };
      await invoke("plugin:event|emit", { event: "destinations", payload: { ...topic, list, picked } });
    },
    connection,
    a,
    b,
  );
  await browser.waitUntil(
    () => browser.execute((id) => document.querySelector(`.svelte-flow__edge.on-route[data-id="${id}"]`) !== null, connection),
    { timeoutMsg: "the route never showed on the map" },
  );
}

appTest("every state of a line looks in the web as it does on the tree, in both themes", "web-states", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "States");
    const seen = {};
    for (const layout of ["tree", "web"]) {
      if (layout === "web") browser = await showWeb(app);
      await waitForConnection(browser, 30000142, 31000100);
      const { shown, cards } = everyState(await partsOf(browser));
      await showMap(browser, shown, cards);
      await pickRoute(browser, "1:19", 1, 19);
      await fitView(browser);
      // The marks of what is new have gone.
      await waitForGone(browser, ".svelte-flow__edge.marked");
      for (const theme of ["light", "dark"]) {
        await browser.execute((theme) => (document.documentElement.dataset.theme = theme), theme);
        seen[`${layout} ${theme}`] = await looks(browser);
        await app.shot(`${layout}-${theme}`);
      }
    }
    assert.equal(seen["tree light"].length, 14 + 9);
    assert.deepEqual(seen["web light"], seen["tree light"]);
    assert.deepEqual(seen["web dark"], seen["tree dark"]);
    assert.notDeepEqual(seen["web dark"], seen["web light"]);
  });
});

/** Waits until the open panel is that of the connection `between` two systems
 * that claims `sig`. */
async function waitForClaim(browser, between, sig) {
  await waitForPanel(browser, between);
  await browser.waitUntil(
    () => browser.execute((sig) => document.querySelector("aside").textContent.includes(sig), sig),
    { timeoutMsg: `the open connection never was the one through ${sig}` },
  );
}

async function closePanel(browser) {
  await (await browser.$("aside button[aria-label=Close]")).click();
  await waitForPanel(browser, null);
}

/** The label on a line that says `text`. */
function label(browser, text) {
  return browser.$(`//div[contains(@class, "connection-label")][normalize-space(.)="${text}"]`);
}

appTest("a click on a line of the web, or on its label, opens its connection", "web-clicks", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Clicks");
    browser = await showWeb(app);
    await waitForConnection(browser, 30000142, 31000100);
    const map = await partsOf(browser);
    const via = { system: 1, sig: "BBB-222" };
    const claims = (sig_id) => ({ a_wormhole: { ...map.connections[0].a_wormhole, system: 1, sig_id } });
    const shown = standIn(map, {
      systems: [1, 2, 3],
      connections: [
        { id: "1:2", a: 1, b: 2, size: "L", ...claims("AAA-111") },
        { id: "1:2@1/BBB-222", a: 1, b: 2, size: "XL", ...claims("BBB-222") },
        { id: "1:3", a: 1, b: 3 },
      ],
    });
    await showMap(browser, shown, [1, 2, 3]);
    await fitView(browser);
    await app.shot("parallel");

    const between = "Connection S1 to S2";
    await clickConnection(browser, 1, 2);
    await waitForClaim(browser, between, "AAA-111");
    await closePanel(browser);
    await clickConnection(browser, 1, 2, via);
    await waitForClaim(browser, between, "BBB-222");
    // From one to the other, with the panel open.
    await clickMiddleOf(browser, await label(browser, "L"));
    await waitForClaim(browser, between, "AAA-111");
    await clickMiddleOf(browser, await label(browser, "XL"));
    await waitForClaim(browser, between, "BBB-222");
  });
});

// #731: as on the tree. On the real map, as it selects the system in Rust.
appTest("a click on a line of the web to an unknown system, or on its label, opens its row", "web-unknown-clicks", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Unknown clicks");
    await invoke(browser, "set_signature_size", { systemId: 30000142, sigId: "ABC-123", size: "M" });
    browser = await showWeb(app);
    await waitForConnection(browser, 30000142, 31000100);
    await waitForGhosts(browser, ["30000142/ABC-123"]);
    await fitView(browser);
    await clickMiddleOf(browser, await label(browser, "M"));
    await waitForPanel(browser, "System Jita");
    await waitForOpenRow(browser, "ABC-123");
    await closePanel(browser);
    await clickGhostLine(browser, 30000142, "ABC-123");
    await waitForPanel(browser, "System Jita");
    await waitForOpenRow(browser, "ABC-123");
    await app.shot("row");
  });
});

// #714: on the tree they are arcs beside the two cards, one inside the other.
appTest("each of three connections between neighbours on the tree opens by its line and its label", "tree-parallel-clicks", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Neighbours");
    const map = await partsOf(browser);
    const three = [["AAA-111", "S"], ["BBB-222", "L"], ["CCC-333", "XL"]];
    const shown = standIn(map, {
      systems: [1, 2, 3],
      connections: [
        { id: "1:2", a: 1, b: 2 },
        { id: "1:3", a: 1, b: 3 },
        ...three.map(([sig, size]) => (
          { id: `2:3@2/${sig}`, a: 2, b: 3, size, a_wormhole: { ...map.connections[0].a_wormhole, system: 2, sig_id: sig } }
        )),
      ],
    });
    await showMap(browser, shown, [1, 2, 3]);
    for (const direction of ["Left to right", "Top to bottom"]) {
      await pickSetting(browser, "Tree direction", direction);
      await waitForRest(browser);
      await fitView(browser);
      // The marks of what is new, which take clicks on the line too, have gone.
      await waitForGone(browser, ".svelte-flow__edge.marked");
      await app.shot(direction.replaceAll(" ", "-").toLowerCase());
      for (const [sig, size] of three) {
        await clickConnection(browser, 2, 3, { system: 2, sig });
        await waitForClaim(browser, "Connection S2 to S3", sig);
        await closePanel(browser);
        await clickMiddleOf(browser, await label(browser, size));
        await waitForClaim(browser, "Connection S2 to S3", sig);
        await closePanel(browser);
      }
    }
  });
});

// #724: with this many labels below one card, the last two of the three used to be on top of each other.
appTest("top to bottom, each of three connections between a hub and its child opens by its label", "tree-hub-label-clicks", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Hub");
    const map = await partsOf(browser);
    const children = [2, 3, 4, 5, 6, 7, 8, 9, 10];
    const three = [["AAA-111", "S"], ["BBB-222", "L"], ["CCC-333", "XL"]];
    const reported = { ...map.connections[0].reported, mass: { mass: "Reduced", at: Date.now() } };
    const to = (b, sig, size) => (
      { id: `1:${b}@1/${sig}`, a: 1, b, size, reported, a_wormhole: { ...map.connections[0].a_wormhole, system: 1, sig_id: sig } }
    );
    const connections = children.flatMap((b) =>
      b === 6 ? three.map(([sig, size]) => to(b, sig, size)) : [to(b, `YYY-${b}`, "M"), to(b, `ZZZ-${b}`, "M")]);
    await showMap(browser, standIn(map, { systems: [1, ...children], connections }), [1, ...children]);
    await pickSetting(browser, "Tree direction", "Top to bottom");
    await waitForRest(browser);
    await fitView(browser);
    // The marks of what is new, which take clicks too, have gone.
    await waitForGone(browser, ".svelte-flow__edge.marked");
    await app.shot("labels");
    for (const [sig, size] of three) {
      await clickMiddleOf(browser, await label(browser, `${size} · reduced`));
      await waitForClaim(browser, "Connection S1 to S6", sig);
      await closePanel(browser);
    }
  });
});

appTest("the web's gaps follow the picked route, and a line pointed at glows whole", "web-gaps", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Gaps");
    browser = await showWeb(app);
    await waitForConnection(browser, 30000142, 31000100);
    // Five systems, all connected with each other, can't be drawn without a crossing.
    const systems = [1, 2, 3, 4, 5];
    const connections = systems.flatMap((a) =>
      systems.filter((b) => b > a).map((b) => ({ id: `${a}:${b}`, a, b, size: "L" })));
    await showMap(browser, standIn(await partsOf(browser), { systems, connections }), systems);
    await fitView(browser);

    /** The lines, each with its whole way and what is drawn of it. */
    const lines = () =>
      browser.execute(() =>
        [...document.querySelectorAll(".svelte-flow__edge")].map((edge) => ({
          id: edge.dataset.id,
          whole: edge.querySelector(".svelte-flow__edge-interaction").getAttribute("d"),
          drawn: edge.querySelector(".svelte-flow__edge-path").getAttribute("d"),
          glow: edge.querySelector(".glow")?.getAttribute("d") ?? null,
        })),
      );
    const withGap = (all) => all.filter((l) => l.drawn !== l.whole).map((l) => l.id);
    const before = await places(browser);
    const [gapped] = withGap(await lines());
    assert.ok(gapped, "no line has a gap");
    await app.shot("gap");

    const glowing = async (id) => {
      let last;
      await waitUntil(
        browser,
        async () => {
          last = (await lines()).filter((l) => l.glow !== null);
          return last.map((l) => l.id).join() === (id ?? "");
        },
        () => `${id ?? "nothing"} never was all that glowed; last: ${JSON.stringify(last)}`,
      );
      return last[0];
    };
    await pointAt(browser, await spotOnLine(browser, gapped, 1 / 5));
    const lit = await glowing(gapped);
    assert.equal(lit.glow, lit.whole);
    assert.equal(lit.drawn, lit.whole, "the line pointed at still has its gap");
    await app.shot("glow");
    await pointAt(browser, { x: 5, y: 5 });
    await glowing(null);
    assert.ok(withGap(await lines()).includes(gapped));

    const [a, b] = gapped.split(":").map(Number);
    await pickRoute(browser, gapped, a, b);
    const now = withGap(await lines());
    assert.ok(now.length > 0 && !now.includes(gapped), `on the route ${gapped} has no gap, but the lines it crosses: ${now}`);
    assert.deepEqual(await places(browser), before, "picking a route arranged the map again");
    await app.shot("route");
  });
});

appTest("when the web's worker fails, the member is told and the map shows as a tree", "web-failure", async (app, browser) => {
  await restoringSettings(app, async () => {
    browser = await showWeb(app);
    // A worker whose script isn't there, as if it couldn't be loaded.
    await browser.execute(() => {
      window.RealWorker = window.Worker;
      window.Worker = class extends window.RealWorker {
        constructor(url, options) {
          super(new URL("/assets/missing.js", url), options);
        }
      };
    });
    await createParts(browser, "Broken");
    const told = "The web can't be drawn, so the map shows as a tree: its worker didn't start";
    await waitForNotice(browser, told);
    const all = await browser.execute(
      (told) => [...document.querySelectorAll(".notices li")].filter((n) => n.textContent.includes(told)).length,
      told,
    );
    assert.equal(all, 1, "told once, though the map has changed since");
    const web = () => browser.execute(() => document.querySelector(".canvas.web") !== null);
    assert.equal(await web(), false);
    await clickConnection(browser, 30000142, 31000100);
    await waitForPanel(browser, "Connection Jita to J214534");
    await app.shot("tree");

    // The next change tries again.
    await browser.execute(() => (window.Worker = window.RealWorker));
    const shown = standIn(await partsOf(browser), {
      systems: [1, 2], connections: [{ id: "1:2", a: 1, b: 2 }],
    });
    await showMap(browser, shown, [1, 2]);
    await browser.waitUntil(web, { timeoutMsg: "the web never came back" });
    await waitForRest(browser);
    await clickConnection(browser, 1, 2);
    await waitForPanel(browser, "Connection S1 to S2");
    await app.shot("web-again");
  });
});
