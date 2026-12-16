// #44: a scan copied to the system clipboard (the X display's, owned by
// another process as EVE's would be) is applied to the selected system
// without pressing Ctrl+V, while one of our characters is in it (#272).

import { appTest } from "../lib/harness.js";
import { FULL_SCAN } from "../lib/scans.js";
import {
  assert,
  createMap,
  openCharacters,
  searchAndPick,
  waitForCard,
  waitForNotice,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const PILOT = 90000003;
const NAME = "Scan Pilot";

appTest("a scan copied to the clipboard is applied within a second", "clipboard", async (app, browser) => {
  await createMap(browser, "Clipboard");
  await searchAndPick(browser, "Add a home", "Jita");
  // A copied scan is only taken into a system one of our characters is in.
  await app.eve.putCharacter(PILOT, JITA);
  await app.eve.willLogIn(PILOT, NAME);
  const panel = await openCharacters(browser);
  await (await panel.$("button=Log in a character")).click();
  await waitForText(browser, panel, new RegExp(`${NAME}\\s+Logged in`));
  await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();
  const jita = await waitForCard(browser, JITA);
  await waitForText(browser, await jita.$(".characters"), new RegExp(`^${NAME}`), 20000);
  await jita.click();
  const signatures = await browser.$("aside[aria-label='System Jita'] section[aria-label=Signatures]");
  await signatures.waitForDisplayed();
  // The app reads the clipboard every 400 ms; let it see the empty one
  // first, as text already there at start counts as old.
  await browser.pause(1000);

  const copied = Date.now();
  await app.setClipboard(FULL_SCAN);
  await browser.waitUntil(async () => /Signatures \(2\)/.test(await signatures.getText()), {
    timeout: 5000,
    interval: 50,
    timeoutMsg: "the copied scan was never applied",
  });
  const took = Date.now() - copied;
  await waitForNotice(browser, "Scan pasted into Jita: 2 added");
  await app.shot("applied-from-clipboard");
  assert.ok(took <= 1500, `applied after ${took} ms`);
});
