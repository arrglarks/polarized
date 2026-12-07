// #41: the map view. Systems connected by hand form one chain from the
// home, left to right; an unconnected pinned system goes in the group
// below; cards can't be dragged.

import { appTest } from "../lib/harness.js";
import {
  assert,
  card,
  connection,
  createMap,
  fitView,
  panel,
  searchAndPick,
  waitForCard,
} from "../lib/ui.js";

const JITA = 30000142;
const J214534 = 31000100;
const J120335 = 31000200;
const AMARR = 30002187;

appTest("a chain connected by hand renders left to right", "map-view", async (app, browser) => {
  await createMap(browser, "Chain");

  await searchAndPick(browser, "Add a home", "Jita");
  const home = await waitForCard(browser, JITA);
  assert.match(await home.getText(), /Jita/);

  // Connect Jita -> J214534 -> J120335 from each system's panel.
  await home.click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();
  await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
  await waitForCard(browser, J214534);
  await fitView(browser);
  await (await card(browser, J214534)).click();
  await (await browser.$("aside[aria-label='System J214534']")).waitForDisplayed();
  await searchAndPick(browser, "Connect to a system", "J120335", await panel(browser));
  await waitForCard(browser, J120335);
  await (await connection(browser, JITA, J214534)).waitForExist();
  await (await connection(browser, J214534, J120335)).waitForExist();

  await searchAndPick(browser, "Pin a system", "Amarr");
  await waitForCard(browser, AMARR);
  await fitView(browser);
  await app.shot("chain-and-pinned");

  const [jita, first, second, amarr] = await Promise.all(
    [JITA, J214534, J120335, AMARR].map((id) => screenPosition(browser, id)),
  );
  assert.ok(jita.x < first.x && first.x < second.x, "the chain runs left to right");
  assert.ok(
    Math.abs(jita.y - first.y) < 2 && Math.abs(first.y - second.y) < 2,
    "the chain is one row",
  );
  assert.ok(amarr.y > jita.y + 32, "the pinned system sits below the chain");

  // Dragging a card leaves it where the layout put it.
  const before = await flowPosition(browser, J214534);
  const dragged = await card(browser, J214534);
  await dragged.dragAndDrop({ x: 150, y: 120 });
  await browser.pause(300);
  assert.deepEqual(await flowPosition(browser, J214534), before, "the card didn't move");
  await app.shot("after-drag");
});

/** Where a card is on screen. */
function screenPosition(browser, systemId) {
  return browser.execute((id) => {
    const rect = document.querySelector(`.svelte-flow__node[data-id="${id}"]`).getBoundingClientRect();
    return { x: rect.x, y: rect.y };
  }, String(systemId));
}

/** A card's position in the flow's own coordinates (unaffected by panning). */
function flowPosition(browser, systemId) {
  return browser.execute(
    (id) => document.querySelector(`.svelte-flow__node[data-id="${id}"]`).style.transform,
    String(systemId),
  );
}
