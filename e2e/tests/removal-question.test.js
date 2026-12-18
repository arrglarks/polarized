// #337: the cascade removal question replaces the control that started it.
// Cancel has focus and Esc cancels it from inside; the verb confirms the
// chosen alternative in one call; with no home reached, Keep chips choose
// the end; afterwards focus never lands on the undo toast.

import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  fitView,
  createMap,
  panel,
  pressesLikeMacWebKit,
  searchAndPick,
  waitForCard,
  waitForCardGone,
  waitForConnection,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const J164417 = 31000355;
const AMARR = 30002187;
const DODIXIE = 30002659;

/** The focused element's text, label or tag, to say where focus is. */
function focused(browser) {
  return browser.execute(() => {
    const el = document.activeElement;
    return {
      text: el?.textContent?.trim() ?? "",
      inToast: !!el?.closest(".toast"),
      onBody: el === document.body || el === null,
    };
  });
}

/** Opens the Connection panel of `a`–`b` and returns it. */
async function openConnection(browser, a, b, label) {
  await clickConnection(browser, a, b);
  const aside = await browser.$(`aside[aria-label='Connection ${label}']`);
  await aside.waitForDisplayed();
  return aside;
}

appTest("the removal question asks in the control's place", "removal-question", async (app, browser) => {
  await createMap(browser, "Removals");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await searchAndPick(browser, "Connect to a system", "J164417", await panel(browser));
  await waitForCard(browser, J164417);
  await fitView(browser);

  let aside = await openConnection(browser, JITA, J164417, "Jita to J164417");
  const start = await aside.$("button=Remove…");
  assert.ok((await start.getAttribute("class")).includes("danger"), "Remove… isn't danger");
  await browser.execute((el) => el.focus(), start);
  await browser.keys("Enter");

  // It replaces Remove…, asks with its verb and has Cancel focused.
  const question = await aside.$(".ask[role=group]");
  await question.waitForDisplayed({ timeoutMsg: "Remove… opened no question" });
  await waitForText(browser, question, /Remove 1 system\?/);
  assert.match(await question.getText(), /Removing Jita ↔ J164417 hides 1 system and 1 connection/);
  assert.equal(await aside.$("button=Remove…").isExisting(), false, "Remove… still shows");
  assert.equal((await focused(browser)).text, "Cancel");
  await app.shot("question");

  // Esc inside it cancels; focus goes back to Remove….
  await browser.keys("Escape");
  await question.waitForExist({ reverse: true });
  await browser.waitUntil(async () => (await focused(browser)).text === "Remove…", {
    timeoutMsg: "focus didn't go back to Remove…",
  });
  assert.ok(await aside.isDisplayed(), "Esc closed the panel too");

  // Confirming removes it; focus lands in the System panel, never the toast.
  await (await aside.$("button=Remove…")).click();
  const again = await aside.$(".ask[role=group]");
  await again.waitForDisplayed();
  // From the keyboard: a WebKit pointer press leaves focus on body, so
  // nothing moves it then.
  await browser.keys("Tab");
  await browser.waitUntil(async () => (await focused(browser)).text === "Remove", {
    timeoutMsg: "Tab from Cancel didn't reach Remove",
  });
  await browser.keys("Enter");
  await waitForCardGone(browser, J164417);
  await waitForConnection(browser, JITA, J164417, { gone: true });
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /Removed 1 system/);
  // The panel it was in is gone: focus goes to the System panel's heading.
  await browser
    .waitUntil(async () => (await focused(browser)).text === "Jita", { timeout: 5000 })
    .catch(() => {});
  assert.deepEqual(
    await focused(browser),
    { text: "Jita", inToast: false, onBody: false },
    "focus didn't go to the System panel's heading",
  );
  await app.shot("removed");

  // With no home reached, Keep chips choose the end. By mouse, as on a Mac.
  await searchAndPick(browser, "Pin a system", "Amarr");
  await (await waitForCard(browser, AMARR)).click();
  await searchAndPick(browser, "Connect to a system", "Dodixie", await panel(browser));
  await waitForCard(browser, DODIXIE);
  await fitView(browser);
  aside = await openConnection(browser, AMARR, DODIXIE, "Amarr to Dodixie");
  await pressesLikeMacWebKit(browser);
  await (await aside.$("button=Remove…")).click();
  const keep = await aside.$(".ask[role=group]");
  await keep.waitForDisplayed();
  const verb = await keep.$("button=Remove");
  assert.equal(await verb.isEnabled(), false, "Remove works before an end is kept");
  const chip = await keep.$("button=Keep Amarr");
  await chip.click();
  await browser.waitUntil(async () => (await chip.getAttribute("aria-checked")) === "true", {
    timeoutMsg: "the chip never showed as chosen",
  });
  await waitForText(browser, keep, /Remove 1 system\?/);
  await app.shot("keep-chosen");
  // A mouse press on the verb leaves focus on body in WebKit; the
  // removal still moves it on, to the System panel's heading.
  await verb.click();
  await waitForCardGone(browser, DODIXIE);
  await waitForCard(browser, AMARR);
  await browser
    .waitUntil(async () => (await focused(browser)).text === "Amarr", { timeout: 5000 })
    .catch(() => {});
  assert.deepEqual(
    await focused(browser),
    { text: "Amarr", inToast: false, onBody: false },
    "after a mouse press on the verb, focus didn't go to the System panel's heading",
  );
});
