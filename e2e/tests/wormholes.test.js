// #42: a connection's panel. A hole type gives an estimate, an EOL report
// starts the countdown, and the first seen moves it: to the second in the
// panel, and in whole hours or minutes on the line (#805). End of life
// starts a fixed 4 h before expiry (#140). A fresh hole shows no lifetime,
// on the line or in the panel: no countdown to EOL (#179). EOL 4h shows in
// yellow, EOL 1h in red (#141). EOL 1h can be reported too, and a newer report
// replaces it whatever its stage (#137). The line's label starts with the
// connection's size (#153).

import { appTest } from "../lib/harness.js";
import {
  assert,
  clickConnection,
  clickMiddleOf,
  connectionId,
  createMap,
  fitView,
  panel,
  searchAndPick,
  waitForCard,
  waitForColours,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
// A C2 whose static is a B274 to high-sec, so a B274 entered here fits (#261).
const J164417 = 31000355;

appTest("hole type, EOL report and first seen drive the countdown", "wormholes", async (app, browser) => {
  await createMap(browser, "Holes");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  await searchAndPick(browser, "Connect to a system", "J164417", await panel(browser));
  await waitForCard(browser, J164417);
  await fitView(browser);

  await clickConnection(browser, JITA, J164417);
  const connectionPanel = await browser.$("aside[aria-label='Connection Jita to J164417']");
  await connectionPanel.waitForDisplayed();
  const status = await connectionPanel.$("[role=status]");
  assert.match(await status.getText(), /No estimate/);

  // The wormhole in J164417 leading to Jita: its static B274 lives 24 h.
  const end = await connectionPanel.$("//section[h3[normalize-space(.)='In J164417']]");
  // Neither end's type is known yet, and nothing passes for one (#155).
  for (const type of await connectionPanel.$$(".//label[contains(., 'Type')]/input")) {
    assert.equal(await type.getValue(), "");
    assert.equal((await type.getAttribute("placeholder")) ?? "", "");
  }
  // The panel edits in place: no Save or Set (#327). Enter commits a type.
  for (const verb of ["Save", "Set"]) {
    assert.equal(await connectionPanel.$(`button=${verb}`).isExisting(), false, `the panel has ${verb}`);
  }
  await (await end.$(".//label[contains(., 'Type')]/input")).setValue("B274");
  await browser.keys("Enter");
  // Fresh, ~20 h before EOL: no countdown, in the panel or on the line.
  await waitForText(browser, status, /^$/);
  // A B274 lets through up to 375M kg: size L (#153), on the line and with
  // the hole type's facts in the panel.
  assert.match(await end.getText(), /· jump 375M kg \(L\)/);
  // Fresh: the line shows only its size.
  const label = await browser.$(".connection-label");
  await label.waitForExist({ timeoutMsg: "the line's size didn't appear" });
  await waitForText(browser, label, /^L$/);
  await app.shot("hole-type");

  // A reported EOL gives the hole 4 h from the report, in place of the
  // B274's estimate (ADR 0013), and the line's countdown appears after the
  // size.
  await (await connectionPanel.$("button=EOL 4h")).click();
  await waitForText(browser, status, /^EOL · 3h 59m$/);
  await waitForText(browser, label, /^L · [34]h$/);
  assert.match(await connectionPanel.getText(), /EOL 4h reported/);
  // Freshly reported, it is EOL 4h: yellow on the line, label and panel.
  await waitForLineColours(browser, "--eol-4h");
  await app.shot("eol-reported");

  // Reported EOL 1h, it expires within the hour and is red at once.
  await (await connectionPanel.$("button=EOL 1h")).click();
  await waitForText(browser, label, /^L · (59m|1h)$/);
  await waitForText(browser, connectionPanel, /EOL 1h reported/);
  await waitForLineColours(browser, "--eol-1h");
  await app.shot("eol-1h-reported");

  // Reporting EOL 4h again replaces it: back to four hours, and yellow.
  await (await connectionPanel.$("button=EOL 4h")).click();
  await waitForText(browser, status, /^EOL · 3h 59m$/);
  await waitForText(browser, connectionPanel, /EOL 4h reported/);
  await waitForLineColours(browser, "--eol-4h");

  // The countdown gets clicked too: that opens the connection, wherever on
  // its line it sits (#255).
  await (await connectionPanel.$("button[aria-label=Close]")).click();
  await connectionPanel.waitForExist({ reverse: true });
  // Found again: a change of stage draws the countdown anew, and a script
  // can't be handed the element it replaced.
  await clickMiddleOf(browser, await browser.$(".connection-label"));
  const reopened = await browser.$("aside[aria-label='Connection Jita to J164417']");
  await reopened.waitForDisplayed({
    timeoutMsg: "clicking the countdown didn't open the connection",
  });
  const reopenedStatus = await reopened.$("[role=status]");

  // Clearing the report (#113, #336) puts the estimate back on the hole type:
  // fresh again, so the line's countdown goes and its size stays.
  await (await reopened.$("button=Clear EOL")).click();
  await waitForText(browser, reopenedStatus, /^$/);
  assert.doesNotMatch(await reopened.getText(), /EOL \dh reported/);
  assert.equal(await (await reopened.$("button=Clear EOL")).isExisting(), false);
  await waitForText(browser, label, /^L$/);
  await app.shot("eol-cleared");

  // First seen 21 h ago: at EOL by its type alone, it counts down to expiry.
  // Enter commits it (#327).
  await setFirstSeen(browser, reopened, 21 * 60);
  await browser.keys("Enter");
  await waitForText(browser, reopenedStatus, /^EOL · (2h 5\d|3h 00)m$/);
  await waitForText(browser, label, /^L · [23]h$/);
  await app.shot("eol-by-type");

  // First seen 17 h ago: EOL is ~3 h off, but the hole is still fresh, so
  // nothing counts down to EOL (#179). Leaving the field commits it too.
  await setFirstSeen(browser, reopened, 17 * 60);
  await (await reopened.$("h2")).click();
  await waitForText(browser, reopenedStatus, /^$/);
  await waitForText(browser, label, /^L$/);
  assert.doesNotMatch(await reopened.getText(), /EOL in/);
  await app.shot("fresh-near-eol");

  // First seen 23 h 30 m ago: the hole is at end of life by its type alone,
  // and in the last hour the panel's countdown shows seconds. First seen holds whole
  // minutes, so the countdown starts anywhere from 29m 00s to 30m 00s; down
  // to 28m 00s leaves a slow run at least a minute (#347).
  const about30m = /^EOL · (30m 00|2[89]m \d\d)s$/;
  await setFirstSeen(browser, reopened, 23 * 60 + 30);
  await browser.keys("Enter");
  const first = await waitForText(browser, reopenedStatus, about30m);
  await browser.waitUntil(async () => (await reopenedStatus.getText()) !== first, {
    timeout: 3000,
    timeoutMsg: "the countdown didn't tick",
  });
  assert.match(await reopenedStatus.getText(), about30m);
  await waitForText(browser, label, /^L · (30|2[89])m$/);
  // Under an hour left: EOL 1h, red everywhere the yellow was.
  await waitForLineColours(browser, "--eol-1h");
  await app.shot("eol-last-30-minutes");
});

/**
 * Types `minutesAgo` minutes ago into the connection's First seen field, in
 * `panel`, leaving focus in it: the caller commits it.
 */
async function setFirstSeen(browser, panel, minutesAgo) {
  const input = await panel.$(".//label[span[normalize-space(.)='First seen']]/input");
  // WebDriver typing into a datetime-local input differs between engines:
  // set the value as the page would and tell Svelte's binding.
  await browser.execute(
    (el, minutes) => {
      el.focus();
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
}

/**
 * Waits until the Jita to J164417 line, its label and its panel's status
 * are all in the colour of CSS variable `variable`.
 */
function waitForLineColours(browser, variable) {
  return waitForColours(browser, variable, connectionId(JITA, J164417), [
    ".connection-label",
    "aside[aria-label='Connection Jita to J164417'] [role=status]",
  ]);
}
