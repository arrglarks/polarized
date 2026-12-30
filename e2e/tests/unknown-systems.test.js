// #102 and #103: a pasted wormhole signature gets an unknown system on its
// far side, a dashed ghost card with a dashed line. Clicking it opens its
// own panel without changing the selected system, a class (#171) or hole
// type set there shows on the card, picked from its matches by keyboard
// (#311), and removing the signature takes the ghost with it, at once and
// with no toast.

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
  hasClass,
  openWormhole,
  waitForColours,
  waitForGhosts,
  waitForScanPasted,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;

appTest("a pasted wormhole signature shows a ghost with its own panel", "unknown-systems", async (app, browser) => {
  await createMap(browser, "Ghosts");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  const systemPanel = await browser.$("aside[aria-label='System Jita']");
  await systemPanel.waitForDisplayed();

  // Only the wormhole signature (ABC-123) gets a ghost, not DEF-456.
  await paste(browser, FULL_SCAN);
  await waitForScanPasted(browser, "Jita", "2 added");
  await fitView(browser);
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  const abc = await ghost(browser, JITA, "ABC-123");
  await abc.waitForDisplayed();
  assert.equal(await (await abc.$(".badge")).getText(), "?");
  assert.equal(await (await abc.$(".name")).getText(), "ABC-123 unknown");
  assert.equal(await (await abc.$(".meta")).getText(), "type ?");
  const dashes = await browser.execute(
    (line) => getComputedStyle(line.querySelector(".svelte-flow__edge-path")).strokeDasharray,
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

  // With no hole type, a class set by hand shows on the card (#171).
  const meta = await abc.$(".meta");
  const badge = await abc.$(".badge");
  const cls = await unknownPanel.$("select[aria-label='Class']");
  assert.equal(await cls.getValue(), "");
  assert.ok(await cls.isEnabled(), "a class can be set while no hole type gives one");
  await cls.selectByVisibleText("C3");
  await waitForText(browser, meta, /^type \? → C3$/);
  assert.equal(await badge.getText(), "C3");
  await app.shot("class");

  // A hole type shows on the card with the class it leads to, which wins
  // over the hand-set one: the class control shows it and is disabled.
  // No type is known yet, and nothing passes for one (#155).
  const holeType = await unknownPanel.$(".//label[contains(., 'Hole type')]/input");
  assert.equal(await holeType.getValue(), "");
  assert.equal((await holeType.getAttribute("placeholder")) ?? "", "");
  // An O128 spawns in high-sec, so it fits in Jita (#261), and leads to C4.
  // The panel edits in place: Enter commits it, and there is no Save (#327).
  assert.equal(await unknownPanel.$("button=Save").isExisting(), false, "the panel has a Save");
  await holeType.setValue("O128");
  await browser.keys("Enter");
  await waitForText(browser, meta, /^O128 → C4$/);
  assert.equal(await badge.getText(), "C4");
  assert.equal(await cls.getValue(), "C4");
  assert.equal(await cls.isEnabled(), false, "the hole type's class can't be changed here");
  // An O128 lets through up to 375M kg: size L (#153), given by the type.
  const size = await unknownPanel.$("select[aria-label='Size']");
  assert.equal(await size.getValue(), "L");
  assert.equal(await size.isEnabled(), false, "the hole type's size can't be changed here");
  await app.shot("hole-type");

  // Cleared, the hole type gives no class, so the hand-set one counts again.
  // Typed, so the field sees it: a blank type clears it. Leaving the field
  // commits it, as Enter does (#327).
  await holeType.setValue(" ");
  await (await unknownPanel.$("h2")).click();
  await waitForText(browser, meta, /^type \? → C3$/);
  assert.ok(await cls.isEnabled());
  // "not known" clears it.
  await cls.selectByVisibleText("not known");
  await waitForText(browser, meta, /^type \?$/);
  assert.equal(await badge.getText(), "?");
  // Typing a prefix lists the matching types (#311), with none active
  // until Down; Down then Enter takes the first, with the keyboard alone.
  await holeType.setValue("o12");
  const matches = await unknownPanel.$("ul[role=listbox][aria-label='Hole type']");
  await matches.waitForDisplayed();
  assert.equal(await holeType.getAttribute("aria-expanded"), "true");
  assert.equal(await holeType.getAttribute("aria-activedescendant"), null, "no match is active yet");
  // The answer to "o12", not to "o" or "o1" while typing.
  await waitForText(browser, matches, /^O128/);
  const first = await matches.$("li[role=option]");
  await browser.keys("ArrowDown");
  assert.equal(await first.getAttribute("aria-selected"), "true");
  await app.shot("hole-type-matches");
  await browser.keys("Enter");
  await waitForText(browser, meta, /^O128 → C4$/);
  assert.equal(await holeType.getValue(), "O128");
  assert.equal(await matches.isExisting(), false, "the list closes");

  // An EOL report is cleared from the panel (#113, #336).
  await (await unknownPanel.$("button=EOL 4h")).click();
  // The status line too: it can show a moment later, and moves the buttons.
  await waitForText(browser, unknownPanel, /EOL · [\s\S]*EOL 4h reported/);
  await (await unknownPanel.$("button=Clear EOL")).click();
  await waitForText(browser, unknownPanel, /EOL\s+not reported/);
  // Reported EOL 1h, the hole is EOL 1h at once (#137): red.
  await (await unknownPanel.$("button=EOL 1h")).click();
  await waitForText(browser, unknownPanel, /EOL 1h reported/);
  await waitForColours(browser, "--eol-1h", `unknown:${JITA}/ABC-123`, [
    "aside[aria-label='Unknown system through ABC-123'] [role=status]",
  ]);
  // A newer EOL 4h report replaces it.
  await (await unknownPanel.$("button=EOL 4h")).click();
  await waitForText(browser, unknownPanel, /EOL 4h reported/);
  // Reported EOL, the hole is EOL 4h (#141): the dashed line and the
  // panel's status turn yellow.
  await waitForColours(browser, "--eol-4h", `unknown:${JITA}/ABC-123`, [
    "aside[aria-label='Unknown system through ABC-123'] [role=status]",
  ]);

  // A mass report is cleared from the panel too, beside Clear EOL (#587).
  const clearMass = await unknownPanel.$("button=Clear mass");
  assert.equal(await clearMass.isExisting(), false, "no mass report to clear yet");
  await (await unknownPanel.$("button=Mass reduced")).click();
  await waitForText(browser, unknownPanel, /Mass\s+reduced, reported/);
  await app.shot("mass-reported");
  await (await unknownPanel.$("button=Clear mass")).click();
  await waitForText(browser, unknownPanel, /Mass\s+not reported/);
  await clearMass.waitForExist({ reverse: true });
  assert.ok(await (await unknownPanel.$("button=Clear EOL")).isExisting(), "the EOL report stays");

  // A paste still goes to Jita, the selected system.
  await paste(browser, FULL_SCAN + wormholeScan("GHI-789"));
  await waitForScanPasted(browser, "Jita", "1 added");
  await waitForGhosts(browser, [`${JITA}/ABC-123`, `${JITA}/GHI-789`]);
  assert.ok(await unknownPanel.isDisplayed(), "the unknown system's panel stays open");

  // The panel's link goes back to Jita's, where Remove takes the signature
  // and its ghost at once: no preview, and an undo.
  await (await unknownPanel.$("button=Jita")).click();
  await systemPanel.waitForDisplayed();

  // The signature's opened row shows the report too, as a toggle that clears
  // it (#591).
  const row = await openWormhole(browser, "ABC-123");
  const eol4h = await row.$("button[aria-label='EOL 4h']");
  await browser.waitUntil(async () => (await eol4h.getAttribute("aria-pressed")) === "true", {
    timeoutMsg: "the row doesn't show the EOL report",
  });
  await eol4h.click();
  await browser.waitUntil(async () => (await eol4h.getAttribute("aria-pressed")) === "false", {
    timeoutMsg: "the row still shows the EOL report",
  });

  await (await row.$("button[aria-label='Remove ABC-123']")).click();
  await waitForGhosts(browser, [`${JITA}/GHI-789`]);
  // Deleted at once, with an undo (#338).
  await waitForText(browser, await browser.$(".toast"), /Deleted signature ABC-123/);
  assert.equal(
    await (await browser.$("aside .ask")).isExisting(),
    false,
    "no removal question",
  );
  await app.shot("removed");
});
