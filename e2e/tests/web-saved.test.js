// #688 D30 to D33: a map's picture in the web is kept in the map's directory,
// and is what the map shows again after a restart. `webDrawing.test.ts` and
// `savedPicture.test.ts` have the cases; here are the real file and page.

import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  createMap,
  fitView,
  gear,
  openSettings,
  restoringSettings,
  switchTo,
  viewport,
  waitForCard,
  waitForConnection,
  waitForRest,
  waitForSwitcher,
  waitForSwitchSaved,
  waitUntil,
} from "../lib/ui.js";
import { waitForWritten } from "../lib/storage.js";
import { WRITE_TIMEOUT } from "../lib/waitUntil.js";
import { createParts, partsOf, places, showMap, showWeb, standIn, waitForLayout } from "../lib/web.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;

/** Where a saved picture has its cards, as `places` says it. */
const placesIn = ({ cards }) => Object.fromEntries(Object.entries(cards).map(([id, { x, y }]) => [id, `${x},${y}`]));

appTest("choosing Web hides Tree direction, and a restart brings the same picture back", "web-restart", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Kept");
    /** The settings on offer from the layout on, and what is said under its chips. */
    const offered = () =>
      browser.execute(() => {
        const labels = [...document.querySelectorAll(".settings-panel [role=radiogroup]")].map((g) => g.getAttribute("aria-label"));
        const layout = document.querySelector(".settings-panel [role=radiogroup][aria-label=Layout]");
        const note = document.getElementById(layout.getAttribute("aria-describedby"))?.textContent ?? null;
        return [...labels.slice(labels.indexOf("Layout")).slice(0, 2), note];
      });
    const settings = await openSettings(browser);
    assert.deepEqual(await offered(), ["Layout", "Tree direction", null]);
    await (await settings.$("[role=radiogroup][aria-label=Layout]").$("button=Web")).click();
    const [layout, next, note] = await offered();
    assert.equal(layout, "Layout");
    assert.notEqual(next, "Tree direction");
    assert.equal(note, "Fewer crossing lines. Other members may see the map arranged differently.");
    await app.shot("settings");
    await (await gear(browser)).click();
    await waitForLayout(browser, "Web");
    await waitForWritten(browser, { layout: "web" });
    const before = await places(browser);
    assert.equal(Object.keys(before).length, 3);

    const maps = join(app.dataDir, "maps");
    const file = join(maps, readdirSync(maps)[0], "web.json");
    let last;
    await waitUntil(
      browser,
      () => {
        try {
          last = JSON.stringify(placesIn(JSON.parse(readFileSync(file, "utf8"))));
        } catch (e) {
          last = e.message;
        }
        return last === JSON.stringify(before);
      },
      () => `the picture was never saved; last: ${last}`,
      { timeout: WRITE_TIMEOUT },
    );

    // Moved, they are places the web wouldn't choose if it drew the map from
    // scratch.
    await app.quit();
    const saved = JSON.parse(readFileSync(file, "utf8"));
    for (const at of Object.values(saved.cards)) [at.x, at.y] = [at.x + 1234, at.y - 567];
    writeFileSync(file, JSON.stringify(saved));
    browser = await app.open();
    await waitForLayout(browser, "Web");
    assert.deepEqual(await places(browser), placesIn(saved));
    await app.shot("after-restart");
  });
});

appTest("a map that is another one when it shows again is fitted to the window", "web-fits-anew", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Other");
    await addHome(browser, "Amarr", AMARR);
    await createParts(browser, "Changed");
    await waitForSwitchSaved(app);
    browser = await showWeb(app);
    await waitForConnection(browser, JITA, J214534);
    const leaveAndComeBack = async () => {
      await switchTo(browser, "Other");
      await waitForSwitcher(browser, ["Changed", "Other"], "Other");
      await waitForCard(browser, AMARR);
      await switchTo(browser, "Changed");
      await waitForSwitcher(browser, ["Changed", "Other"], "Changed");
      await waitForConnection(browser, JITA, J214534);
      await waitForRest(browser);
    };

    // Further out than so small a map is when fitted.
    for (let i = 0; i < 3; i++) await (await browser.$(".svelte-flow__controls-zoomout")).click();
    await browser.pause(500);
    const own = await viewport(browser);
    await leaveAndComeBack();
    assert.deepEqual(await viewport(browser), own, "the pan and zoom are kept");

    // As if the last picture had been of none of its systems.
    await showMap(browser, standIn(await partsOf(browser), {
      systems: [1, 2, 3],
      connections: [{ id: "1:2", a: 1, b: 2 }, { id: "2:3", a: 2, b: 3 }],
    }), [1, 2, 3]);
    await leaveAndComeBack();
    const shown = await viewport(browser);
    assert.notEqual(shown.zoom, own.zoom);
    await fitView(browser);
    const fitted = await viewport(browser);
    for (const of of ["x", "y", "zoom"]) {
      assert.ok(Math.abs(shown[of] - fitted[of]) < 1, `${of} is ${shown[of]}, and ${fitted[of]} once fitted`);
    }
    await app.shot("fitted");
  });
});
