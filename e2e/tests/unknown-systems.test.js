// #102 and #103: a pasted wormhole signature gets an unknown system on its
// far side, a dashed ghost card with a dashed line. Clicking it opens its
// own panel without changing the selected system, a hole type set there
// shows on the card, and removing the signature takes the ghost with it,
// at once and with no toast.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  fitView,
  ghost,
  ghostLine,
  createMap,
  lineStroke,
  signatureRow,
  textColour,
  variableColour,
  waitForGhosts,
  waitForNotice,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;

/** Whether `element`'s class list has `name`. */
async function hasClass(element, name) {
  return (await element.getAttribute("class")).split(" ").includes(name);
}

appTest("a pasted wormhole signature shows a ghost with its own panel", "unknown-systems", async (app, browser) => {
  await createMap(browser, "Ghosts");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  const systemPanel = await browser.$("aside[aria-label='System Jita']");
  await systemPanel.waitForDisplayed();

  // Only the wormhole signature (ABC-123) gets a ghost, not DEF-456.
  await paste(browser, FULL_SCAN);
  await waitForNotice(browser, "Scan pasted into Jita: 2 added");
  await fitView(browser);
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  const abc = await ghost(browser, JITA, "ABC-123");
  await abc.waitForDisplayed();
  assert.equal(await (await abc.$(".badge")).getText(), "?");
  assert.equal(await (await abc.$(".name")).getText(), "ABC-123 unknown");
  assert.equal(await (await abc.$(".meta")).getText(), "type ?");
  const dashes = await browser.execute(
    (line) => getComputedStyle(line.querySelector("path")).strokeDasharray,
    await ghostLine(browser, JITA, "ABC-123"),
  );
  assert.notEqual(dashes, "none", "the line to the ghost is dashed");
  await app.shot("ghost");

  // Its panel opens, and Jita stays the selected system.
  await abc.click();
  const unknownPanel = await browser.$("aside[aria-label='Unknown system through ABC-123']");
  await unknownPanel.waitForDisplayed();
  assert.match(await unknownPanel.getText(), /Through ABC-123 in Jita/);
  assert.ok(await hasClass(await abc.$(".ghost"), "selected"), "the ghost is outlined");
  assert.ok(await hasClass(await (await card(browser, JITA)).$(".card"), "selected"), "Jita is still selected");

  // A hole type shows on the card with the class it leads to.
  await (await unknownPanel.$("input[placeholder='H296']")).setValue("B274");
  await (await unknownPanel.$("button=Save")).click();
  await waitForText(browser, await abc.$(".meta"), /^B274 → HS$/);
  assert.equal(await (await abc.$(".badge")).getText(), "HS");
  assert.match(await unknownPanel.getText(), /Class\s+HS/);
  await app.shot("hole-type");

  // An EOL report is cleared from the panel (#113).
  await (await unknownPanel.$("button=EOL")).click();
  await waitForText(browser, unknownPanel, /EOL\s+reported/);
  await (await unknownPanel.$("button=Clear EOL")).click();
  await waitForText(browser, unknownPanel, /EOL\s+not reported/);
  await (await unknownPanel.$("button=EOL")).click();
  await waitForText(browser, unknownPanel, /EOL\s+reported/);
  // Reported EOL, the hole is EOL 4h (#141): the dashed line and the
  // panel's status turn yellow.
  const yellow = await variableColour(browser, "--eol-4h");
  await browser.waitUntil(
    async () =>
      (await lineStroke(browser, `unknown:${JITA}/ABC-123`)) === yellow &&
      (await textColour(browser, "aside[aria-label='Unknown system through ABC-123'] [role=status]")) ===
        yellow,
    { timeoutMsg: "the line to the ghost isn't in the EOL 4h colour" },
  );

  // A paste still goes to Jita, the selected system.
  await paste(browser, FULL_SCAN + wormholeScan("GHI-789"));
  await waitForNotice(browser, "Scan pasted into Jita: 1 added");
  await waitForGhosts(browser, [`${JITA}/ABC-123`, `${JITA}/GHI-789`]);
  assert.ok(await unknownPanel.isDisplayed(), "the unknown system's panel stays open");

  // The panel's link goes back to Jita's, where × removes the signature
  // and its ghost at once: no preview, no undo toast.
  await (await unknownPanel.$("button=Jita")).click();
  await systemPanel.waitForDisplayed();

  // The signature's row offers the clear too, for when its report has
  // expired the ghost and its panel can't be opened (#113).
  const row = await signatureRow(browser, "ABC-123");
  await waitForText(browser, row, /EOL reported/);
  await (await row.$("button[aria-label='Clear EOL on ABC-123']")).click();
  await browser.waitUntil(async () => !/EOL reported/.test(await row.getText()), {
    timeoutMsg: "the row still shows the EOL report",
  });

  await (await row.$("button[aria-label='Remove ABC-123']")).click();
  await waitForGhosts(browser, [`${JITA}/GHI-789`]);
  await browser.pause(1000);
  assert.equal(await (await browser.$(".toast")).isExisting(), false, "no undo toast");
  assert.equal(
    await (await browser.$("[role=alertdialog][aria-label='Confirm removal']")).isExisting(),
    false,
    "no removal preview",
  );
  await app.shot("removed");
});
