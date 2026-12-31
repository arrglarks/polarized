// #754 (spec #745): Remove takes a connection at once. The toast undoes it and
// says how many systems it hid, and focus never lands on the toast.

import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  createMap,
  fitView,
  focusOn,
  panel,
  pressesLikeMacWebKit,
  searchAndPick,
  waitForCard,
  waitForCardGone,
  waitForConnection,
  waitForFocus,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const J164417 = 31000355;
const J214534 = 31000100;
const AMARR = 30002187;
const DODIXIE = 30002659;

/** Selects `system` and connects it to `name` from its panel. */
async function connect(browser, system, name, to) {
  await (await card(browser, system)).click();
  await searchAndPick(browser, "Connect to a system", name, await panel(browser));
  await waitForCard(browser, to);
  await fitView(browser);
}

/** Opens the Connection panel of `a`–`b` and returns its Remove. */
async function openRemove(browser, a, b, label) {
  await clickConnection(browser, a, b);
  const aside = await browser.$(`aside[aria-label='Connection ${label}']`);
  await aside.waitForDisplayed();
  return aside.$("button=Remove");
}

appTest("Remove takes a connection at once and says how many systems it hid", "removal", async (app, browser) => {
  await createMap(browser, "Removals");
  await addHome(browser, "Jita", JITA);
  await connect(browser, JITA, "J164417", J164417);
  await connect(browser, J164417, "J214534", J214534);
  const toast = await browser.$(".toast");

  // From the keyboard. The connection's panel goes with it, and focus moves
  // to the heading of the System panel in its place.
  const remove = await openRemove(browser, JITA, J164417, "Jita to J164417");
  assert.ok((await remove.getAttribute("class")).includes("danger"), "Remove isn't danger");
  await focusOn(browser, remove);
  await browser.keys("Enter");
  await waitForConnection(browser, JITA, J164417, { gone: true });
  await waitForCardGone(browser, J164417);
  await waitForCardGone(browser, J214534);
  await waitForText(browser, toast, /^Removed the connection\. 2 systems are now hidden\./);
  await waitForFocus(browser, "Jita");
  await app.shot("removed");

  // Undo brings the connection back, and the systems behind it.
  await browser.keys(["Control", "z"]);
  await waitForConnection(browser, JITA, J164417);
  await waitForCard(browser, J214534);
  await toast.waitForExist({ reverse: true });

  // Far from any home, and by mouse as on a Mac, where a press leaves focus
  // on body: the pinned end still shows.
  await searchAndPick(browser, "Pin a system", "Amarr");
  await waitForCard(browser, AMARR);
  await connect(browser, AMARR, "Dodixie", DODIXIE);
  const byMouse = await openRemove(browser, AMARR, DODIXIE, "Amarr to Dodixie");
  await pressesLikeMacWebKit(browser);
  await byMouse.click();
  await waitForCardGone(browser, DODIXIE);
  await waitForCard(browser, AMARR);
  await waitForText(browser, toast, /^Removed the connection\. 1 system is now hidden\./);
  await waitForFocus(browser, "Amarr");
});
