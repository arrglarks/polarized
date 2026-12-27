// #607: the J-space system our character is in has a card although nothing
// else puts it on the map, even with no home yet, and it takes a scan.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste } from "../lib/scans.js";
import {
  assert,
  createMap,
  openCharacters,
  waitForCharacterOn,
  waitForNotice,
  waitForSelected,
  waitForText,
} from "../lib/ui.js";

const J214534 = 31000100;
const PILOT = 90000002;
const NAME = "Scan Pilot";
const START_HINT = "p.hint*=Add a home to start the map";

appTest("a scan goes into the J-space system our character logged in to", "occupied-system", async (app, browser) => {
  await createMap(browser, "Occupied");
  await (await browser.$(START_HINT)).waitForDisplayed();
  await app.eve.putCharacter(PILOT, J214534);
  await app.eve.willLogIn(PILOT, NAME);
  const characters = await openCharacters(browser);
  await (await characters.$("button=Log in a character")).click();

  await waitForCharacterOn(browser, J214534, "J214534", NAME);
  await waitForSelected(browser, J214534);
  assert.ok(!(await (await browser.$(START_HINT)).isExisting()), "the card takes the hint's place");
  await paste(browser, FULL_SCAN);

  await waitForNotice(browser, "Scan pasted into J214534: 2 added");
  const panel = await browser.$("aside[aria-label='System J214534']");
  await waitForText(browser, panel, /Signatures \(2\)/);
  await app.shot("scanned");
});
