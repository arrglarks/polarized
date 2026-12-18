// #334: every system search is a combobox. Up and Down move the active
// hit, Enter commits it, and the field clears and keeps focus. Esc closes
// the list, then clears the text.

import { appTest } from "../lib/harness.js";
import { assert, createMap, searchAndPick, waitForCard } from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;

/** The text of the hit the combobox marks active, or null. */
async function activeHit(browser, input) {
  const id = await input.getAttribute("aria-activedescendant");
  return id ? (await browser.$(`[id="${id}"]`)).getText() : null;
}

appTest("a system is pinned from the keyboard", "system-search", async (app, browser) => {
  await createMap(browser, "Keys");
  await searchAndPick(browser, "Add a home", "Jita");
  await waitForCard(browser, JITA);

  const input = await browser.$("input[role='combobox'][aria-label='Pin a system']");
  await input.click();
  await input.setValue("Ama");
  const listbox = await browser.$("[role='listbox'][aria-label='Systems']");
  await listbox.waitForDisplayed();
  await browser.waitUntil(async () => (await listbox.$$("[role='option']")).length > 1, {
    timeoutMsg: "the search never offered more than one system",
  });
  const hits = await Promise.all((await listbox.$$("[role='option']")).map((o) => o.getText()));
  assert.equal(await activeHit(browser, input), hits[0], "the first hit is active");
  assert.ok(!/Pin/.test(hits.join(" ")), "the hits carry no verb");
  const target = hits.findIndex((text) => /\bAmarr\b/.test(text));
  assert.ok(target >= 0, `Amarr is among ${hits}`);

  for (let i = 0; i < target; i++) await browser.keys("ArrowDown");
  assert.match(await activeHit(browser, input), /\bAmarr\b/);
  await app.shot("active-hit");
  await browser.keys("Enter");

  await waitForCard(browser, AMARR);
  assert.equal(await input.getValue(), "", "the field clears");
  assert.ok(await input.isFocused(), "the field keeps focus");

  // Esc closes the list, then clears the text.
  await input.setValue("Jita");
  await listbox.waitForDisplayed();
  await browser.keys("Escape");
  await listbox.waitForDisplayed({ reverse: true });
  assert.equal(await input.getValue(), "Jita");
  await browser.keys("Escape");
  assert.equal(await input.getValue(), "");
  assert.ok(await input.isFocused(), "the field keeps focus");
});
