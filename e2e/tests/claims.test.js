// #107 and #109: a paste into a system with a connection whose end there
// has no signature asks which signature is the hole; picking one claims
// it. The Connection panel's Sig picker sets it back to none, bringing the
// ghost back, and claims it again.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste, SMALLER_SCAN } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  createMap,
  fitView,
  panel,
  searchAndPick,
  signatureRow,
  waitForCard,
  waitForGhosts,
  waitForNotice,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const J214534 = 31000100;

appTest("a signature is claimed from the prompt and the Sig picker", "claims", async (app, browser) => {
  await createMap(browser, "Claims");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
  await waitForCard(browser, J214534);

  // The paste leaves Jita's end open with one candidate: the prompt asks.
  await paste(browser, FULL_SCAN);
  await waitForNotice(browser, "Scan pasted into Jita: 2 added");
  const asking = await browser.$(
    `//section[contains(@class, "prompt")][.//strong[normalize-space(.)="Which signature is the hole to J214534?"]]`,
  );
  await asking.waitForDisplayed();
  assert.match(await asking.getText(), /In Jita/);
  await fitView(browser);
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  await app.shot("prompt");

  // The prompt, a notice and the undo toast share the corner: one column,
  // prompt on top and the toast nearest the corner, none over another or
  // over the panel (#349, spec #316 §14.4).
  await (await (await signatureRow(browser, "DEF-456")).$("button[aria-label='Remove DEF-456']")).click();
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /Deleted signature DEF-456/);
  await paste(browser, SMALLER_SCAN);
  await waitForNotice(browser, "Scan pasted into Jita");
  const [promptBox, noticeBox, toastBox, panelBox] = await browser.execute(() =>
    ["section.prompt", ".notices li:last-child", ".toast", "aside[aria-label='System Jita']"].map((s) => {
      const r = document.querySelector(s).getBoundingClientRect();
      return { left: r.left, right: r.right, top: r.top, bottom: r.bottom };
    }),
  );
  const overlap = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
  assert.ok(promptBox.bottom <= noticeBox.top, "the prompt isn't above the notice");
  assert.ok(noticeBox.bottom <= toastBox.top, "the notice isn't above the toast");
  for (const [name, box] of [["prompt", promptBox], ["notice", noticeBox], ["toast", toastBox]]) {
    assert.ok(!overlap(box, panelBox), `the ${name} covers the panel`);
  }
  await app.shot("corner-stack");
  await (await toast.$("button[aria-label='Dismiss']")).click();
  await toast.waitForExist({ reverse: true });

  // Claimed from the keyboard: the candidate is a list option labelled
  // with the ID alone. With no other prompt left, focus lands on the canvas
  // and never on `body` (#321, rule 21).
  const option = await asking.$(
    `.//*[@role="listbox"]//button[@role="option"][normalize-space(.)="ABC-123"]`,
  );
  await browser.execute((el) => el.focus(), option);
  await browser.keys("Enter");
  await asking.waitForExist({ reverse: true, timeoutMsg: "the prompt stayed after the pick" });
  await waitForGhosts(browser, []);
  await browser.waitUntil(
    async () => (await browser.execute(() => document.activeElement?.id)) === "map-canvas",
    { timeoutMsg: "focus didn't land on the canvas after the claim" },
  );

  // The Connection panel shows the claim; "none" un-claims it.
  await fitView(browser);
  await clickConnection(browser, JITA, J214534);
  const connectionPanel = await browser.$("aside[aria-label='Connection Jita to J214534']");
  await connectionPanel.waitForDisplayed();
  const sig = await connectionPanel.$("//section[h3[normalize-space(.)='In Jita']]//select");
  assert.equal(await sig.getValue(), "ABC-123");
  await app.shot("claimed");

  // The Sig picker applies at once: no Save anywhere on the panel (#327).
  assert.equal(await connectionPanel.$("button=Save").isExisting(), false, "the panel has a Save");
  await sig.selectByVisibleText("none");
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  assert.equal(await (await browser.$(".toast")).isExisting(), false, "un-claiming is a plain edit");
  await app.shot("unclaimed");

  await sig.selectByVisibleText("ABC-123");
  await waitForGhosts(browser, []);
  await browser.waitUntil(async () => (await sig.getValue()) === "ABC-123", {
    timeoutMsg: "the picker never showed ABC-123 claimed again",
  });
  await app.shot("claimed-again");

  // A refused pick goes back (rule 9, #327). The picker offers a sig that
  // is gone, as a list pushed before a peer removed it would: Rust refuses
  // the claim, the notice says why, and the picker shows the claimed sig
  // again instead of the refused one.
  await browser.execute((el) => {
    const gone = document.createElement("option");
    gone.value = gone.textContent = "XYZ-999";
    el.append(gone);
  }, sig);
  await sig.selectByVisibleText("XYZ-999");
  await waitForNotice(browser, "signature XYZ-999 isn't in system");
  await browser.waitUntil(async () => (await sig.getValue()) === "ABC-123", {
    timeoutMsg: "the picker kept showing the refused sig",
  });
  await waitForGhosts(browser, []);
  await app.shot("refused-pick");
});
