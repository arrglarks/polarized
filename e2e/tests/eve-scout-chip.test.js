// #283: the header's EVE-Scout chip opens eve-scout.com in the system's
// default browser, and the app's window stays where it is.

import { appTest } from "../lib/harness.js";
import { assert, createMap, waitForSwitcher } from "../lib/ui.js";

appTest("the EVE-Scout chip opens eve-scout.com in the default browser", "eve-scout-chip", async (app, browser) => {
  // The header, and the chip in it, are there once there's a map.
  await createMap(browser, "Home chain");
  await waitForSwitcher(browser, ["Home chain"], "Home chain");
  const before = await browser.getUrl();
  const chip = await browser.$("header .chip[data-kind]");
  await chip.waitForDisplayed();
  await chip.click();

  await browser
    .waitUntil(() => app.openedInBrowser().length > 0, { timeout: 5000 })
    .catch(() => {});
  assert.deepEqual(app.openedInBrowser(), ["https://eve-scout.com/#/"]);
  assert.equal(await browser.getUrl(), before, "the window navigated away");
  assert.equal((await browser.getWindowHandles()).length, 1, "a new window opened");
  assert.ok(await (await browser.$(".shell main")).isDisplayed());
});
