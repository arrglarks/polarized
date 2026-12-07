// #44: a scan copied to the system clipboard (the X display's, owned by
// another process as EVE's would be) is applied to the selected system
// without pressing Ctrl+V.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN } from "../lib/scans.js";
import { assert, createMap, searchAndPick, waitForCard, waitForNotice } from "../lib/ui.js";

const JITA = 30000142;

appTest("a scan copied to the clipboard is applied within a second", "clipboard", async (app, browser) => {
  await createMap(browser, "Clipboard");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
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
