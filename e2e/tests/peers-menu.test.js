// #329: the Peers menu is a disclosure menu, and Leave map… asks a
// follow-up question in its place. Driven from the keyboard.

import { appTest } from "../lib/harness.js";
import { assert, createMap, pressesLikeMacWebKit, waitForSwitcher } from "../lib/ui.js";

/** Whether `element` has focus. */
async function focused(browser, element) {
  return browser.execute((el) => el === document.activeElement, element);
}

async function waitForFocus(browser, element, what) {
  await browser.waitUntil(() => focused(browser, element), {
    timeout: 5000,
    timeoutMsg: `focus never went to ${what}`,
  });
}

appTest("the Peers menu leaves a map, and cancels, from the keyboard", "peers-menu", async (app, browser) => {
  await createMap(browser, "Home chain");
  await createMap(browser, "Spare chain");
  await waitForSwitcher(browser, ["Home chain", "Spare chain"], "Spare chain");

  const peers = await browser.$("//button[contains(normalize-space(.), 'Peers:')]");
  const mapToggle = await browser.$("button=Map");

  // Opening one menu closes any other.
  await mapToggle.click();
  assert.equal(await mapToggle.getAttribute("aria-expanded"), "true");
  await browser.execute((el) => el.focus(), peers);
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await peers.getAttribute("aria-expanded")) === "true");
  assert.equal(await mapToggle.getAttribute("aria-expanded"), "false", "the Map menu closed");
  assert.ok(await focused(browser, peers), "opening keeps focus on the toggle");

  // Tab goes into the menu, to Leave map…, which asks in its place.
  await browser.keys("Tab");
  const leave = await browser.$("button=Leave map…");
  await waitForFocus(browser, leave, "Leave map…");
  await browser.keys("Enter");
  const question = await browser.$(".peers-panel [role=group]");
  await question.waitForDisplayed();
  assert.match(await question.getText(), /Leave Spare chain\?\s+You'll need a new invite to rejoin\./);
  assert.ok(!(await leave.isExisting()), "the question replaces Leave map…");
  await waitForFocus(browser, await question.$("button=Cancel"), "Cancel");
  await app.shot("asking");

  // Esc cancels the question only: the menu stays open, and focus goes
  // back to Leave map….
  await browser.keys("Escape");
  await question.waitForExist({ reverse: true });
  assert.equal(await peers.getAttribute("aria-expanded"), "true", "the menu stays open");
  await waitForFocus(browser, await browser.$("button=Leave map…"), "Leave map… after Esc");

  // A second Esc closes the menu and puts focus on its toggle.
  await browser.keys("Escape");
  await browser.waitUntil(async () => (await peers.getAttribute("aria-expanded")) === "false");
  await waitForFocus(browser, peers, "the Peers toggle after Esc");

  // Closing the menu cancels a question open in it.
  await browser.keys("Enter");
  await browser.keys("Tab");
  await browser.keys("Enter");
  await (await browser.$(".peers-panel [role=group]")).waitForDisplayed();
  await browser.execute((el) => el.focus(), peers);
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await peers.getAttribute("aria-expanded")) === "false");
  await browser.keys("Enter");
  await (await browser.$("button=Leave map…")).waitForDisplayed();
  assert.ok(!(await (await browser.$(".peers-panel [role=group]")).isExisting()), "no question survived");

  // Leave from the keyboard: Tab to the verb past Cancel.
  await browser.keys("Tab");
  await browser.keys("Enter");
  await waitForFocus(browser, await (await browser.$(".peers-panel [role=group]")).$("button=Cancel"), "Cancel");
  await browser.keys("Tab");
  await browser.keys("Enter");
  await waitForSwitcher(browser, ["Home chain"], "Home chain");
  await waitForFocus(browser, peers, "the Peers toggle after leaving");
  assert.equal(await peers.getAttribute("aria-expanded"), "false");
  await app.shot("left");
});

appTest("leaving by mouse puts focus on the Peers toggle", "peers-menu-mouse", async (app, browser) => {
  await createMap(browser, "Home chain");
  await createMap(browser, "Spare chain");
  await waitForSwitcher(browser, ["Home chain", "Spare chain"], "Spare chain");

  await pressesLikeMacWebKit(browser);
  // Real mouse presses: WebKit leaves focus on body after each, so the
  // focus fallback has to count the press as focus in the question.
  const peers = await browser.$("//button[contains(normalize-space(.), 'Peers:')]");
  await peers.click();
  await (await browser.$("button=Leave map…")).click();
  const question = await browser.$(".peers-panel [role=group]");
  await question.waitForDisplayed();
  await (await question.$("button=Leave map")).click();
  await waitForSwitcher(browser, ["Home chain"], "Home chain");
  await waitForFocus(browser, peers, "the Peers toggle after leaving by mouse");
});
