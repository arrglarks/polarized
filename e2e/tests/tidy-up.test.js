// #688 section 8: the button that has the web drawn from scratch, and its
// undo. `webDrawing.test.ts` has every case of what starts over, waits and is
// dropped; here is the real page, with Rust's undo slot.

import { push } from "../lib/corners.js";
import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  createMap,
  holdToast,
  restoringSettings,
  switchTo,
  waitForCard,
  waitForConnection,
  waitForFocus,
  waitForGone,
  waitForNotice,
  waitForRest,
  waitForSwitcher,
  waitForSwitchSaved,
  waitForText,
  waitUntil,
} from "../lib/ui.js";
import {
  createParts, holdWeb, letGo, partsOf, pickLayout, places, showMap, showSquare, showWeb, standIn, waitForLayout, waitForMessage,
} from "../lib/web.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;

const TIDY_UP = "Tidy up the map";
const BUTTON = `button[aria-label="${TIDY_UP}"]`;

/** Waits until the map's cards are at `want`, but for those it doesn't name. */
async function waitForPlaces(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await places(browser);
      return Object.entries(want).every(([id, at]) => last[id] === at);
    },
    () => `the cards never were at ${JSON.stringify(want)}; last: ${JSON.stringify(last)}`,
  );
  await waitForRest(browser);
}

/** Tidies up, and waits for its toast. The toast stays until it is used. */
async function tidyUp(browser) {
  await (await browser.$(BUTTON)).click();
  await waitForText(browser, await browser.$(".toast"), /^Tidied up the map/);
  await holdToast(browser);
}

appTest("a tidy up can be undone, and every card is back", "tidy-up", async (app, browser) => {
  await restoringSettings(app, async () => {
    let withTail;
    ({ browser, withTail } = await showSquare(app, "Untidy"));
    const before = await places(browser);

    // By keyboard. Tab gets there from the control before it.
    await holdWeb(browser);
    await browser.execute(() => document.querySelector(".centre-on-character").focus());
    await browser.keys("Tab");
    await waitForFocus(browser, TIDY_UP);
    await browser.keys("Enter");
    await waitForMessage(browser, "Tidying up the map…");
    const button = await browser.$(BUTTON);
    assert.equal(await button.getAttribute("aria-disabled"), "true");
    await waitForFocus(browser, TIDY_UP);
    assert.deepEqual(await places(browser), before);
    await app.shot("tidying");
    // Pressed again meanwhile, it does nothing.
    await browser.keys("Enter");
    await letGo(browser, { last: true });
    await waitForText(browser, await browser.$(".toast"), /^Tidied up the map/);
    await holdToast(browser);
    await waitForMessage(browser, "");
    assert.equal(await browser.$(".svelte-flow .marked").isExisting(), false, "nothing is new on the map");
    await waitForRest(browser);
    assert.equal(await button.getAttribute("aria-disabled"), "false");
    await waitForFocus(browser, TIDY_UP);
    const tidy = await places(browser);
    for (const id of [2, 3, 4]) assert.notEqual(tidy[id], before[id], `card ${id} stayed`);
    await app.shot("tidied-up");

    await browser.keys(["Control", "z"]);
    await waitForPlaces(browser, before);
    assert.deepEqual(await places(browser), before);
    await waitForGone(browser, ".toast");
    await app.shot("undone");

    // One that finds nothing better says so, and offers no undo.
    await tidyUp(browser);
    await (await browser.$('.toast button[aria-label="Dismiss"]')).click();
    await waitForGone(browser, ".toast");
    await (await browser.$(BUTTON)).click();
    await waitForNotice(browser, "The map is already as tidy as it gets");
    assert.equal(await browser.$(".toast").isExisting(), false);
    assert.deepEqual(await places(browser), tidy);
    await app.shot("nothing-better");

    // With a system added since, the old picture is back with that in it.
    await push(browser, "active-map-view", { map: withTail });
    await waitForConnection(browser, 4, 5);
    const larger = await places(browser);
    await waitForRest(browser);
    await tidyUp(browser);
    await waitForRest(browser);
    assert.notDeepEqual(await places(browser), larger);
    await (await browser.$(".toast").$("button=Undo")).click();
    await waitForPlaces(browser, larger);
  });
});

appTest("the button is off while the first picture is drawn, and keeps focus", "tidy-up-first", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Other");
    await addHome(browser, "Amarr", AMARR);
    await createParts(browser, "Opened");
    await waitForSwitchSaved(app);
    browser = await showWeb(app);
    await waitForConnection(browser, JITA, J214534);
    // As if the last picture had been of none of its systems: then the map is
    // drawn from scratch as it opens, and its canvas rebuilt.
    await showMap(browser, standIn(await partsOf(browser), {
      systems: [1, 2], connections: [{ id: "1:2", a: 1, b: 2 }],
    }), [1, 2]);
    await switchTo(browser, "Other");
    await waitForSwitcher(browser, ["Opened", "Other"], "Other");
    await waitForCard(browser, AMARR);
    await holdWeb(browser);
    await switchTo(browser, "Opened");
    await waitForSwitcher(browser, ["Opened", "Other"], "Opened");
    await waitForMessage(browser, "Drawing the map…");
    const isOff = () => browser.execute((button) => document.querySelector(button).getAttribute("aria-disabled"), BUTTON);
    assert.equal(await isOff(), "true");
    await browser.execute(() => document.querySelector(".centre-on-character").focus());
    await browser.keys("Tab");
    await waitForFocus(browser, TIDY_UP);
    await browser.keys("Enter");
    await app.shot("off");

    await letGo(browser, { last: true });
    await waitForConnection(browser, JITA, J214534);
    await waitForLayout(browser, "Web");
    assert.equal(await isOff(), "false");
    await waitForFocus(browser, TIDY_UP);
    await browser.keys("Enter");
    await waitForNotice(browser, "The map is already as tidy as it gets");
  });
});

appTest("picking the tree ends the offer to undo a tidy up, but no other", "tidy-up-tree", async (app, browser) => {
  await restoringSettings(app, async () => {
    let withTail;
    ({ browser, withTail } = await showSquare(app, "Back to the tree"));
    await tidyUp(browser);
    await pickLayout(browser, "Tree");
    await waitForGone(browser, BUTTON);
    // The toast is held, so it can't have run out.
    await waitForGone(browser, ".toast");
    await app.shot("tree");

    await pickLayout(browser, "Web");
    await (await browser.$(BUTTON)).waitForExist();
    await push(browser, "notice", {
      kind: "Undoable", map_id: withTail.map_id, token: 1000, action: { kind: "Unpinned", system: "Jita" },
    });
    await waitForText(browser, await browser.$(".toast"), /^Unpinned Jita/);
    await holdToast(browser);
    await pickLayout(browser, "Tree");
    await waitForGone(browser, BUTTON);
    assert.equal(await browser.$(".toast").isExisting(), true, "the other offer went too");
  });
});
