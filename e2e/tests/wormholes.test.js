// #42: a connection's panel. A hole type gives an estimate, an EOL report
// starts the countdown on the line, and the EOL threshold in Settings
// changes it. The line shows "EOL in" only once EOL is within the
// threshold (#93); the panel always does.

import { appTest } from "../lib/harness.js";
import {
  assert,
  clickConnection,
  clickMiddleOf,
  createMap,
  fitView,
  panel,
  searchAndPick,
  waitForCard,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const J214534 = 31000100;

appTest("hole type, EOL report and threshold drive the countdown", "wormholes", async (app, browser) => {
  await createMap(browser, "Holes");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
  await waitForCard(browser, J214534);
  await fitView(browser);

  await clickConnection(browser, JITA, J214534);
  const connectionPanel = await browser.$("aside[aria-label='Connection Jita to J214534']");
  await connectionPanel.waitForDisplayed();
  const status = await connectionPanel.$("[role=status]");
  assert.match(await status.getText(), /No estimate/);

  // The wormhole in J214534 leading to Jita: a B274 lives 24 h.
  const end = await connectionPanel.$("//form[h3[normalize-space(.)='In J214534']]");
  await (await end.$("input[placeholder='K162']")).setValue("B274");
  await (await end.$("button=Save")).click();
  await waitForText(browser, status, /^EOL in 19h 5\dm$/);
  // EOL is ~20 h off, beyond the default 4 h threshold: no label on the line.
  assert.equal(await (await browser.$(".connection-label")).isExisting(), false);
  await app.shot("hole-type");

  // A 13 h threshold brings EOL to ~11 h off, within it: the line's
  // countdown appears without a reload.
  await setEolThreshold(browser, 13, 0);
  await waitForText(browser, status, /^EOL in 10h 5\dm$/);
  const label = await browser.$(".connection-label");
  await label.waitForExist({ timeoutMsg: "the line's countdown didn't appear" });
  await waitForText(browser, label, /^EOL in 10h 5\dm$/);
  await app.shot("threshold-13-hours");

  await (await connectionPanel.$("button=EOL")).click();
  await waitForText(browser, status, /^EOL · 12h 59m$/);
  await waitForText(browser, label, /^EOL · 12h 59m$/);
  assert.match(await connectionPanel.getText(), /EOL reported/);
  await app.shot("eol-reported");

  // A 10 minute threshold: a reported EOL now expires 10 minutes after the
  // report, and the countdown shows seconds.
  await setEolThreshold(browser, 0, 10);

  const first = await waitForText(browser, label, /^EOL · 9m \d\ds$/);
  await browser.waitUntil(async () => (await label.getText()) !== first, {
    timeout: 3000,
    timeoutMsg: "the countdown didn't tick",
  });
  assert.match(await label.getText(), /^EOL · 9m \d\ds$/);
  await app.shot("threshold-10-minutes");

  // The countdown sits on the middle of the line, where it gets clicked:
  // that opens the connection too.
  await (await connectionPanel.$("button[aria-label=Close]")).click();
  await connectionPanel.waitForExist({ reverse: true });
  await clickMiddleOf(browser, label);
  const reopened = await browser.$("aside[aria-label='Connection Jita to J214534']");
  await reopened.waitForDisplayed({
    timeoutMsg: "clicking the countdown didn't open the connection",
  });

  // Clearing the report (#113) puts the estimate back on the hole type:
  // EOL ~23h 50m off, beyond the threshold, so the line's countdown goes.
  await (await reopened.$("button=Clear EOL")).click();
  await waitForText(browser, await reopened.$("[role=status]"), /^EOL in 23h \d\dm$/);
  assert.doesNotMatch(await reopened.getText(), /EOL reported/);
  assert.equal(await (await reopened.$("button=Clear EOL")).isExisting(), false);
  await label.waitForExist({ reverse: true, timeoutMsg: "the line's countdown stayed" });
  await app.shot("eol-cleared");
});

/** Sets the EOL threshold in the Settings dialog. */
async function setEolThreshold(browser, h, m) {
  await (await browser.$("button=Settings")).click();
  const dialog = await browser.$("dialog[open]");
  const [hours, minutes] = await dialog.$$("input[type=number]");
  await hours.clearValue();
  await hours.setValue(String(h));
  await minutes.clearValue();
  await minutes.setValue(String(m));
  await (await dialog.$("button=Save")).click();
  await dialog.waitForExist({ reverse: true });
}
