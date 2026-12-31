// #582: a system left with no connections, neither a home nor pinned, has
// Remove system in its panel. It runs at once, with the undo toast. Such a
// system only shows while an online character is in it (#745), which keeps
// the card after the removal.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste } from "../lib/scans.js";
import {
  addHome,
  assert,
  createMap,
  openCharacters,
  waitForCard,
  waitForCharacterOn,
  waitForScanPasted,
  waitForSelected,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const J214534 = 31000100;
const PILOT = 90000002;
const NAME = "Scan Pilot";

appTest("a system left alone can be removed, and undone", "remove-system", async (app, browser) => {
  await createMap(browser, "Leftovers");
  await addHome(browser, "Jita", JITA);
  await app.eve.putCharacter(PILOT, J214534);
  await app.eve.willLogIn(PILOT, NAME);
  const characters = await openCharacters(browser);
  await (await characters.$("button=Log in a character")).click();
  await waitForCharacterOn(browser, J214534, "J214534", NAME);
  await waitForSelected(browser, J214534);
  const aside = await browser.$("aside[aria-label='System J214534']");
  await aside.waitForDisplayed();
  const remove = () => aside.$("button=Remove system");
  assert.equal(await (await remove()).isExisting(), false, "offered before the map has it");

  // The scan puts it on the map.
  await paste(browser, FULL_SCAN);
  await waitForScanPasted(browser, "J214534", "2 added");
  await waitForText(browser, aside, /Signatures \(2\)/);
  await (await remove()).waitForDisplayed({ timeoutMsg: "J214534 can't be removed" });
  assert.ok((await (await remove()).getAttribute("class")).includes("danger"));
  await app.shot("offered");

  await browser.execute((el) => el.focus(), await remove());
  await browser.keys("Enter");
  await (await remove()).waitForExist({ reverse: true, timeoutMsg: "J214534 stayed on the map" });
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /Removed J214534/);
  await waitForCard(browser, J214534);
  await app.shot("removed");

  await (await toast.$("button=Undo")).click();
  await (await remove()).waitForDisplayed({ timeoutMsg: "J214534 didn't come back as it was" });
  await waitForText(browser, aside, /Signatures \(2\)/);
});
