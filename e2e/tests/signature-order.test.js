// #798: the System panel's signatures are in one table and its anomalies in
// another, each sorted by its own column headers. Which order that gives is
// unit tested (signatureTable.test.ts); this is what a member does with it.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste } from "../lib/scans.js";
import { waitForWritten } from "../lib/storage.js";
import {
  assert,
  cutOff,
  focused,
  focusOn,
  narrowPanel,
  openWormhole,
  resetPanelWidth,
  restoringSettings,
  setTextSize,
  signatureRow,
  startInJita,
  waitForCard,
  waitForFocus,
  waitForPanel,
  waitForText,
  waitUntil,
} from "../lib/ui.js";

const JITA = 30000142;
const SIGNATURES = "aside section[aria-label=Signatures]";
const SCAN =
  FULL_SCAN +
  "GHI-789\tCosmic Signature\tData Site\tUnsecured Frontier\t100.0%\t2.00 AU\n" +
  "JKL-012\tCosmic Signature\tRelic Site\tForgotten Frontier\t100.0%\t2.00 AU\n" +
  "MNO-345\tCosmic Anomaly\tCombat Site\tBlood Den\t100.0%\t2.00 AU\n" +
  "PQR-678\tCosmic Anomaly\tOre Site\tAsteroid Cluster\t100.0%\t2.00 AU\n";

/** Waits until the signatures, and the anomalies under them, are in this order. */
async function waitForOrder(browser, signatures, anomalies) {
  const want = [...signatures, `Anomalies (${anomalies.length})`, ...anomalies].join();
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(
        (s) => [...document.querySelectorAll(`${s} :is(li h4, li strong)`)].map((e) => e.textContent.trim()),
        SIGNATURES,
      );
      return last.join() === want;
    },
    () => `the rows never were ${want}; last: ${last}`,
  );
}

/** The header of `column` over `group`, "signatures" or "anomalies". */
const header = (browser, group, column) => browser.$(`${SIGNATURES} li.${group} button.${column}`);

appTest("signatures and anomalies are sorted each by their own columns", "signature-order", async (app, browser) => {
  await restoringSettings(app, async () => {
    await startInJita(browser, "Order", SCAN);
    const byKind = ["ABC-123", "DEF-456", "JKL-012", "GHI-789"];
    await waitForOrder(browser, byKind, ["PQR-678", "MNO-345"]);
    await waitForText(browser, await browser.$(`${SIGNATURES} h3`), /^Signatures \(4\)$/);
    await app.shot("first");

    // By keyboard: focus stays on the header, which says the order, and a
    // screen reader hears it.
    await focusOn(browser, await header(browser, "anomalies", "kind"));
    assert.equal(await focused(browser), "Sort by Kind, now descending");
    await browser.keys("Enter");
    await waitForOrder(browser, byKind, ["MNO-345", "PQR-678"]);
    await waitForFocus(browser, "Sort by Kind, now ascending");
    // Read as a property: WebDriver gives no text for what isn't visible.
    const status = await browser.$(`${SIGNATURES} [role=status]`);
    await browser.waitUntil(
      async () => (await status.getProperty("textContent")) === "Anomalies sorted by Kind, ascending",
      { timeoutMsg: "a screen reader wasn't told the order" },
    );
    await browser.keys("Tab");
    await waitForFocus(browser, "Sort by ID");
    await browser.keys("Tab");
    await waitForFocus(browser, "Sort by Name");
    await browser.keys("Enter");
    await waitForOrder(browser, byKind, ["PQR-678", "MNO-345"]);

    // An open row stays open, and the name being typed in another one goes
    // with that, and is then sorted by.
    await openWormhole(browser, "ABC-123");
    await (await header(browser, "signatures", "id")).click();
    await waitForOrder(browser, ["ABC-123", "DEF-456", "GHI-789", "JKL-012"], ["PQR-678", "MNO-345"]);
    await (await header(browser, "signatures", "id")).click();
    await waitForOrder(browser, ["JKL-012", "GHI-789", "DEF-456", "ABC-123"], ["PQR-678", "MNO-345"]);
    await (await header(browser, "signatures", "name")).click();
    await waitForOrder(browser, ["JKL-012", "GHI-789", "ABC-123", "DEF-456"], ["PQR-678", "MNO-345"]);
    assert.ok(await (await (await signatureRow(browser, "ABC-123")).$("[role=group]")).isDisplayed(), "the row closed");
    await app.shot("by-name");
    const name = await (await signatureRow(browser, "DEF-456")).$("input");
    await name.setValue("Central");
    // Sorted from the page, as focus stays in the name.
    const typed = () =>
      browser.execute(() => [document.activeElement.value, document.activeElement.closest("li")?.querySelector("strong").textContent]);
    await browser.execute((button) => button.click(), await header(browser, "signatures", "id"));
    await waitForOrder(browser, ["ABC-123", "DEF-456", "GHI-789", "JKL-012"], ["PQR-678", "MNO-345"]);
    assert.deepEqual(await typed(), ["Central", "DEF-456"]);
    await browser.execute((button) => button.click(), await header(browser, "signatures", "name"));
    await focusOn(browser, name);
    await browser.keys("Enter");
    await waitForOrder(browser, ["DEF-456", "JKL-012", "GHI-789", "ABC-123"], ["PQR-678", "MNO-345"]);
    assert.deepEqual(await typed(), ["Central", "DEF-456"], "focus didn't move with the row");

    await waitForWritten(browser, { signatureOrder: "name ascending", anomalyOrder: "name ascending" });
    browser = await app.restart();
    await (await waitForCard(browser, JITA)).click();
    await waitForPanel(browser, "System Jita");
    await waitForOrder(browser, ["DEF-456", "JKL-012", "GHI-789", "ABC-123"], ["PQR-678", "MNO-345"]);
  });
});

appTest("the signatures' columns fit the panel, also at its narrowest and with text at 200%", "signature-order-narrow", async (app, browser) => {
  await restoringSettings(app, async () => {
    await startInJita(browser, "Narrow order", SCAN);
    await resetPanelWidth(browser);
    assert.deepEqual(await cutOff(browser), []);
    // In line with the rows, but for a font that needs more room for "Kind".
    const starts = await browser.execute((s) => {
      const left = (selector) => document.querySelector(`${s} ${selector}`).getBoundingClientRect().left;
      return [left("button.id") - left("li strong"), left("button.name") - left(".line .type")];
    }, SIGNATURES);
    assert.ok(starts.every((off) => Math.abs(off) < 4), `the headers are ${starts}px off their columns`);
    await narrowPanel(browser);
    assert.deepEqual(await cutOff(browser), []);
    await browser.pause(500); // The screenshot shows what is painted.
    await app.shot("narrow");
    await setTextSize(browser, 200);
    assert.deepEqual(await cutOff(browser), []);
    await browser.execute((s) => document.querySelector(s).scrollIntoView(), SIGNATURES);
    await browser.pause(500); // The screenshot shows what is painted.
    await app.shot("narrow-200");
    await setTextSize(browser, 100);
    await resetPanelWidth(browser);
  });
});
