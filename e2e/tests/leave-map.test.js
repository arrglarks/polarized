// #329, #265: the Map menu is a disclosure menu, and Leave map… in it asks a
// follow-up question in its place. Driven from the keyboard. Create and Join
// open from it too, and focus comes back to its toggle.

import { appTest } from "../lib/harness.js";
import { assert, createMap, networkButton, pressesLikeMacWebKit, waitForSwitcher } from "../lib/ui.js";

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

/** Tabs from the open Map menu's toggle to Leave map…. */
async function tabToLeave(browser) {
  for (let i = 0; i < 5; i++) await browser.keys("Tab");
  await waitForFocus(browser, await browser.$("button=Leave map…"), "Leave map…");
}

appTest("the Map menu leaves a map, and cancels, from the keyboard", "leave-map", async (app, browser) => {
  await createMap(browser, "Home chain");
  await createMap(browser, "Spare chain");
  await waitForSwitcher(browser, ["Home chain", "Spare chain"], "Spare chain");

  const mapToggle = await browser.$("button=Map");
  const network = await networkButton(browser);

  // Opening one menu closes any other.
  await network.click();
  assert.equal(await network.getAttribute("aria-expanded"), "true");
  await browser.execute((el) => el.focus(), mapToggle);
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await mapToggle.getAttribute("aria-expanded")) === "true");
  assert.equal(await network.getAttribute("aria-expanded"), "false", "the Network menu closed");
  assert.ok(await focused(browser, mapToggle), "opening keeps focus on the toggle");

  // Tab goes into the menu: the name, the switches for EVE-Scout and for
  // expired connections, Copy invite, then Leave map…, which asks in its place.
  await tabToLeave(browser);
  await browser.keys("Enter");
  const question = await browser.$(".map-panel [role=group]");
  await question.waitForDisplayed();
  assert.match(await question.getText(), /Leave Spare chain\?\s+You'll need a new invite to rejoin\./);
  assert.ok(!(await (await browser.$("button=Leave map…")).isExisting()), "the question replaces Leave map…");
  await waitForFocus(browser, await question.$("button=Cancel"), "Cancel");
  await app.shot("asking");

  // Esc cancels the question only: the menu stays open, and focus goes
  // back to Leave map….
  await browser.keys("Escape");
  await question.waitForExist({ reverse: true });
  assert.equal(await mapToggle.getAttribute("aria-expanded"), "true", "the menu stays open");
  await waitForFocus(browser, await browser.$("button=Leave map…"), "Leave map… after Esc");

  // A second Esc closes the menu and puts focus on its toggle.
  await browser.keys("Escape");
  await browser.waitUntil(async () => (await mapToggle.getAttribute("aria-expanded")) === "false");
  await waitForFocus(browser, mapToggle, "the Map toggle after Esc");

  // Closing the menu cancels a question open in it.
  await browser.keys("Enter");
  await tabToLeave(browser);
  await browser.keys("Enter");
  await (await browser.$(".map-panel [role=group]")).waitForDisplayed();
  await browser.execute((el) => el.focus(), mapToggle);
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await mapToggle.getAttribute("aria-expanded")) === "false");
  await browser.keys("Enter");
  await (await browser.$("button=Leave map…")).waitForDisplayed();
  assert.ok(!(await (await browser.$(".map-panel [role=group]")).isExisting()), "no question survived");

  // Leave from the keyboard: Tab to the verb past Cancel.
  await tabToLeave(browser);
  await browser.keys("Enter");
  await waitForFocus(browser, await (await browser.$(".map-panel [role=group]")).$("button=Cancel"), "Cancel");
  await browser.keys("Tab");
  await browser.keys("Enter");
  await waitForSwitcher(browser, ["Home chain"], "Home chain");
  await waitForFocus(browser, mapToggle, "the Map toggle after leaving");
  assert.equal(await mapToggle.getAttribute("aria-expanded"), "false");
  await app.shot("left");
});

appTest("leaving by mouse puts focus on the Map toggle", "leave-map-mouse", async (app, browser) => {
  await createMap(browser, "Home chain");
  await createMap(browser, "Spare chain");
  await waitForSwitcher(browser, ["Home chain", "Spare chain"], "Spare chain");

  await pressesLikeMacWebKit(browser);
  // Real mouse presses: WebKit leaves focus on body after each, so the
  // focus fallback has to count the press as focus in the question.
  const mapToggle = await browser.$("button=Map");
  await mapToggle.click();
  await (await browser.$("button=Leave map…")).click();
  const question = await browser.$(".map-panel [role=group]");
  await question.waitForDisplayed();
  await (await question.$("button=Leave map")).click();
  await waitForSwitcher(browser, ["Home chain"], "Home chain");
  await waitForFocus(browser, mapToggle, "the Map toggle after leaving by mouse");
});

appTest("Create and Join open from the Map menu, and focus goes back to its toggle", "map-menu-dialogs", async (app, browser) => {
  await createMap(browser, "Home chain");
  await waitForSwitcher(browser, ["Home chain"], "Home chain");
  await pressesLikeMacWebKit(browser);
  const mapToggle = await browser.$("button=Map");
  for (const label of ["Create a map…", "Join a map…"]) {
    await mapToggle.click();
    await (await browser.$(`button=${label}`)).click();
    const dialog = await browser.$("dialog[open]");
    await dialog.waitForDisplayed();
    assert.equal(await mapToggle.getAttribute("aria-expanded"), "false", `${label} left the menu open`);
    await (await dialog.$("button=Cancel")).click();
    await dialog.waitForExist({ reverse: true });
    await waitForFocus(browser, mapToggle, `the Map toggle after cancelling ${label}`);
  }

  // A map created from the menu puts focus there too.
  await createMap(browser, "Spare chain");
  await waitForSwitcher(browser, ["Home chain", "Spare chain"], "Spare chain");
  await waitForFocus(browser, mapToggle, "the Map toggle after creating a map");

  // A name that can't be saved keeps the menu open, and no dialog over it.
  await mapToggle.click();
  const name = await browser.$(`.//label[span[normalize-space(.)="Map name"]]/input`);
  await name.click();
  await browser.keys("End");
  for (let i = 0; i < "Spare chain".length; i++) await browser.keys("Backspace");
  await (await browser.$("button=Create a map…")).click();
  await (await browser.$(".map-panel [role=alert]")).waitForDisplayed();
  assert.equal(await (await browser.$("dialog[open]")).isExisting(), false, "a dialog opened over the error");
  assert.equal(await mapToggle.getAttribute("aria-expanded"), "true");
});
