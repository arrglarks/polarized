// #586: a member picks in Settings what the map's lines show: signatures,
// size, time left and mass, each on or off, in the tree and the web alike.

import { appTest } from "../lib/harness.js";
import { waitForWritten } from "../lib/storage.js";
import {
  assert,
  clickConnection,
  createMap,
  cutOff,
  fitView,
  openSettingsGroup,
  pickSetting,
  pressesLikeMacWebKit,
  restoringSettings,
  waitForGone,
  waitForPanel,
  waitForRest,
} from "../lib/ui.js";
import { waitUntil } from "../lib/waitUntil.js";
import { createParts, holdWeb, letGo, partsOf, pickLayout, places, showMap, standIn, waitForWorkers } from "../lib/web.js";

const HOUR = 3_600_000;
const PARTS = ["Signature", "Size", "Time left", "Mass"];
const GROUP = "[role=group][aria-label='Show on lines']";

/** A stand-in map, made of `map`'s parts, whose lines have all there is to say. */
function everyPart(map) {
  const now = Date.now();
  const [one] = map.connections;
  const claims = (a, b = null) => ({
    a_wormhole: { ...one.a_wormhole, system: 1, sig_id: a },
    b_wormhole: { ...one.b_wormhole, sig_id: b },
  });
  const mass = (mass) => ({ reported: { eol: null, mass: { mass, at: now }, collapsed: null } });
  const expires = (at) => ({ estimate: { eol4h_at: at - 4 * HOUR, eol1h_at: at - HOUR, expires_at: at } });
  return standIn(map, {
    systems: [1, 2, 3, 4, 5],
    connections: [
      { id: "1:2", a: 1, b: 2, size: "XL", warning: true, ...expires(now + 3.5 * HOUR), ...mass("Reduced"), ...claims("ABC-123", "XYZ-789") },
      { id: "1:3", a: 1, b: 3, size: "L" },
      { id: "1:4", a: 1, b: 4, collapsed: true, ...claims("GHI-123") },
      { id: "1:5", a: 1, b: 5, size: "M", ...expires(now - HOUR), ...mass("Critical") },
    ],
    unknowns: [{ system: 1, sig_id: "QKD-418", size: "S", ...mass("Critical"), expires_at: now + 20 * HOUR }],
  });
}

/** What the lines say: their labels and their signatures. */
const ALL = ["S · <10%", "L", "collapsed", "expired", "⚠ XL · 3h · <50%"];
const SIGNATURES = { Tree: ["ABC", "GHI"], "Top to bottom": ["ABC", "GHI"], Web: ["ABC", "GHI", "XYZ"] };

/** Waits until the lines have exactly these labels and signatures. */
async function waitForLines(browser, labels, signatures) {
  const want = JSON.stringify([[...labels].sort(), [...signatures].sort()]);
  let last;
  await waitUntil(
    browser,
    async () => {
      const said = await browser.execute(() =>
        [".connection-label", ".line-signature"].map((selector) =>
          [...document.querySelectorAll(selector)].map((el) => el.textContent.replace(/\s+/g, " ").trim()),
        ),
      );
      last = JSON.stringify(said.map((texts) => texts.sort()));
      return last === want;
    },
    () => `the lines never said ${want}; last: ${last}`,
  );
}

/** What the setting must leave as it is: where cards and lines are, and how lines look. */
async function drawing(browser) {
  const lines = await browser.execute(() =>
    [...document.querySelectorAll(".svelte-flow__edge")].map((edge) => [
      edge.dataset.id,
      ...[...edge.querySelectorAll("path")].map((path) => {
        const { stroke, strokeWidth, strokeDasharray } = getComputedStyle(path);
        return [path.getAttribute("d"), stroke, strokeWidth, strokeDasharray].join();
      }),
    ]),
  );
  return { cards: await places(browser), lines };
}

/** The parts that Settings, open at "Map view", has switched on. */
function switchedOn(browser) {
  return browser.execute(
    (group) => [...document.querySelectorAll(`${group} label`)].filter((l) => l.querySelector("input").checked).map((l) => l.textContent.trim()),
    GROUP,
  );
}

/** Switches `parts` over in Settings with the pointer, and closes it with Esc. */
async function switchOver(browser, ...parts) {
  await openSettingsGroup(browser, "Map view");
  for (const part of parts) {
    const box = await browser.$(`${GROUP}`).$(`.//label[normalize-space(.)="${part}"]/input`);
    await box.click();
    assert.ok(await box.isFocused(), "focus stays on the checkbox");
  }
  await browser.keys("Escape");
  await waitForGone(browser, ".settings-panel");
}

/** Lets the web's worker, held by `holdWeb`, draw the map with what was switched
 * over, and waits until the map shows that. In the tree nothing waits. */
async function drawAgain(browser) {
  while (await browser.execute(() => window.__orders?.length > 0)) {
    await letGo(browser);
    await waitForWorkers(browser);
  }
}

appTest("what lines show is switched on and off in Settings, in the tree and the web", "line-parts", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Parts");
    const map = everyPart(await partsOf(browser));
    await pressesLikeMacWebKit(browser);
    await openSettingsGroup(browser, "Map view");
    assert.deepEqual(await switchedOn(browser), PARTS, "all by default");
    assert.deepEqual(await cutOff(browser), []);
    await app.shot("settings");
    await browser.keys("Escape");

    for (const layout of Object.keys(SIGNATURES)) {
      if (layout === "Top to bottom") await pickSetting(browser, "Tree direction", layout);
      if (layout === "Web") await pickLayout(browser, layout);
      await showMap(browser, map, [1, 2, 3, 4, 5, "unknown:1/QKD-418"]);
      await waitForLines(browser, ALL, SIGNATURES[layout]);
      await waitForRest(browser);
      await waitForGone(browser, ".svelte-flow__edge.marked");
      await fitView(browser);
      const before = await drawing(browser);
      // What is switched off goes at once, and not with the web's next picture.
      if (layout === "Web") await holdWeb(browser);
      await app.shot(`${layout.replaceAll(" ", "-")}-all`);

      const without = {
        Signature: [ALL, []],
        Size: [["<10%", "collapsed", "expired", "⚠ 3h · <50%"], SIGNATURES[layout]],
        "Time left": [["S · <10%", "L", "collapsed", "⚠ XL · <50%"], SIGNATURES[layout]],
        Mass: [["S", "L", "collapsed", "expired", "⚠ XL · 3h"], SIGNATURES[layout]],
      };
      for (const [part, [labels, signatures]] of Object.entries(without)) {
        await switchOver(browser, part);
        await waitForLines(browser, labels, signatures);
        await drawAgain(browser);
        await waitForLines(browser, labels, signatures);
        assert.deepEqual(await drawing(browser), before, `${layout} without ${part}`);
        await switchOver(browser, part);
        await drawAgain(browser);
        await waitForLines(browser, ALL, SIGNATURES[layout]);
      }

      await switchOver(browser, ...PARTS);
      await waitForLines(browser, ["collapsed", "⚠"], []);
      await drawAgain(browser);
      await waitForLines(browser, ["collapsed", "⚠"], []);
      assert.deepEqual(await drawing(browser), before, `${layout} with every part off`);
      await app.shot(`${layout.replaceAll(" ", "-")}-none`);
      // All the rest says what it always does.
      assert.match(await (await browser.$('.svelte-flow__node[data-id="unknown:1/QKD-418"]')).getText(), /QKD-418/);
      await clickConnection(browser, 1, 2);
      await waitForPanel(browser, "Connection S1 to S2");
      const panel = await (await browser.$("aside")).getText();
      for (const said of [/ABC-123/, /XYZ-789/, /3h \d\dm/]) assert.match(panel, said);
      await (await browser.$("aside button[aria-label=Close]")).click();
      await waitForPanel(browser, null);
      await switchOver(browser, ...PARTS);
      await drawAgain(browser);
      await waitForLines(browser, ALL, SIGNATURES[layout]);
    }
  });
});

appTest("what lines show is picked by keyboard, for every map, and kept", "line-parts-kept", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Kept");
    const group = await openSettingsGroup(browser, "Map view");
    // From the last select on.
    await browser.execute((el) => [...el.querySelectorAll("select")].at(-1).focus(), group);
    await browser.keys("Tab");
    await browser.keys(" ");
    await waitForWritten(browser, { lineSignature: "off", lineMass: null });
    for (let i = 0; i < 3; i++) await browser.keys("Tab");
    await browser.keys(" ");
    await waitForWritten(browser, { lineSignature: "off", lineSize: null, lineTimeLeft: null, lineMass: "off" });
    await browser.keys("Escape");
    await waitForGone(browser, ".settings-panel");

    await createMap(browser, "Another");
    await openSettingsGroup(browser, "Map view");
    assert.deepEqual(await switchedOn(browser), ["Size", "Time left"]);

    // One that can't be read is on, and the others are as they were.
    await browser.execute(() => localStorage.setItem("polarized.lineSize", "maybe"));
    await waitForWritten(browser, { lineSignature: "off", lineSize: "maybe", lineMass: "off" });
    browser = await app.restart();
    await openSettingsGroup(browser, "Map view");
    assert.deepEqual(await switchedOn(browser), ["Size", "Time left"]);
  });
});
