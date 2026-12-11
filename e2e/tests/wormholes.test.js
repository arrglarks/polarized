// #42: a connection's panel. A hole type gives an estimate, an EOL report
// starts the countdown on the line, and the first seen moves it. End of life
// starts a fixed 4 h before expiry (#140). The line shows "EOL in" only once
// EOL is within 4 h (#93); the panel always does. EOL 4h shows in yellow,
// EOL 1h in red (#141).

import { appTest } from "../lib/harness.js";
import {
  assert,
  clickConnection,
  clickMiddleOf,
  connectionId,
  createMap,
  fitView,
  lineStroke,
  panel,
  searchAndPick,
  textColour,
  variableColour,
  waitForCard,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const J214534 = 31000100;

appTest("hole type, EOL report and first seen drive the countdown", "wormholes", async (app, browser) => {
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
  // EOL is ~20 h off, more than 4 h: no label on the line.
  assert.equal(await (await browser.$(".connection-label")).isExisting(), false);
  await app.shot("hole-type");

  // A reported EOL expires 4 h after the report, well before the B274's
  // lifetime runs out, and the line's countdown appears.
  await (await connectionPanel.$("button=EOL")).click();
  await waitForText(browser, status, /^EOL · 3h 59m$/);
  const label = await browser.$(".connection-label");
  await label.waitForExist({ timeoutMsg: "the line's countdown didn't appear" });
  await waitForText(browser, label, /^EOL · 3h 59m$/);
  assert.match(await connectionPanel.getText(), /EOL reported/);
  // Freshly reported, it is EOL 4h: yellow on the line, label and panel.
  await waitForColours(browser, "--eol-4h");
  await app.shot("eol-reported");

  // The countdown sits on the middle of the line, where it gets clicked:
  // that opens the connection too.
  await (await connectionPanel.$("button[aria-label=Close]")).click();
  await connectionPanel.waitForExist({ reverse: true });
  await clickMiddleOf(browser, label);
  const reopened = await browser.$("aside[aria-label='Connection Jita to J214534']");
  await reopened.waitForDisplayed({
    timeoutMsg: "clicking the countdown didn't open the connection",
  });
  const reopenedStatus = await reopened.$("[role=status]");

  // Clearing the report (#113) puts the estimate back on the hole type:
  // EOL ~20 h off again, so the line's countdown goes.
  await (await reopened.$("button=Clear EOL")).click();
  await waitForText(browser, reopenedStatus, /^EOL in 19h 5\dm$/);
  assert.doesNotMatch(await reopened.getText(), /EOL reported/);
  assert.equal(await (await reopened.$("button=Clear EOL")).isExisting(), false);
  await label.waitForExist({ reverse: true, timeoutMsg: "the line's countdown stayed" });
  await app.shot("eol-cleared");

  // First seen 17 h ago: EOL is ~3 h off, within 4 h, so the line counts
  // down to it.
  await setFirstSeen(browser, reopened, 17 * 60);
  await waitForText(browser, reopenedStatus, /^EOL in (2h 5\d|3h 00)m$/);
  await label.waitForExist({ timeoutMsg: "the line's countdown didn't come back" });
  await waitForText(browser, label, /^EOL in (2h 5\d|3h 00)m$/);
  await app.shot("eol-within-4-hours");

  // First seen 23 h 30 m ago: the hole is at end of life by its type alone,
  // and in the last hour the countdown shows seconds.
  await setFirstSeen(browser, reopened, 23 * 60 + 30);
  const first = await waitForText(browser, label, /^EOL · (29m \d\d|30m 00)s$/);
  await browser.waitUntil(async () => (await label.getText()) !== first, {
    timeout: 3000,
    timeoutMsg: "the countdown didn't tick",
  });
  assert.match(await label.getText(), /^EOL · 29m \d\ds$/);
  // Under an hour left: EOL 1h, red everywhere the yellow was.
  await waitForColours(browser, "--eol-1h");
  await app.shot("eol-last-30-minutes");
});

/** Sets the connection's first seen to `minutesAgo` minutes ago, in `panel`. */
async function setFirstSeen(browser, panel, minutesAgo) {
  const form = await panel.$("form.first-seen");
  const input = await form.$("input[type=datetime-local]");
  // WebDriver typing into a datetime-local input differs between engines:
  // set the value as the page would and tell Svelte's binding.
  await browser.execute(
    (el, minutes) => {
      const d = new Date(Date.now() - minutes * 60_000);
      const two = (n) => String(n).padStart(2, "0");
      el.value =
        `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}` +
        `T${two(d.getHours())}:${two(d.getMinutes())}`;
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    input,
    minutesAgo,
  );
  await (await form.$("button=Set")).click();
}

/**
 * Waits until the Jita to J214534 line, its label and its panel's status
 * are all in the colour of CSS variable `variable`.
 */
async function waitForColours(browser, variable) {
  const want = await variableColour(browser, variable);
  let last;
  await browser.waitUntil(
    async () => {
      last = [
        await lineStroke(browser, connectionId(JITA, J214534)),
        await textColour(browser, ".connection-label"),
        await textColour(browser, "aside[aria-label='Connection Jita to J214534'] [role=status]"),
      ];
      return last.every((c) => c === want);
    },
    { timeoutMsg: `line, label and status aren't all ${variable} (${want}): ${last}` },
  );
}
