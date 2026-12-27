// #110: correcting a founding signature. Re-pointing it with "Leads to"
// previews the removal of its connection and what goes with it; Remove
// writes it and the new connection, and Undo restores the old one. Setting
// it to "Unknown" removes the connection and brings the ghost back, and
// Ctrl+Z undoes that from the keyboard (#323). The Connection panel's Sig
// picker switches the founding signature itself (#397).

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  boxes,
  card,
  clickConnection,
  createMap,
  fitView,
  leadToFromRow,
  openLeadsTo,
  overlap,
  signatureRow,
  waitForCard,
  waitForCardGone,
  waitForConnection,
  waitForGhosts,
  waitForLeadsTo,
  waitForNotice,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;
const VIA = { system: JITA, sig: "ABC-123" };

appTest("a founding signature is re-pointed, undone and set to unknown", "founding-signatures", async (app, browser) => {
  await createMap(browser, "Founding");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();
  await paste(browser, FULL_SCAN);
  await waitForNotice(browser, "Scan pasted into Jita: 2 added");
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForConnection(browser, JITA, J214534, { via: VIA });
  await waitForCard(browser, J214534);
  const row = await signatureRow(browser, "ABC-123");
  await waitForLeadsTo(browser, "ABC-123", "J214534");

  // Re-pointing to Amarr previews J214534's removal first.
  await leadToFromRow(browser, "ABC-123", "Amarr");
  // Its question takes the search's place in the row (#337).
  const bar = await row.$(".ask[role=group]");
  await bar.waitForDisplayed({ timeoutMsg: "re-pointing showed no removal question" });
  assert.match(await bar.getText(), /Point ABC-123 at Amarr\?/);
  assert.match(
    await bar.getText(),
    /Pointing ABC-123 at Amarr instead of J214534 hides 1 system and 1 connection/,
  );
  await fitView(browser);
  await app.shot("repoint-preview");
  await (await bar.$("button=Point at Amarr")).click();
  await bar.waitForExist({ reverse: true });
  await waitForConnection(browser, JITA, AMARR, { via: VIA });
  await waitForConnection(browser, JITA, J214534, { via: VIA, gone: true });
  await waitForCardGone(browser, J214534);
  await waitForLeadsTo(browser, "ABC-123", "Amarr");
  await fitView(browser);
  await app.shot("repointed");

  // Undo brings J214534 back and takes the new connection away.
  const toast = await browser.$(".toast");
  await toast.waitForDisplayed();
  await waitForText(browser, toast, /Pointed ABC-123 at Amarr/);
  // It sits beside the panel, never over it.
  const [toastBox, panelBox] = await boxes(browser, ".toast", "aside[aria-label='System Jita']");
  assert.ok(toastBox.right <= panelBox.left, "the toast covers the panel");
  // A notice while the toast shows: neither covers the other, nor the panel.
  await paste(browser, FULL_SCAN);
  await waitForNotice(browser, "Scan pasted into Jita");
  const [toastRect, noticeRect, panelRect] = await boxes(
    browser,
    ".toast",
    ".notices li",
    "aside[aria-label='System Jita']",
  );
  assert.ok(!overlap(noticeRect, toastRect), "the notice and the toast overlap");
  assert.ok(!overlap(noticeRect, panelRect), "the notice covers the panel");
  assert.ok(!overlap(toastRect, panelRect), "the toast covers the panel");
  await (await toast.$("button=Undo")).click();
  await waitForConnection(browser, JITA, J214534, { via: VIA });
  await waitForCard(browser, J214534);
  await waitForConnection(browser, JITA, AMARR, { via: VIA, gone: true });
  await waitForLeadsTo(browser, "ABC-123", "J214534");
  await fitView(browser);
  await app.shot("undone");

  // "Unknown": the connection goes, and the ghost comes back.
  await openLeadsTo(browser, "ABC-123");
  await (await row.$("button=Unknown")).click();
  await bar.waitForDisplayed({ timeoutMsg: "Unknown showed no removal question" });
  assert.match(await bar.getText(), /Set ABC-123 back to unknown\?/);
  await (await bar.$("button=Set back to unknown")).click();
  await bar.waitForExist({ reverse: true });
  await waitForConnection(browser, JITA, J214534, { via: VIA, gone: true });
  await waitForCardGone(browser, J214534);
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  await fitView(browser);
  await app.shot("unknown-again");

  // Ctrl+Z presses the toast's Undo: J214534 comes back.
  await waitForText(browser, toast, /Set ABC-123 back to unknown/);
  await browser.keys(["Control", "z"]);
  await toast.waitForExist({ reverse: true });
  await waitForConnection(browser, JITA, J214534, { via: VIA });
  await waitForCard(browser, J214534);
  await waitForLeadsTo(browser, "ABC-123", "J214534");
});

appTest("a founding signature is switched in the Connection panel", "founding-switch", async (app, browser) => {
  await createMap(browser, "Switch");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();
  await paste(browser, wormholeScan("ABC-123", "XYZ-789"));
  await waitForNotice(browser, "Scan pasted into Jita: 2 added");
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForConnection(browser, JITA, J214534, { via: VIA });
  await waitForGhosts(browser, [`${JITA}/XYZ-789`]);

  await fitView(browser);
  await clickConnection(browser, JITA, J214534, VIA);
  const connectionPanel = await browser.$("aside[aria-label='Connection Jita to J214534']");
  await connectionPanel.waitForDisplayed();
  const sig = await connectionPanel.$("//section[h3[normalize-space(.)='In Jita']]//select");
  assert.equal(await sig.getValue(), "ABC-123");
  await browser.execute((el) => el.focus(), sig);

  // Picking the right one takes effect at once, with no question. The
  // panel follows to the new connection and keeps its focus.
  const right = { system: JITA, sig: "XYZ-789" };
  await sig.selectByVisibleText("XYZ-789");
  await waitForConnection(browser, JITA, J214534, { via: right });
  await waitForConnection(browser, JITA, J214534, { via: VIA, gone: true });
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  await waitForText(browser, await browser.$(".toast"), /Switched ABC-123 to XYZ-789/);
  assert.ok(await connectionPanel.isDisplayed(), "the panel closed");
  assert.equal(await sig.getValue(), "XYZ-789");
  assert.ok(
    await browser.execute((el) => document.activeElement === el, sig),
    "the picker lost focus",
  );
  await app.shot("switched");

  // "none" un-claims it, and the panel follows again.
  await sig.selectByVisibleText("none");
  await waitForConnection(browser, JITA, J214534);
  await waitForGhosts(browser, [`${JITA}/ABC-123`, `${JITA}/XYZ-789`]);
  await waitForText(browser, await browser.$(".toast"), /Set XYZ-789 back to unknown/);
  assert.ok(await connectionPanel.isDisplayed(), "the panel closed");
  await app.shot("switched-to-none");

  await (await browser.$(".toast").$("button=Undo")).click();
  await waitForConnection(browser, JITA, J214534, { via: right });
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
});
