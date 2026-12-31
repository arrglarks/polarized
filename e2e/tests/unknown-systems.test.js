// #102, #103 and #731: a pasted wormhole signature gets an unknown system on
// its far side, a dashed ghost card with a dashed line. Clicking either opens
// the signature's row in its system's panel, and focuses that system's card.
// A class (#171) or hole type set in the row shows on the ghost card, picked
// from its matches by keyboard (#311), and removing the signature takes the
// ghost with it, at once and with an undo.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  boxes,
  card,
  clickGhost,
  clickGhostLine,
  clickMiddleOf,
  createMap,
  fitView,
  focusOn,
  ghost,
  ghostLine,
  hasClass,
  invoke,
  resize,
  searchAndPick,
  startWithWormholes,
  viewport,
  waitForCard,
  waitForColours,
  waitForFocusedCard,
  waitForGhosts,
  waitForGone,
  waitForLabel,
  waitForOpenRow,
  waitForPanel,
  waitForRest,
  waitForScanPasted,
  waitForSelected,
  waitForText,
  waitUntil,
  wormholeButton,
} from "../lib/ui.js";
import { partsOf } from "../lib/web.js";

const JITA = 30000142;
const AMARR = 30002187;

/** Waits until the highlighted ghost cards are these signatures' of Jita. */
async function waitForHighlighted(browser, ...sigs) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(() =>
        [...document.querySelectorAll(".svelte-flow__node-unknown:has(.ghost.selected) .sig")].map((el) => el.textContent),
      );
      return last.join() === sigs.join();
    },
    () => `the highlighted ghosts never were [${sigs}]; last: [${last}]`,
  );
}

/** Closes the panel with Esc on the focused card of Jita. */
async function closeByEsc(browser) {
  await waitForFocusedCard(browser, JITA);
  await browser.keys("Escape");
  await waitForPanel(browser, null);
}

appTest("a pasted wormhole signature shows a ghost, filled in from its row", "unknown-systems", async (app, browser) => {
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

  // Clicking it opens its signature's row in Jita's panel.
  const row = await clickGhost(browser, "Jita", JITA, "ABC-123");
  assert.ok(await hasClass(await abc.$(".ghost"), "selected"), "the ghost is highlighted");
  await waitForSelected(browser, JITA);

  // With no hole type, a class set by hand shows on the card (#171).
  const meta = await abc.$(".meta");
  const badge = await abc.$(".badge");
  const cls = await row.$("select[aria-label='Class']");
  assert.equal(await cls.getValue(), "");
  assert.ok(await cls.isEnabled(), "a class can be set while no hole type gives one");
  await cls.selectByVisibleText("C3");
  await waitForText(browser, meta, /^type \? → C3$/);
  assert.equal(await badge.getText(), "C3");
  await app.shot("class");

  // A hole type shows on the card with the class it leads to, which wins
  // over the hand-set one. No type is known yet, and nothing passes for one
  // (#155). An O128 spawns in high-sec, so it fits in Jita (#261), and leads
  // to C4.
  const holeType = await row.$(".//label[contains(., 'Hole type on this side')]/input");
  assert.equal(await holeType.getValue(), "");
  assert.equal(await holeType.getAttribute("placeholder"), "Hole type");
  await holeType.setValue("O128");
  await browser.keys("Enter");
  await waitForText(browser, meta, /^O128 → C4$/);
  assert.equal(await badge.getText(), "C4");
  await app.shot("hole-type");

  // Cleared, the hole type gives no class, so the hand-set one counts again.
  // Typed, so the field sees it: a blank type clears it. Leaving the field
  // commits it, as Enter does (#327).
  await holeType.setValue(" ");
  await (await systemPanel.$("h2")).click();
  await waitForText(browser, meta, /^type \? → C3$/);
  // "not known" clears it.
  await cls.selectByVisibleText("not known");
  await waitForText(browser, meta, /^type \?$/);
  assert.equal(await badge.getText(), "?");
  // Typing a prefix lists the matching types (#311), with none active
  // until Down; Down then Enter takes the first, with the keyboard alone.
  await holeType.setValue("o12");
  const matches = await row.$("ul[role=listbox][aria-label='Hole type on this side']");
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

  // Reported EOL 1h, the hole is EOL 1h at once (#137): the dashed line and
  // the row's state turn red. A newer EOL 4h report replaces it: yellow (#141).
  const state = ["aside button.line[aria-expanded=true] .state [class*='life-']"];
  await (await row.$("button[aria-label='EOL 1h']")).click();
  await waitForColours(browser, "--eol-1h", `unknown:${JITA}/ABC-123`, state);
  await (await row.$("button[aria-label='EOL 4h']")).click();
  await waitForColours(browser, "--eol-4h", `unknown:${JITA}/ABC-123`, state);

  // A paste goes to Jita, and leaves the row open.
  await paste(browser, FULL_SCAN + wormholeScan("GHI-789"));
  await waitForScanPasted(browser, "Jita", "1 added");
  await waitForGhosts(browser, [`${JITA}/ABC-123`, `${JITA}/GHI-789`]);
  await waitForOpenRow(browser, "ABC-123");

  // Remove takes the signature and its ghost at once: no preview, and an undo.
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

appTest("a click on an unknown system or its line opens its row, and focuses the known system", "unknown-opens-row", async (app, browser) => {
  await startWithWormholes(browser, "Rows", "ABC-123", "DEF-456");
  await searchAndPick(browser, "Pin a system", "Amarr");
  await (await waitForCard(browser, AMARR)).click();
  await waitForPanel(browser, "System Amarr");
  await fitView(browser);

  // From another system's panel: Jita is the selected one now, for pastes too.
  await clickGhost(browser, "Jita", JITA, "ABC-123");
  await waitForSelected(browser, JITA);
  await waitForFocusedCard(browser, JITA);
  await waitForHighlighted(browser, "ABC-123");
  await app.shot("opened");
  assert.equal(await (await ghost(browser, JITA, "ABC-123")).getAttribute("tabindex"), null, "a ghost is in Tab order");

  // A second click leaves it open; one on another unknown system opens that.
  await clickGhost(browser, "Jita", JITA, "ABC-123");
  await browser.pause(300);
  await waitForOpenRow(browser, "ABC-123");
  await waitForSelected(browser, JITA);
  await clickGhost(browser, "Jita", JITA, "DEF-456");
  await waitForHighlighted(browser, "DEF-456");

  // The row's own button closes it and opens it again, and the ghost follows.
  const def = await wormholeButton(browser, "DEF-456");
  await def.click();
  await waitForOpenRow(browser, null);
  await waitForHighlighted(browser);
  await def.click();
  await waitForHighlighted(browser, "DEF-456");

  // What is typed in a row is written before another one takes its place.
  await focusOn(browser, await browser.$("aside .opened input[placeholder=Name]"));
  await browser.execute(() => document.activeElement.select());
  await browser.keys([..."Way out"]);
  await clickGhost(browser, "Jita", JITA, "ABC-123");
  await waitUntil(
    browser,
    async () => {
      const jita = (await partsOf(browser)).systems.find((s) => s.id === JITA);
      return jita.signatures.find((s) => s.sig_id === "DEF-456").name === "Way out";
    },
    () => "the name typed was dropped",
  );

  // Esc on Jita's card closes the panel, and with it the highlight.
  await closeByEsc(browser);
  await waitForHighlighted(browser);

  // The dashed line does the same, and so does its label.
  await clickGhostLine(browser, JITA, "DEF-456");
  await waitForPanel(browser, "System Jita");
  await waitForOpenRow(browser, "DEF-456");
  await closeByEsc(browser);
  await invoke(browser, "set_signature_size", { systemId: JITA, sigId: "ABC-123", size: "M" });
  await waitForLabel(browser, /^M$/);
  await waitForRest(browser);
  await clickMiddleOf(browser, await browser.$(".connection-label"));
  await waitForPanel(browser, "System Jita");
  await waitForOpenRow(browser, "ABC-123");
  await waitForFocusedCard(browser, JITA);
});

appTest("a click on an unknown system brings its row into view, and leaves the map where it is", "unknown-row-in-view", async (app, browser) => {
  const sigs = ["AAA-111", "BBB-222", "CCC-333", "DDD-444"];
  await startWithWormholes(browser, "In view", ...sigs);
  // The paste's notice would lie over a card.
  await waitForScanPasted(browser, "Jita", "4 added");
  await (await browser.$(".notices button[aria-label=Dismiss]")).click();
  await waitForGone(browser, ".notices li");
  await resize(browser, 1000, 480);
  await fitView(browser);
  for (const sig of [sigs[3], sigs[0]]) {
    await clickGhost(browser, "Jita", JITA, sig);
    await waitUntil(
      browser,
      async () => {
        const [panel, line] = await boxes(browser, "aside", "aside button.line[aria-expanded=true]");
        return line.top >= panel.top - 1 && line.bottom <= panel.bottom + 1;
      },
      () => `${sig}'s line isn't in view`,
    );
  }
  await app.shot("in-view");

  // Jita's card is dragged off the map; focus goes to it all the same.
  await resize(browser, 1000, 700);
  await fitView(browser);
  const flow = ".svelte-flow";
  const jita = `.svelte-flow__node[data-id="${JITA}"]`;
  const [map, home] = await boxes(browser, flow, jita);
  const from = { x: Math.round(map.right) - 40, y: Math.round(map.bottom) - 12 };
  await browser
    .action("pointer")
    .move({ ...from, origin: "viewport" })
    .down()
    .move({ x: from.x - Math.round(home.right - map.left) - 10, y: from.y, origin: "viewport", duration: 200 })
    .up()
    .perform();
  await waitForRest(browser);
  const [, gone] = await boxes(browser, flow, jita);
  assert.ok(gone.right < map.left, "Jita's card is still on the map");
  const before = await viewport(browser);
  const other = `.svelte-flow__node[data-id="unknown:${JITA}/BBB-222"]`;
  const [was] = await boxes(browser, other);
  await clickGhost(browser, "Jita", JITA, "BBB-222");
  await waitForFocusedCard(browser, JITA);
  await browser.pause(300);
  assert.deepEqual(await viewport(browser), before, "the map moved");
  assert.deepEqual(await boxes(browser, other), [was], "the cards moved");
});
