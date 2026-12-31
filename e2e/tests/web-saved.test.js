// #688 D30 to D33: a map's picture in the web is kept in the map's directory,
// and is what the map shows again after a restart. `webDrawing.test.ts` and
// `savedPicture.test.ts` have the cases; here are the real file and page.

import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  assertFitted,
  createMap,
  fitView,
  gear,
  openSettings,
  panel,
  restoringSettings,
  searchAndPick,
  switchTo,
  viewport,
  waitForCard,
  waitForCardGone,
  waitForConnection,
  waitForPanel,
  waitForRest,
  waitForSwitcher,
  waitForSwitchSaved,
  waitForText,
  waitUntil,
  zoomOut,
} from "../lib/ui.js";
import { waitForWritten } from "../lib/storage.js";
import { WRITE_TIMEOUT } from "../lib/waitUntil.js";
import { createParts, partsOf, places, showMap, showWeb, standIn, waitForLayout } from "../lib/web.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;

/** Where a saved picture has its cards, as `places` says it. */
const placesIn = ({ cards }) => Object.fromEntries(Object.entries(cards).map(([id, { x, y }]) => [id, `${x},${y}`]));

/** Where the app saves the picture of its only map. */
function pictureFile(app) {
  const maps = join(app.dataDir, "maps");
  return join(maps, readdirSync(maps)[0], "web.json");
}

/** Waits until the saved picture has exactly the cards `want`, as `places`
 * says it, and returns the file. */
async function waitForSavedPlaces(app, want) {
  const sorted = (places) => JSON.stringify(Object.entries(places).sort());
  let saved, last;
  await waitUntil(
    app.browser,
    () => {
      try {
        saved = JSON.parse(readFileSync(pictureFile(app), "utf8"));
        last = sorted(placesIn(saved));
      } catch (e) {
        last = e.message;
      }
      return last === sorted(want);
    },
    () => `the picture was never saved; last: ${last}`,
    { timeout: WRITE_TIMEOUT },
  );
  return saved;
}

/** Quits the app and moves the saved cards whose IDs `moves` says, to places
 * the web wouldn't choose for them. Returns what the file says then. */
async function movePicture(app, moves) {
  await app.quit();
  const file = pictureFile(app);
  const saved = JSON.parse(readFileSync(file, "utf8"));
  for (const [id, at] of Object.entries(saved.cards)) if (moves(id)) [at.x, at.y] = [at.x + 1234, at.y - 567];
  writeFileSync(file, JSON.stringify(saved));
  return saved;
}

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

    await waitForSavedPlaces(app, before);
    const saved = await movePicture(app, () => true);
    browser = await app.open();
    await waitForLayout(browser, "Web");
    assert.deepEqual(await places(browser), placesIn(saved));
    await app.shot("after-restart");
  });
});

appTest("a chain that was hidden before a restart is back in its old place when it is pinned again", "web-hidden-chain", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Hidden");
    await addHome(browser, "Jita", JITA);
    await searchAndPick(browser, "Pin a system", "Amarr");
    await waitForCard(browser, AMARR);
    await fitView(browser);
    await (await waitForCard(browser, AMARR)).click();
    await waitForPanel(browser, "System Amarr");
    await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
    await waitForConnection(browser, AMARR, J214534);
    browser = await showWeb(app);
    await waitForConnection(browser, AMARR, J214534);
    await waitForLayout(browser, "Web");
    await waitForSavedPlaces(app, await places(browser));

    const moved = placesIn(await movePicture(app, (id) => id !== String(JITA)));
    browser = await app.open();
    await waitForLayout(browser, "Web");
    await waitForConnection(browser, AMARR, J214534);
    assert.deepEqual(await places(browser), moved);

    await fitView(browser);
    await (await waitForCard(browser, AMARR)).click();
    await waitForPanel(browser, "System Amarr");
    await (await (await panel(browser)).$("button=Unpin")).click();
    await waitForText(browser, await browser.$(".toast"), /^Unpinned Amarr/);
    // An open panel would keep the chain on the view (#745 D8).
    await browser.keys("Escape");
    await waitForCardGone(browser, AMARR);
    await waitForCardGone(browser, J214534);
    const home = { [JITA]: moved[JITA] };
    const { gone } = await waitForSavedPlaces(app, home);
    assert.deepEqual(Object.keys(gone).sort(), [String(AMARR), String(J214534)].sort());
    await app.shot("hidden");

    browser = await app.restart();
    await waitForLayout(browser, "Web");
    assert.deepEqual(await places(browser), home);
    await searchAndPick(browser, "Pin a system", "Amarr");
    await waitForConnection(browser, AMARR, J214534);
    await waitForRest(browser);
    assert.deepEqual(await places(browser), moved);
    await fitView(browser);
    await app.shot("back");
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
    const own = await zoomOut(browser);
    await leaveAndComeBack();
    assert.deepEqual(await viewport(browser), own, "the pan and zoom are kept");

    // As if the last picture had been of none of its systems.
    await showMap(browser, standIn(await partsOf(browser), {
      systems: [1, 2, 3],
      connections: [{ id: "1:2", a: 1, b: 2 }, { id: "2:3", a: 2, b: 3 }],
    }), [1, 2, 3]);
    await leaveAndComeBack();
    assert.notEqual((await viewport(browser)).zoom, own.zoom);
    await assertFitted(browser, "drawn from scratch");
    await app.shot("fitted");
  });
});
