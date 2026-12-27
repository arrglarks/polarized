// #582: a system left with no connections, neither a home nor pinned, has
// Remove system in its panel. It runs at once, with the undo toast; the
// panel closes and focus goes to the canvas.

import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  createMap,
  fitView,
  panel,
  searchAndPick,
  waitForCard,
  waitForCardGone,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const DODIXIE = 30002659;

appTest("a system left alone can be removed, and undone", "remove-system", async (app, browser) => {
  await createMap(browser, "Leftovers");
  await addHome(browser, "Jita", JITA);
  await searchAndPick(browser, "Pin a system", "Amarr");
  await (await waitForCard(browser, AMARR)).click();
  const aside = await browser.$("aside[aria-label='System Amarr']");
  await aside.waitForDisplayed();
  await searchAndPick(browser, "Connect to a system", "Dodixie", await panel(browser));
  await waitForCard(browser, DODIXIE);
  await (await aside.$("button=Unpin")).click();
  await (await aside.$("button=Pin")).waitForExist();
  const remove = () => aside.$("button=Remove system");
  assert.equal(await (await remove()).isExisting(), false, "offered while connected");

  // Its only connection goes, keeping Amarr, which no home reaches.
  await fitView(browser);
  await clickConnection(browser, AMARR, DODIXIE);
  const line = await browser.$("aside[aria-label='Connection Amarr to Dodixie']");
  await line.waitForDisplayed();
  await (await line.$("button=Remove…")).click();
  const question = await line.$(".ask[role=group]");
  await question.waitForDisplayed();
  await (await question.$("button=Keep Amarr")).click();
  // The chip's preview makes the question taller and moves Remove down. A
  // click aimed before that misses it.
  await waitForText(browser, question, /Remove 1 system\?/);
  await (await question.$("button=Remove")).click();
  await waitForCardGone(browser, DODIXIE);

  // Now nothing but Remove system takes Amarr off the map.
  await aside.waitForDisplayed();
  await (await remove()).waitForDisplayed({ timeoutMsg: "Amarr can't be removed" });
  assert.ok((await (await remove()).getAttribute("class")).includes("danger"));
  await app.shot("offered");
  await browser.execute((el) => el.focus(), await remove());
  await browser.keys("Enter");
  await waitForCardGone(browser, AMARR);
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /Removed Amarr/);
  await aside.waitForExist({ reverse: true, timeoutMsg: "the panel stayed open" });
  await browser.waitUntil(
    async () => (await browser.execute(() => document.activeElement?.id)) === "map-canvas",
    { timeoutMsg: "focus didn't land on the canvas" },
  );
  await app.shot("removed");

  await (await toast.$("button=Undo")).click();
  await waitForCard(browser, AMARR);
  await (await card(browser, AMARR)).click();
  await (await remove()).waitForDisplayed({ timeoutMsg: "Amarr didn't come back as it was" });
});
