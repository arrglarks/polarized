// #41: the map view. Systems connected by hand form one chain from the
// home, left to right; an unconnected pinned system goes in the group
// below; cards can't be dragged.

import { appTest } from "../lib/harness.js";
import {
  assert,
  card,
  connection,
  connectionId,
  createMap,
  fitView,
  hasClass,
  panel,
  restoringSettings,
  searchAndPick,
  switchTo,
  viewport,
  waitForCard,
  waitForConnection,
  waitForGone,
  waitForRest,
  waitForSwitcher,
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

// Pan and zoom are the user's: a map is fitted (never past 1:1) only the
// first time it shows (or its layout or tree direction changes), and each map
// keeps its own pan and zoom across switches. A system added later moves the view only
// along with the card held still on screen (#688 D42; `held-card.test.js`):
// here that one, the home, stays in its place on the map too.
appTest("each map keeps the user's pan and zoom", "viewport", async (app, browser) => {
  await createMap(browser, "First");
  await searchAndPick(browser, "Add a home", "Jita");
  await waitForCard(browser, JITA);
  await browser.pause(300);
  assert.ok((await viewport(browser)).zoom <= 1, "a one-system map isn't zoomed in past 1:1");

  await (await browser.$(".svelte-flow__controls-zoomout")).click();
  await (await browser.$(".svelte-flow__controls-zoomout")).click();
  await browser.pause(500);
  const mine = await viewport(browser);

  await searchAndPick(browser, "Pin a system", "Amarr");
  await waitForCard(browser, AMARR);
  await browser.pause(300);
  assert.deepEqual(await viewport(browser), mine, "adding a system beside the home doesn't move the view");

  await createMap(browser, "Second");
  await waitForSwitcher(browser, ["First", "Second"], "Second");
  await searchAndPick(browser, "Add a home", "Amarr");
  await waitForCard(browser, AMARR);
  await browser.pause(300);
  assert.notDeepEqual(await viewport(browser), mine, "a new map is fitted, not given First's view");

  await switchTo(browser, "First");
  await waitForCard(browser, JITA);
  await browser.pause(300);
  assert.deepEqual(await viewport(browser), mine, "First comes back as the user left it");
  await app.shot("kept");
});

// #688 section 7: an update plays as one movement and marks what is new for a
// while. A slow machine may not look in time, so the page keeps what it showed.
appTest("an update marks what is new, and leaves the map at rest", "update-plays", async (app, browser) => {
  await createMap(browser, "Moving");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  const marked = ":is(.svelte-flow__node, .svelte-flow__edge).marked";
  await waitForGone(browser, marked);
  await browser.execute(() => {
    window.__seen = new Set();
    const look = () => {
      for (const card of document.querySelectorAll(".svelte-flow__node.marked")) window.__seen.add(card.dataset.id);
      for (const band of document.querySelectorAll(".svelte-flow__edge path.mark")) {
        window.__seen.add(band.parentElement.dataset.id);
      }
      for (const card of document.querySelectorAll(".svelte-flow__node[data-under]")) {
        window.__seen.add(`${card.dataset.id} from under`);
      }
    };
    new MutationObserver(look).observe(document.querySelector("#map-canvas"), {
      attributes: true,
      childList: true,
      subtree: true,
    });
  });
  const jita = await browser.$("aside[aria-label='System Jita']");
  await jita.waitForDisplayed();
  await searchAndPick(browser, "Connect to a system", "J214534", jita);
  await waitForCard(browser, J214534);
  await waitForConnection(browser, JITA, J214534);
  await waitForGone(browser, marked);
  await waitForRest(browser);
  const seen = await browser.execute(() => [...window.__seen].sort());
  assert.deepEqual(seen, [connectionId(JITA, J214534), String(J214534), `${J214534} from under`].sort());
});

// The side panel is resizable by dragging its inner edge, and keeps its
// width from one panel to the next.
appTest("the side panel can be resized", "panel-resize", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Wide");
    await searchAndPick(browser, "Add a home", "Jita");
    const home = await waitForCard(browser, JITA);
    await home.click();
    const aside = await browser.$("aside[aria-label='System Jita']");
    await aside.waitForDisplayed();
    const before = (await aside.getSize()).width;

    const edge = await browser.$("[role='separator'][aria-label='Resize panel']");
    await edge.dragAndDrop({ x: -150, y: 0 });
    await browser.pause(300);
    const after = (await aside.getSize()).width;
    assert.ok(Math.abs(after - (before + 150)) <= 8, `dragged ${before} -> ${after}`);
    await app.shot("wider");

    // Closing and reopening the panel keeps the width.
    await (await aside.$("button[aria-label='Close']")).click();
    await aside.waitForDisplayed({ reverse: true });
    await home.click();
    const again = await browser.$("aside[aria-label='System Jita']");
    await again.waitForDisplayed();
    assert.ok(Math.abs((await again.getSize()).width - after) <= 1, "the width is kept");

    // Esc during a drag puts the old width back.
    const newEdge = await browser.$("[role='separator'][aria-label='Resize panel']");
    await browser
      .action("pointer")
      .move({ origin: newEdge })
      .down()
      .move({ origin: "pointer", x: -120, y: 0 })
      .perform(true);
    await browser.pause(200);
    assert.ok((await again.getSize()).width > after + 60, "the drag widens the panel");
    await browser.keys("Escape");
    await browser.action("pointer").up().perform();
    await browser.pause(300);
    assert.ok(
      Math.abs((await again.getSize()).width - after) <= 1,
      "Esc puts the width from before the drag back",
    );
  });
});

/** The Svelte Flow node ID of the focused element, if it is a card. */
function focusedCard(browser) {
  return browser.execute(() => document.activeElement?.closest(".svelte-flow__node")?.dataset.id);
}

// A keyboard user works the map from its cards (#324): Enter or Space on a
// focused card does what a click does, and Esc closes its panel. Focus
// stays on the card throughout.
appTest("a card opens its panel from the keyboard", "card-keys", async (app, browser) => {
  await createMap(browser, "Keys");
  await searchAndPick(browser, "Add a home", "Jita");
  await searchAndPick(browser, "Pin a system", "Amarr");
  const jita = await waitForCard(browser, JITA);
  const amarr = await waitForCard(browser, AMARR);

  await browser.execute((el) => el.focus(), jita);
  await browser.keys("Enter");
  const jitaPanel = await browser.$("aside[aria-label='System Jita']");
  await jitaPanel.waitForDisplayed();
  assert.equal(await focusedCard(browser), String(JITA), "focus stays on the card");
  // Rust's push after the selection keeps the card selected.
  await browser.pause(500);
  assert.ok(await hasClass(jita, "selected"), "the selection holds after the push");
  assert.equal(await focusedCard(browser), String(JITA), "the push leaves focus on the card");
  await app.shot("opened-by-enter");

  await browser.keys("Escape");
  await jitaPanel.waitForDisplayed({ reverse: true });
  assert.equal(await focusedCard(browser), String(JITA), "Esc leaves focus on the card");

  await browser.execute((el) => el.focus(), amarr);
  await browser.keys(" ");
  await (await browser.$("aside[aria-label='System Amarr']")).waitForDisplayed();
  assert.equal(await focusedCard(browser), String(AMARR), "Space leaves focus on the card");

  // Opening a panel with the pointer doesn't put focus in it.
  await jita.click();
  await jitaPanel.waitForDisplayed();
  assert.ok(
    !(await browser.execute(() => !!document.activeElement?.closest("aside"))),
    "focus isn't moved into the panel",
  );
});
