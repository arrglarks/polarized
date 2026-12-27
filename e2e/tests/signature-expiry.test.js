// #116: an unclaimed wormhole signature expires once its hole can no
// longer exist (#104, spec #100 §2). Rust sends when, as `expires_at`, and
// the UI compares it with its clock, so the test moves the webview's clock
// on rather than waiting: the ghost card goes, and the signature's row is
// dimmed and says "expired".

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  createMap,
  fitView,
  openWormhole,
  resetPanelWidth,
  signatureLine,
  signatureRow,
  waitForGhosts,
  waitForNotice,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
/** Longer than any wormhole lives. */
const A_WEEK = 7 * 24 * 60 * 60 * 1000;

/** Moves the webview's clock `ms` on: the UI's clock reads `Date.now`. */
async function advanceClock(browser, ms) {
  await browser.execute((ms) => {
    const now = Date.now.bind(Date);
    Date.now = () => now() + ms;
  }, ms);
}

/** The computed opacity of `row`'s visible line. */
async function opacity(row) {
  return Number((await (await row.$(".line strong")).getCSSProperty("opacity")).value);
}

appTest("a wormhole signature expires: its ghost goes and its row is marked", "signature-expiry", async (app, browser) => {
  await createMap(browser, "Expiry");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();

  await paste(browser, FULL_SCAN);
  await waitForNotice(browser, "Scan pasted into Jita: 2 added");
  await fitView(browser);
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  const row = await signatureRow(browser, "ABC-123");
  assert.doesNotMatch(await row.getText(), /expired/);
  assert.equal(await opacity(row), 1, "the row isn't dimmed");
  await app.shot("fresh");

  await advanceClock(browser, A_WEEK);

  await waitForGhosts(browser, []);
  await waitForText(browser, await row.$(".state"), /^expired$/);
  assert.ok((await opacity(row)) < 1, "the row is dimmed");
  await resetPanelWidth(browser);
  // Its system still fits on the line beside it (#363).
  const line = await signatureLine(browser, "ABC-123");
  assert.ok(line.oneLine, "the expired row wrapped");
  assert.ok(line.nameWidth >= 60, `the system is only ${line.nameWidth}px wide`);
  assert.ok(await (await card(browser, JITA)).isDisplayed(), "Jita stays");
  await app.shot("expired");

  // Its fields aren't dimmed, and it can still be named.
  const opened = await (await openWormhole(browser, "ABC-123")).$("[role=group]");
  assert.equal((await opened.getCSSProperty("opacity")).value, 1, "the fields are dimmed");
  assert.ok(await (await opened.$('input[placeholder="Leads to"]')).isDisplayed());
  await app.shot("expired-opened");
});
