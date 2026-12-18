// #43: a probe scan pasted into the selected system adds its signatures; a
// later scan missing one offers to remove it.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, SMALLER_SCAN, paste } from "../lib/scans.js";
import {
  assert,
  createMap,
  hasClass,
  searchAndPick,
  waitForCard,
  waitForNotice,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;

/** The signature IDs the panel lists. */
function listed(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll("section[aria-label=Signatures] li strong")].map((s) =>
      s.textContent.trim(),
    ),
  );
}

appTest("a pasted scan adds signatures and offers to remove missing ones", "signatures", async (app, browser) => {
  await createMap(browser, "Scans");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  const signatures = await browser.$("aside[aria-label='System Jita'] section[aria-label=Signatures]");
  await signatures.waitForDisplayed();

  await paste(browser, FULL_SCAN);
  await waitForNotice(browser, "Scan pasted into Jita: 2 added");
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123,DEF-456", {
    timeoutMsg: "the signatures never showed",
  });
  assert.match(await signatures.getText(), /Signatures \(2\)/);
  assert.match(await signatures.getText(), /Unstable Wormhole/);
  await app.shot("pasted");

  await paste(browser, SMALLER_SCAN);
  await waitForNotice(browser, "1 not in the scan");
  const offer = await signatures.$(".offer");
  await offer.waitForDisplayed();
  assert.match(await offer.getText(), /1 signature wasn't in this scan — remove it\?/);
  assert.match(await offer.getText(), /DEF-456/);
  await app.shot("removal-offer");

  const remove = await offer.$("button=Remove");
  assert.ok(await hasClass(remove, "danger"), "the offer's Remove isn't danger");
  await remove.click();
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123", {
    timeoutMsg: "DEF-456 was never removed",
  });
  await offer.waitForExist({ reverse: true });
  // Nothing it took was claimed: deleted at once, with an undo (#338).
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /Deleted signature DEF-456/);
  await app.shot("removed");
});

// #338: the × on an unclaimed signature deletes it at once with an undo,
// and focus moves to the next row, the previous one, or the heading.
appTest("deleting a signature gets an undo and keeps focus in the list", "signature-delete", async (app, browser) => {
  await createMap(browser, "Deletes");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  const signatures = await browser.$("aside[aria-label='System Jita'] section[aria-label=Signatures]");
  await signatures.waitForDisplayed();
  await paste(browser, FULL_SCAN);
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123,DEF-456", {
    timeoutMsg: "the signatures never showed",
  });

  /** Presses the × on `sig`'s row from the keyboard. */
  async function deleteByKey(sig) {
    const x = await signatures.$(`button[aria-label='Remove ${sig}']`);
    await browser.execute((el) => el.focus(), x);
    await browser.keys("Enter");
  }
  const focused = () =>
    browser.execute(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.tagName);

  await deleteByKey("ABC-123");
  await browser.waitUntil(async () => (await listed(browser)).join() === "DEF-456", {
    timeoutMsg: "ABC-123 was never deleted",
  });
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /Deleted signature ABC-123/);
  await browser.waitUntil(async () => (await focused()) === "Remove DEF-456", {
    timeoutMsg: "focus didn't go to the next row",
  });
  await app.shot("deleted");

  await (await toast.$("button=Undo")).click();
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123,DEF-456", {
    timeoutMsg: "Undo never brought ABC-123 back",
  });
  await toast.waitForExist({ reverse: true });

  // The last row: focus goes to the previous one, then to the heading.
  await deleteByKey("DEF-456");
  await browser.waitUntil(async () => (await focused()) === "Remove ABC-123", {
    timeoutMsg: "focus didn't go to the previous row",
  });
  await deleteByKey("ABC-123");
  await browser.waitUntil(async () => (await focused()) === "H3", {
    timeoutMsg: "focus didn't go to the heading",
  });
  await app.shot("emptied");
});

// #294: a Save that Rust refuses leaves the form open with what was typed,
// so it can be corrected and saved again.
appTest("a refused signature Save keeps the draft", "signature-save-refused", async (app, browser) => {
  await createMap(browser, "Drafts");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  const signatures = await browser.$("aside[aria-label='System Jita'] section[aria-label=Signatures]");
  await signatures.waitForDisplayed();

  await (await signatures.$("button=Add")).click();
  const form = await signatures.$("form");
  await form.waitForDisplayed();
  const sigId = await form.$("input[aria-label='Sig ID']");
  const scanGroup = await form.$("select[aria-label='Scan group']");
  const group = await form.$("select[aria-label='Group']");
  const name = await form.$("input[aria-label='Name']");
  // Right length, wrong shape: the form takes it, Rust doesn't.
  await sigId.setValue("ABCDEFG");
  await scanGroup.selectByVisibleText("Anomaly");
  await group.selectByVisibleText("Combat");
  await name.setValue("Blood Hideaway");
  await (await form.$("button=Save")).click();

  await waitForNotice(browser, "is not a sig ID like ABC-123");
  assert.ok(await form.isDisplayed(), "the refused Save closed the form");
  assert.equal(await sigId.getValue(), "ABCDEFG");
  assert.equal(await scanGroup.getValue(), "Anomaly");
  assert.equal(await group.getValue(), "Combat");
  assert.equal(await name.getValue(), "Blood Hideaway");
  assert.deepEqual(await listed(browser), []);
  await app.shot("refused");

  await sigId.setValue("ABC-123");
  await (await form.$("button=Save")).click();
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123", {
    timeoutMsg: "the corrected signature was never added",
  });
  await form.waitForExist({ reverse: true });
  assert.match(await signatures.getText(), /Combat \(anomaly\)/);
  assert.match(await signatures.getText(), /Blood Hideaway/);
  await app.shot("saved");
});
