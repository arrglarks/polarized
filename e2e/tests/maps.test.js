// #39: the app shell. Maps are created, switched and renamed, and come back
// after a restart.

import { appTest } from "../lib/harness.js";
import { assert, createMap, renameActiveMap, switchTo, waitForSwitcher } from "../lib/ui.js";

appTest("maps are created, switched, renamed and survive a restart", "maps", async (app, browser) => {
  const heading = await browser.$("h1=No maps yet");
  await heading.waitForDisplayed();
  await app.shot("empty");

  await createMap(browser, "Home chain");
  await waitForSwitcher(browser, ["Home chain"], "Home chain");
  assert.ok(await (await browser.$("input[placeholder='Add a home']")).isDisplayed());
  await app.shot("first-map");

  await createMap(browser, "Alt chain");
  await waitForSwitcher(browser, ["Alt chain", "Home chain"], "Alt chain");

  await switchTo(browser, "Home chain");
  await waitForSwitcher(browser, ["Alt chain", "Home chain"], "Home chain");

  await renameActiveMap(browser, "Main chain");
  await waitForSwitcher(browser, ["Alt chain", "Main chain"], "Main chain");
  await app.shot("renamed");

  browser = await app.restart();
  await waitForSwitcher(browser, ["Alt chain", "Main chain"], "Main chain");
  await app.shot("after-restart");
});
