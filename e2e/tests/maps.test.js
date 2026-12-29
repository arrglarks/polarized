// #39: the app shell. Maps are created, switched and renamed, and come back
// after a restart.

import { appTest } from "../lib/harness.js";
import {
  assert,
  createMap,
  renameActiveMap,
  switchTo,
  waitForNotice,
  waitForSwitchSaved,
  waitForSwitcher,
} from "../lib/ui.js";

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

  await waitForSwitchSaved(app);
  browser = await app.restart();
  await waitForSwitcher(browser, ["Alt chain", "Main chain"], "Main chain");
  await app.shot("after-restart");
});

// #638: rule 9 of ADR 0016.
appTest("a refused switch puts the map switcher back on the active map", "maps-refused", async (app, browser) => {
  await createMap(browser, "Home chain");
  await createMap(browser, "Alt chain");
  await waitForSwitcher(browser, ["Alt chain", "Home chain"], "Alt chain");

  // The switcher offers a map that is gone, as it does while one is being
  // left: Rust refuses it.
  await browser.execute(() => {
    const gone = document.createElement("option");
    gone.value = "00000000000000000000000000000000";
    gone.textContent = "Gone";
    document.querySelector("header select").append(gone);
  });
  await switchTo(browser, "Gone");
  await waitForNotice(browser, "00000000000000000000000000000000");
  await waitForSwitcher(browser, ["Alt chain", "Home chain", "Gone"], "Alt chain");
  await app.shot("refused");
});
