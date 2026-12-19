// #326: nothing typed is dropped. A field being edited commits before its
// panel closes or swaps, and the System, Connection and Unknown panels close
// with × ("Close") or Esc, putting focus on the card, the system's panel or
// the ghost card.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  createMap,
  fitView,
  ghost,
  searchAndPick,
  waitForCard,
  waitForGhosts,
  waitForNotice,
  waitForPanel,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;

/** The editable field labelled `name` in `aside`. */
function field(aside, name) {
  return aside.$(`.//label[span[normalize-space(.)="${name}"]]/*[self::input or self::textarea]`);
}

/** The Svelte Flow node ID of the focused element, if it is a card. */
function focusedCard(browser) {
  return browser.execute(() => document.activeElement?.closest(".svelte-flow__node")?.dataset.id);
}

/**
 * Waits until the page shows the panel `selector` names, then returns it.
 * Asking the page first avoids WebKitWebDriver's stale-element lookups
 * while one panel replaces another.
 */
async function shownAside(browser, selector) {
  await browser.waitUntil(() => browser.execute((s) => !!document.querySelector(s), selector), {
    timeout: 10000,
    timeoutMsg: `${selector} never showed`,
  });
  return browser.$(selector);
}

/** Waits until `check` says where focus is. */
async function waitForFocus(browser, check, message) {
  await browser.waitUntil(check, { timeout: 5000, timeoutMsg: message });
}

appTest("panels commit a field being edited and close with × or Esc", "panel-close", async (app, browser) => {
  await createMap(browser, "Closing");
  await addHome(browser, "Jita", JITA);
  await searchAndPick(browser, "Pin a system", "Amarr");
  const jita = await waitForCard(browser, JITA);
  const amarr = await waitForCard(browser, AMARR);

  // Typed into Label, then another card clicked: the text is committed.
  await jita.click();
  const jitaPanel = await shownAside(browser, "aside[aria-label='System Jita']");
  await jitaPanel.waitForDisplayed();
  await (await field(jitaPanel, "Label")).setValue("Staging");
  await amarr.click();
  const amarrPanel = await shownAside(browser, "aside[aria-label='System Amarr']");
  await amarrPanel.waitForDisplayed();
  await waitForText(browser, await card(browser, JITA), /Staging/, 10000);
  await app.shot("committed-on-card-click");

  // Esc in an unchanged field passes up and closes the panel; focus goes
  // to its card.
  await (await field(amarrPanel, "Label")).click();
  await browser.keys("Escape");
  await amarrPanel.waitForDisplayed({ reverse: true });
  await waitForFocus(
    browser,
    async () => (await focusedCard(browser)) === String(AMARR),
    "focus didn't go to Amarr's card",
  );

  // Esc in a changed field puts the old value back and keeps the panel; a
  // second Esc closes it.
  await amarr.click();
  await amarrPanel.waitForDisplayed();
  const amarrLabel = await field(amarrPanel, "Label");
  await amarrLabel.setValue("Trade");
  await browser.keys("Escape");
  assert.equal(await amarrLabel.getValue(), "", "the old value is back");
  assert.ok(await amarrPanel.isDisplayed(), "the panel stays open");
  await browser.keys("Escape");
  await amarrPanel.waitForDisplayed({ reverse: true });

  // × commits a field being edited before the panel closes.
  await jita.click();
  await jitaPanel.waitForDisplayed();
  await (await field(jitaPanel, "Label")).setValue("Home");
  await (await jitaPanel.$("button[aria-label=Close]")).click();
  await jitaPanel.waitForDisplayed({ reverse: true });
  await waitForText(browser, await card(browser, JITA), /Home/, 10000);
  await waitForFocus(
    browser,
    async () => (await focusedCard(browser)) === String(JITA),
    "focus didn't go to Jita's card",
  );

  // Closing a Connection panel brings back its system's panel, selection
  // kept, with focus on its heading (#360).
  await jita.click();
  await jitaPanel.waitForDisplayed();
  await searchAndPick(browser, "Connect to a system", "Amarr", jitaPanel);
  await fitView(browser);
  await clickConnection(browser, JITA, AMARR);
  const connectionPanel = await shownAside(browser, "aside[aria-label^='Connection ']");
  await connectionPanel.waitForDisplayed();
  await (await connectionPanel.$("input")).click();
  await browser.keys("Escape");
  await connectionPanel.waitForDisplayed({ reverse: true });
  await jitaPanel.waitForDisplayed();
  await waitForFocus(
    browser,
    () =>
      browser.execute(
        () => document.activeElement?.matches("aside[aria-label='System Jita'] h2") === true,
      ),
    "focus didn't go to the heading of Jita's panel",
  );

  // "In Amarr" in it selects Amarr, focus on its panel's heading (#360).
  await clickConnection(browser, JITA, AMARR);
  await connectionPanel.waitForDisplayed();
  await browser.execute(() =>
    [...document.querySelectorAll("aside[aria-label^='Connection '] h3 button")]
      .find((b) => b.textContent.trim() === "In Amarr")
      .focus(),
  );
  await browser.keys("Enter");
  await waitForFocus(
    browser,
    () =>
      browser.execute(
        () => document.activeElement?.matches("aside[aria-label='System Amarr'] h2") === true,
      ),
    "focus didn't go to the heading of Amarr's panel",
  );
  await jita.click();
  await jitaPanel.waitForDisplayed();

  // Closing an Unknown panel puts focus on its ghost card.
  await paste(browser, FULL_SCAN);
  await waitForNotice(browser, "Scan pasted into Jita");
  await fitView(browser);
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  const abc = await ghost(browser, JITA, "ABC-123");
  await abc.click();
  const unknownPanel = await shownAside(browser, "aside[aria-label='Unknown system through ABC-123']");
  await unknownPanel.waitForDisplayed();
  await (await unknownPanel.$("button[aria-label=Close]")).click();
  await unknownPanel.waitForDisplayed({ reverse: true });
  await waitForFocus(
    browser,
    async () => (await focusedCard(browser))?.startsWith("unknown:") === true,
    "focus didn't go to the ghost card",
  );
});

/** The view of the active map, as Rust holds it now. */
function currentView(browser) {
  return browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
}

/** Pushes `view` as Rust does, and returns the labels of the panels open
 * in the 500 ms after it, null for none. */
function panelsAfterPush(browser, view) {
  return browser.execute(async (view) => {
    const open = () => document.querySelector("aside")?.getAttribute("aria-label") ?? null;
    const seen = new Set([open()]);
    const observer = new MutationObserver(() => seen.add(open()));
    observer.observe(document.body, { subtree: true, childList: true, attributes: true });
    await window.__TAURI_INTERNALS__.invoke("plugin:event|emit", {
      event: "active-map-view",
      payload: view,
    });
    await new Promise((resolve) => setTimeout(resolve, 500));
    observer.disconnect();
    return [...seen];
  }, view);
}

// #371: a view read before a selection can be pushed after it. The test
// pushes such a view itself, as Rust does so only now and then.
appTest("a push with an older selection doesn't bring a panel back", "older-push", async (app, browser) => {
  await createMap(browser, "Older push");
  await addHome(browser, "Jita", JITA);
  await searchAndPick(browser, "Pin a system", "Amarr");
  const jita = await waitForCard(browser, JITA);
  const amarr = await waitForCard(browser, AMARR);
  await jita.click();
  await waitForPanel(browser, "System Jita");
  await browser.waitUntil(async () => (await currentView(browser)).map.selected === JITA, {
    timeoutMsg: "Rust never selected Jita",
  });
  const older = await currentView(browser);

  await amarr.click();
  await waitForPanel(browser, "System Amarr");
  assert.deepEqual(await panelsAfterPush(browser, older), ["System Amarr"]);
  // A paste goes to the system whose panel shows.
  await paste(browser, FULL_SCAN);
  await waitForNotice(browser, "Scan pasted into Amarr");

  await (await browser.$("aside button[aria-label=Close]")).click();
  await waitForPanel(browser, null);
  assert.deepEqual(await panelsAfterPush(browser, older), [null]);

  // A selection made by Rust has no pick of its own, and still shows.
  const { map } = await currentView(browser);
  const followed = await panelsAfterPush(browser, { map: { ...map, selected: JITA } });
  assert.equal(followed.at(-1), "System Jita");
});
