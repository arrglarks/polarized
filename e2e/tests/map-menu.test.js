// #330: the Map menu. The map name edits in place and closing the menu
// commits it; a failed commit keeps the menu open with the error; a peer's
// rename while you edit shows as a note. Switching EVE-Scout off asks first,
// and focus goes back to the checkbox either way.

import { sharedTest } from "../lib/harness.js";
import {
  assert,
  closeMapMenu,
  createMap,
  mapMenuToggle,
  openJoin,
  openMapName,
  openMapMenu,
  renameActiveMap,
  waitForNotice,
  waitForSwitcher,
} from "../lib/ui.js";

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

async function waitForExpanded(browser, expanded) {
  const toggle = await mapMenuToggle(browser);
  await browser.waitUntil(async () => (await toggle.getAttribute("aria-expanded")) === String(expanded), {
    timeoutMsg: `the Map menu never became ${expanded ? "open" : "closed"}`,
  });
}

/** The Map menu's EVE-Scout checkbox. */
function eveScoutBox(browser) {
  return browser.$(`.//label[contains(normalize-space(.), "Import EVE-Scout connections")]/input`);
}

sharedTest("the Map menu renames in place and asks before switching EVE-Scout off", "map-menu", async (a, b) => {
  const ba = a.browser;
  const bb = b.browser;

  await createMap(ba, "Home chain");
  const menu = await openMapMenu(ba);
  await (await menu.$("button=Copy invite")).click();
  await waitForNotice(ba, "Invite copied");
  const invite = await a.clipboardText();
  await closeMapMenu(ba);
  const dialog = await openJoin(bb);
  await (await dialog.$("textarea")).setValue(invite);
  await (await dialog.$("button=Join")).click();
  await dialog.waitForExist({ reverse: true });
  await waitForSwitcher(bb, ["Home chain"], "Home chain");

  // Renaming: closing the menu commits the field, and the peer sees it.
  await renameActiveMap(ba, "Main chain");
  await waitForSwitcher(ba, ["Main chain"], "Main chain");
  await waitForSwitcher(bb, ["Main chain"], "Main chain");

  // B edits the name while A renames: B keeps its text and sees A's name.
  const nameB = await openMapName(bb);
  await nameB.waitForEnabled({ timeout: 30000 });
  await nameB.click();
  await bb.keys(["End", " B"]);
  await renameActiveMap(ba, "Ops chain");
  const note = await bb.$("p*=A peer changed this to");
  await note.waitForDisplayed({ timeout: 30000, timeoutMsg: "B saw no peer note" });
  assert.match(await note.getText(), /“Ops chain”/);
  assert.equal(await nameB.getValue(), "Main chain B");
  await b.shot("peer-note");
  // Esc in the changed field takes the latest name; a second Esc closes the menu.
  await bb.keys("Escape");
  assert.equal(await nameB.getValue(), "Ops chain");
  await bb.keys("Escape");
  await waitForExpanded(bb, false);

  // A failed commit on closing keeps the menu open with the error.
  const nameA = await openMapName(ba);
  // Typed away key by key: WebKit's clearValue fires no input event.
  await nameA.click();
  await ba.keys("End");
  for (let i = 0; i < "Ops chain".length; i++) await ba.keys("Backspace");
  assert.equal(await nameA.getValue(), "");
  await (await mapMenuToggle(ba)).click();
  const error = await ba.$(`//p[@role="alert" and normalize-space(.)="The name can't be empty."]`);
  await error.waitForDisplayed({ timeoutMsg: "the failed commit showed no error" });
  await waitForExpanded(ba, true);
  assert.equal(await nameA.getValue(), "", "what you typed stays");
  await a.shot("failed-commit");
  await nameA.click();
  await ba.keys("Escape");
  assert.equal(await nameA.getValue(), "Ops chain");
  await (await mapMenuToggle(ba)).click();
  await waitForExpanded(ba, false);
  await waitForSwitcher(ba, ["Ops chain"], "Ops chain");

  // Switching EVE-Scout off asks first; Cancel leaves it on.
  await openMapName(ba);
  let box = await eveScoutBox(ba);
  assert.equal(await box.isSelected(), true);
  await ba.execute((el) => el.focus(), box);
  await ba.keys(" ");
  const question = await ba.$(".map-panel [role=group]");
  await question.waitForDisplayed();
  assert.match(
    await question.getText(),
    /Switch off EVE-Scout for everyone\?\s+Every imported connection leaves the map for all members\./,
  );
  await waitForFocus(ba, await question.$("button=Cancel"), "Cancel");
  await a.shot("asking");
  await ba.keys("Enter");
  await question.waitForExist({ reverse: true });
  box = await eveScoutBox(ba);
  assert.equal(await box.isSelected(), true, "Cancel leaves it on");
  await waitForFocus(ba, box, "the checkbox after Cancel");

  // Switch off for everyone: off for both, focus back on the checkbox.
  await ba.keys(" ");
  await question.waitForDisplayed();
  await (await question.$("button=Switch off for everyone")).click();
  await question.waitForExist({ reverse: true });
  box = await eveScoutBox(ba);
  await ba.waitUntil(async () => !(await box.isSelected()), { timeoutMsg: "the checkbox stayed on" });
  await waitForFocus(ba, box, "the checkbox after switching off");
  await openMapName(bb);
  const boxB = await eveScoutBox(bb);
  await bb.waitUntil(async () => !(await boxB.isSelected()), {
    timeout: 30000,
    timeoutMsg: "B's checkbox stayed on",
  });

  // Switching it on applies at once, with no question.
  await ba.keys(" ");
  await ba.waitUntil(async () => await box.isSelected(), { timeoutMsg: "the checkbox didn't come on" });
  assert.equal(await question.isExisting(), false, "switching on asked");
});
