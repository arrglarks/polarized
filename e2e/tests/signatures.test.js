// #43: a probe scan pasted into the selected system adds its signatures; a
// later scan missing one offers to remove it.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, SMALLER_SCAN, paste } from "../lib/scans.js";
import { assert, createMap, searchAndPick, waitForCard, waitForNotice } from "../lib/ui.js";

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

  await (await offer.$("button=Remove")).click();
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123", {
    timeoutMsg: "DEF-456 was never removed",
  });
  await offer.waitForExist({ reverse: true });
  await app.shot("removed");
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
