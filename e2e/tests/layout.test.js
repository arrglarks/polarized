// #688 section 9: switching between the tree and the web in Settings.
// `webDrawing.test.ts` has the cases of what is worked out and what is
// dropped; here is the real page. That the setting works by keyboard is in
// `arrangement.test.js`, and that it lasts over a restart in `web-saved.test.js`.

import { push, unfoldDeadEnds } from "../lib/corners.js";
import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  createMap,
  fitView,
  pickSetting,
  restoringSettings,
  searchAndPick,
  switchTo,
  viewport,
  waitForCard,
  waitForPanel,
  waitForRest,
  waitForSwitcher,
} from "../lib/ui.js";
import {
  createParts, holdWeb, letGo, pickLayout, places, showSquare, showsWeb, waitForLayout, waitForMessage,
} from "../lib/web.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;

/** Moves the view away from how the map is fitted, and returns it. */
async function zoomOut(browser) {
  for (let i = 0; i < 3; i++) await (await browser.$(".svelte-flow__controls-zoomout")).click();
  await browser.pause(500);
  return viewport(browser);
}

/** Asserts that the map is fitted to the window: fitting it changes nothing. */
async function assertFitted(browser, when) {
  const shown = await viewport(browser);
  await fitView(browser);
  const fitted = await viewport(browser);
  for (const of of ["x", "y", "zoom"]) {
    assert.ok(Math.abs(shown[of] - fitted[of]) < 1, `${when}: ${of} is ${shown[of]}, and ${fitted[of]} once fitted`);
  }
}

appTest("the tree stays usable until the web is ready, and picking it again cancels that", "layout-waits", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createParts(browser, "Waiting");
    const view = await zoomOut(browser);
    const tree = await places(browser);
    await holdWeb(browser);
    await pickSetting(browser, "Layout", "Web");
    await waitForMessage(browser, "Drawing the map…");
    assert.equal(await showsWeb(browser), false);
    assert.deepEqual([await places(browser), await viewport(browser)], [tree, view]);
    await app.shot("waiting");
    // Clicks and changes go on as ever.
    await (await card(browser, J214534)).click();
    await waitForPanel(browser, "System J214534");
    await searchAndPick(browser, "Pin a system", "Amarr");
    await waitForCard(browser, AMARR);

    await pickSetting(browser, "Layout", "Tree");
    await waitForMessage(browser, "");
    await letGo(browser);
    await browser.pause(500);
    assert.equal(await showsWeb(browser), false);
    const { [AMARR]: _, ...others } = await places(browser);
    assert.deepEqual([others, await viewport(browser)], [tree, view]);

    // Once it is ready, what is selected and focused stays so.
    await pickSetting(browser, "Layout", "Web");
    await waitForMessage(browser, "Drawing the map…");
    await browser.execute((id) => document.querySelector(`.svelte-flow__node[data-id="${id}"]`).focus(), J214534);
    await letGo(browser, { last: true });
    await waitForLayout(browser, "Web");
    await waitForMessage(browser, "");
    await browser.waitUntil(
      () => browser.execute((id) => document.activeElement.dataset.id === String(id), J214534),
      { timeoutMsg: "focus never went back to the card" },
    );
    await waitForPanel(browser, "System J214534");
    await assertFitted(browser, "once the web is ready");
    await app.shot("web");
  });
});

appTest("the web is as it was after a look at the tree, with what was missed", "layout-switch", async (app, browser) => {
  await restoringSettings(app, async () => {
    let withTail;
    ({ browser, withTail } = await showSquare(app, "Square"));
    const web = await places(browser);
    await zoomOut(browser);

    await holdWeb(browser);
    await pickLayout(browser, "Tree");
    assert.notDeepEqual(await places(browser), web);
    await assertFitted(browser, "the tree");
    // Meanwhile a system comes, and the web isn't worked out for it.
    await push(browser, "active-map-view", { map: withTail });
    await waitForCard(browser, 5);
    assert.equal(await browser.execute(() => window.__orders.length), 0, "the web was worked out behind the tree");
    await app.shot("tree");

    await letGo(browser, { last: true });
    await pickLayout(browser, "Web");
    const { 5: tail, ...others } = await places(browser);
    assert.ok(tail);
    assert.deepEqual(others, web, "the web isn't as it was");
    assert.equal(await browser.$(".svelte-flow .marked").isExisting(), false, "what was missed is marked");
    await assertFitted(browser, "back in the web");
    await app.shot("web");
  });
});

appTest("after a change of layout every map is fitted once, and hubs stay unfolded", "layout-fits", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Other");
    await addHome(browser, "Amarr", AMARR);
    await waitForCard(browser, AMARR);
    const other = await zoomOut(browser);
    await createParts(browser, "Main");
    const cards = Object.keys(await places(browser)).sort();
    await unfoldDeadEnds(browser, JITA, J214534);
    await waitForRest(browser);

    for (const layout of ["Web", "Tree"]) {
      await zoomOut(browser);
      await pickLayout(browser, layout);
      assert.deepEqual(Object.keys(await places(browser)).sort(), cards);
      assert.ok(await browser.$(".folds button").isDisplayed(), "the hub was folded");
      await assertFitted(browser, "the map that shows");
    }

    await pickLayout(browser, "Web");
    const mine = await zoomOut(browser);
    await switchTo(browser, "Other");
    await waitForSwitcher(browser, ["Main", "Other"], "Other");
    await waitForCard(browser, AMARR);
    assert.notDeepEqual(await viewport(browser), other);
    await assertFitted(browser, "the other map");
    const kept = await zoomOut(browser);
    // Once: after that each map keeps the user's view.
    await switchTo(browser, "Main");
    await waitForCard(browser, J214534);
    await waitForRest(browser);
    assert.deepEqual(await viewport(browser), mine);
    await switchTo(browser, "Other");
    await waitForCard(browser, AMARR);
    await waitForRest(browser);
    assert.deepEqual(await viewport(browser), kept);
  });
});
