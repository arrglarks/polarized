// #111: a conflicting claim. Two apps on the local test network (never
// Tor) share a map; each, while the other is shut down, names a different
// system for the same wormhole signature. Once they sync, the signature's
// row asks "Conflict: leads to … or …?", and its picker keeps one claim:
// the other connection, founded on that signature, is removed.

import { sharedTest } from "../lib/harness.js";
import { paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  closeMapMenu,
  createMap,
  leadToFromRow,
  openJoin,
  openMapMenu,
  signatureRow,
  waitForConnection,
  waitForNotice,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const J214534 = 31000100;
const J120335 = 31000200;
const VIA = { system: JITA, sig: "ABC-123" };

/** Selects Jita in `browser`, showing its signatures. */
async function selectJita(browser) {
  await waitForSyncedCard(browser, JITA);
  await (await card(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();
}

sharedTest("a conflicting claim is shown on the row and resolved", "conflicting-claims", async (a, b) => {
  let ba = a.browser;
  let bb = b.browser;

  // A maps Jita with one wormhole signature, and B joins.
  await createMap(ba, "Shared chain");
  await addHome(ba, "Jita", JITA);
  await (await card(ba, JITA)).click();
  await paste(ba, wormholeScan("ABC-123"));
  await waitForNotice(ba, "Scan pasted into Jita: 1 added");
  const menu = await openMapMenu(ba);
  await (await menu.$("button=Copy invite")).click();
  await waitForNotice(ba, "Invite copied");
  const invite = await a.clipboardText();
  await closeMapMenu(ba);
  const dialog = await openJoin(bb);
  await (await dialog.$("textarea")).setValue(invite);
  await (await dialog.$("button=Join")).click();
  await dialog.waitForExist({ reverse: true });
  await waitForSwitcher(bb, ["Shared chain"], "Shared chain");
  await selectJita(bb);
  await (await signatureRow(bb, "ABC-123")).waitForDisplayed({ timeout: 30000 });

  // Each names ABC-123 while the other is shut down.
  await a.quit();
  await leadToFromRow(bb, "ABC-123", "J214534");
  await waitForConnection(bb, JITA, J214534, { via: VIA });
  await b.quit();
  ba = await a.open();
  await selectJita(ba);
  await leadToFromRow(ba, "ABC-123", "J120335");
  await waitForConnection(ba, JITA, J120335, { via: VIA });
  bb = await b.open();

  // Once they sync, both see the conflict on the row.
  const conflict = /Conflict: leads to (J214534 or J120335|J120335 or J214534)\?/;
  await waitForText(ba, await signatureRow(ba, "ABC-123"), conflict, 90000);
  await a.shot("conflict");
  await selectJita(bb);
  await waitForText(bb, await signatureRow(bb, "ABC-123"), conflict, 30000);
  await b.shot("conflict");

  // A keeps J214534: J120335's connection, founded on ABC-123, is
  // previewed for removal and removed.
  // "Which hole" and Keep are one unit, and Keep waits for a choice (#341).
  const row = await signatureRow(ba, "ABC-123");
  const fix = await row.$(".argument[role=group]");
  assert.match(await fix.getText(), /Which hole/i);
  const keep = await fix.$("button=Keep");
  assert.equal(await keep.isEnabled(), false, "Keep waits for a hole to be chosen");
  await (await fix.$("select[aria-label='Which hole ABC-123 is']")).selectByVisibleText("J214534");
  await keep.waitForEnabled();
  await keep.click();
  // The question takes Keep's place (#337).
  const question = await row.$(".ask[role=group]");
  await question.waitForDisplayed({ timeoutMsg: "the losing founding claim showed no removal question" });
  assert.match(await question.getText(), /Point ABC-123 at J214534\?/);
  await a.shot("resolve-preview");
  await (await question.$("button=Point at J214534")).click();
  await question.waitForExist({ reverse: true });
  await waitForText(ba, row, /^(?![\s\S]*Conflict)[\s\S]*→ J214534/);
  await waitForConnection(ba, JITA, J120335, { via: VIA, gone: true });
  await a.shot("resolved");

  // And B follows.
  await waitForText(bb, await signatureRow(bb, "ABC-123"), /^(?![\s\S]*Conflict)[\s\S]*→ J214534/, 30000);
  await b.shot("resolved");
});
