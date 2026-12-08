// #42: a connection's panel. A hole type gives an estimate, an EOL report
// starts the countdown on the line, and the EOL threshold in Settings
// changes it.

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
  const label = await browser.$(".connection-label");
  await waitForText(browser, label, /^EOL in 19h 5\dm$/);
  await app.shot("hole-type");

  await (await connectionPanel.$("button=EOL")).click();
  await waitForText(browser, status, /^EOL · 3h 59m$/);
  await waitForText(browser, label, /^EOL · 3h 59m$/);
  assert.match(await connectionPanel.getText(), /EOL reported/);
  await app.shot("eol-reported");

  // A 10 minute threshold: a reported EOL now expires 10 minutes after the
  // report, and the countdown shows seconds.
  await (await browser.$("button=Settings")).click();
  const dialog = await browser.$("dialog[open]");
  const [hours, minutes] = await dialog.$$("input[type=number]");
  await hours.clearValue();
  await hours.setValue("0");
  await minutes.clearValue();
  await minutes.setValue("10");
  await (await dialog.$("button=Save")).click();
  await dialog.waitForExist({ reverse: true });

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
  await (await browser.$("aside[aria-label='Connection Jita to J214534']")).waitForDisplayed({
    timeoutMsg: "clicking the countdown didn't open the connection",
  });
});
