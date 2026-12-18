// #328: a keyboard user reaches a connection through the System panel's
// Connections section. A row opens the connection's panel with focus on its
// heading; closing it puts focus back on the row, and "In X" walks on to the
// same connection's row in X's panel (ADR 0016 rules 33, 34).

import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  connectionId,
  createMap,
  fitView,
  hasClass,
  connection,
  searchAndPick,
  waitForCard,
  waitForConnection,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const DODIXIE = 30002659;

/** Waits until the page shows `selector`, then returns it. */
async function shown(browser, selector) {
  await browser.waitUntil(() => browser.execute((s) => !!document.querySelector(s), selector), {
    timeout: 10000,
    timeoutMsg: `${selector} never showed`,
  });
  return browser.$(selector);
}

/** Waits until the focused element matches `selector`. */
async function waitForFocusOn(browser, selector, message) {
  await browser.waitUntil(
    () => browser.execute((s) => document.activeElement?.matches(s) === true, selector),
    { timeout: 5000, timeoutMsg: message },
  );
}

/** The far system names of the rows in `aside`'s Connections section. */
function rowNames(browser, aside) {
  return browser.execute(
    (s) =>
      [...document.querySelectorAll(`${s} section[aria-label=Connections] button .far`)].map(
        (e) => e.textContent,
      ),
    aside,
  );
}

appTest("a connection opens and closes from its row, by keyboard", "connections-section", async (app, browser) => {
  await createMap(browser, "Rows");
  await addHome(browser, "Jita", JITA);
  const jitaCard = await waitForCard(browser, JITA);

  // Jita connects to Dodixie and Amarr: its rows list them by name.
  await browser.execute((el) => el.focus(), jitaCard);
  await browser.keys("Enter");
  const jitaPanel = "aside[aria-label='System Jita']";
  const panel = await shown(browser, jitaPanel);
  await searchAndPick(browser, "Connect to a system", "Dodixie", panel);
  await waitForConnection(browser, JITA, DODIXIE);
  await searchAndPick(browser, "Connect to a system", "Amarr", panel);
  await waitForConnection(browser, JITA, AMARR);
  await fitView(browser);
  await browser.waitUntil(async () => (await rowNames(browser, jitaPanel)).length === 2, {
    timeout: 10000,
    timeoutMsg: "Jita's rows never showed",
  });
  assert.deepEqual(await rowNames(browser, jitaPanel), ["Amarr", "Dodixie"]);

  // Focusing a row outlines its line.
  const id = connectionId(JITA, AMARR);
  const row = `${jitaPanel} [data-connection="${id}"]`;
  await browser.execute((s) => document.querySelector(s).focus(), row);
  await browser.waitUntil(() => hasClass(connection(browser, JITA, AMARR), "outlined"), {
    timeout: 5000,
    timeoutMsg: "focusing the row didn't outline its line",
  });
  await app.shot("row-focused");

  // Enter opens the connection's panel, focus on its heading.
  await browser.keys("Enter");
  const connectionPanel = "aside[aria-label^='Connection ']";
  await shown(browser, connectionPanel);
  await waitForFocusOn(browser, `${connectionPanel} h2`, "focus didn't go to the panel's heading");

  // Esc closes it: Jita's panel is back, focus on the row.
  await browser.keys("Escape");
  await shown(browser, jitaPanel);
  await waitForFocusOn(browser, row, "focus didn't come back to the row");

  // "In Amarr" selects Amarr, focus on the same connection's row there.
  await browser.keys("Enter");
  await shown(browser, connectionPanel);
  await waitForFocusOn(browser, `${connectionPanel} h2`, "focus didn't go to the panel's heading");
  await browser.execute(
    (s) =>
      [...document.querySelectorAll(`${s} h3 button`)]
        .find((b) => b.textContent.trim() === "In Amarr")
        .focus(),
    connectionPanel,
  );
  await browser.keys("Enter");
  const amarrPanel = "aside[aria-label='System Amarr']";
  await shown(browser, amarrPanel);
  await waitForFocusOn(
    browser,
    `${amarrPanel} [data-connection="${id}"]`,
    "focus didn't land on the connection's row in Amarr's panel",
  );
  assert.deepEqual(await rowNames(browser, amarrPanel), ["Jita"]);
  await app.shot("followed-to-amarr");
});
