// #335: the System panel's Make home / Remove home and Pin / Unpin are
// plain toggles labelled with what pressing will do, and focus stays on
// them across the change. An Unpin that takes the system off the view gets
// the undo toast; the panel closes and focus goes to the canvas.

import { appTest } from "../lib/harness.js";
import {
  assert,
  card,
  createMap,
  searchAndPick,
  waitForCard,
  waitForCardGone,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;

/** Presses `button` from the keyboard, as a mouse click on WebKit doesn't focus it. */
async function press(browser, button) {
  await browser.execute((el) => el.focus(), button);
  await browser.keys("Enter");
}

/** The text of the focused element. */
function focusedText(browser) {
  return browser.execute(() => document.activeElement?.textContent?.trim());
}

appTest("home and pin toggles keep focus, and Unpin can be undone", "pin-toggles", async (app, browser) => {
  await createMap(browser, "Toggles");
  await searchAndPick(browser, "Add a home", "Jita");
  await waitForCard(browser, JITA);
  await searchAndPick(browser, "Pin a system", "Amarr");
  await (await waitForCard(browser, AMARR)).click();
  const aside = await browser.$("aside[aria-label='System Amarr']");
  await aside.waitForDisplayed();

  // Make home -> Remove home, focus staying on the button.
  await press(browser, await aside.$("button=Make home"));
  await (await aside.$("button=Remove home")).waitForExist();
  assert.equal(await focusedText(browser), "Remove home", "focus stayed on the toggle");
  await press(browser, await aside.$("button=Remove home"));
  await (await aside.$("button=Make home")).waitForExist();
  assert.equal(await focusedText(browser), "Make home");
  await app.shot("toggled-home");

  // Unpin takes Amarr off the view: toast, panel closed, focus on the canvas.
  await press(browser, await aside.$("button=Unpin"));
  await waitForCardGone(browser, AMARR);
  const toast = await browser.$(".toast");
  await toast.waitForDisplayed();
  await waitForText(browser, toast, /Unpinned Amarr/);
  await aside.waitForExist({ reverse: true, timeoutMsg: "the panel stayed open" });
  await browser.waitUntil(
    async () => (await browser.execute(() => document.activeElement?.id)) === "map-canvas",
    { timeoutMsg: "focus didn't land on the canvas after the Unpin" },
  );
  await app.shot("unpinned");

  // Undo pins it back.
  await (await toast.$("button=Undo")).click();
  await toast.waitForExist({ reverse: true });
  await waitForCard(browser, AMARR);
  await (await card(browser, AMARR)).click();
  const reopened = await browser.$("aside[aria-label='System Amarr']");
  await reopened.waitForDisplayed();
  await (await reopened.$("button=Unpin")).waitForExist({ timeoutMsg: "Amarr isn't pinned again" });
  await app.shot("undone");
});
