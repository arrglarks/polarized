// #325: the System panel's Label and Notes are editable fields. Label
// commits on Enter, Notes when you leave it, and a peer sees each. A peer's
// change while you edit shows as a note with Use theirs.

import { sharedTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  closeMapMenu,
  createMap,
  openJoin,
  openMapMenu,
  waitForNotice,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
  waitUntil,
} from "../lib/ui.js";

const JITA = 30000142;

/** Selects Jita in `browser` and returns its System panel. */
async function selectJita(browser) {
  await waitForSyncedCard(browser, JITA);
  await (await card(browser, JITA)).click();
  const aside = await browser.$("aside[aria-label='System Jita']");
  await aside.waitForDisplayed();
  return aside;
}

/** The editable field labelled `name` (Label, Notes) in `aside`. */
function field(aside, name) {
  return aside.$(`.//label[span[normalize-space(.)="${name}"]]/*[self::input or self::textarea]`);
}

/** Waits for `element`'s value to be `value`. */
async function waitForValue(browser, element, value, timeout = 30000) {
  let last = "";
  await waitUntil(
    browser,
    async () => {
      last = await element.getValue();
      return last === value;
    },
    () => `value never became "${value}"; last: "${last}"`,
    { timeout },
  );
}

sharedTest("Label and Notes edit in place and a peer sees each", "system-fields", async (a, b) => {
  const ba = a.browser;
  const bb = b.browser;

  await createMap(ba, "Fields");
  await addHome(ba, "Jita", JITA);
  const menu = await openMapMenu(ba);
  await (await menu.$("button=Copy invite")).click();
  await waitForNotice(ba, "Invite copied");
  const invite = await a.clipboardText();
  await closeMapMenu(ba);
  const dialog = await openJoin(bb);
  await (await dialog.$("textarea")).setValue(invite);
  await (await dialog.$("button=Join")).click();
  await dialog.waitForExist({ reverse: true });
  await waitForSwitcher(bb, ["Fields"], "Fields");

  const asideA = await selectJita(ba);
  const asideB = await selectJita(bb);
  assert.equal(await asideA.$("button=Save").isExisting(), false, "the panel has no Save");

  // Label commits on Enter, and focus stays in it.
  const labelA = await field(asideA, "Label");
  await labelA.setValue("Staging");
  await ba.keys("Enter");
  assert.equal(await labelA.isFocused(), true, "focus stays in Label after Enter");
  await waitForText(bb, await card(bb, JITA), /Staging/, 30000);
  await waitForValue(bb, await field(asideB, "Label"), "Staging");

  // Notes adds a line on Enter and commits when you leave it.
  const notesA = await field(asideA, "Notes");
  await notesA.click();
  await ba.keys(["Ask", "Enter", "first"]);
  await ba.keys("Tab");
  await waitForValue(bb, await field(asideB, "Notes"), "Ask\nfirst");
  assert.equal(await (await field(asideA, "Label")).getValue(), "Staging", "Notes didn't touch Label");
  await a.shot("committed");

  // Esc in a changed field puts the old value back.
  await labelA.click();
  await ba.keys(["End", "x"]);
  assert.equal(await labelA.getValue(), "Stagingx");
  await ba.keys("Escape");
  assert.equal(await labelA.getValue(), "Staging");

  // B edits Label while A changes it: B keeps its text and sees A's value.
  const labelB = await field(asideB, "Label");
  await labelB.click();
  await bb.keys(["End", " B"]);
  await labelA.setValue("Hold");
  await ba.keys("Enter");
  const note = await asideB.$("p*=A peer changed this to");
  await note.waitForDisplayed({ timeout: 30000, timeoutMsg: "B saw no peer note" });
  assert.equal(await labelB.getValue(), "Staging B");
  await b.shot("peer-note");
  await (await note.$("button=Use theirs")).click();
  assert.equal(await labelB.getValue(), "Hold");
  assert.equal(await labelB.isFocused(), true, "Use theirs keeps focus in the field");
  await note.waitForExist({ reverse: true });
});
