// #111: a conflicting claim. Two apps on the local test network (never
// Tor) share a map; each, while the other is shut down, names a different
// system for the same wormhole signature. Once they sync, the signature's
// row asks "… or …?", and the picker in it keeps one claim:
// the other connection, founded on that signature, is removed.
//
// #346: when neither connection was founded on the signature, keeping one
// claim, or neither, un-claims the rest at once, and Undo restores them.

import { sharedTest } from "../lib/harness.js";
import { paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  closeMapMenu,
  createMap,
  fitView,
  leadToFromRow,
  openJoin,
  openMapMenu,
  openWormhole,
  panel,
  searchAndPick,
  signatureRow,
  waitForCard,
  waitForConnection,
  waitForGhosts,
  waitForLeadsTo,
  waitForMarks,
  waitForNotice,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const J214534 = 31000100;
const J120335 = 31000200;
const VIA = { system: JITA, sig: "ABC-123" };
const CONFLICT = /^(J214534 or J120335|J120335 or J214534)\?$/;

/** Selects Jita in `browser`, showing its signatures. */
async function selectJita(browser) {
  await waitForSyncedCard(browser, JITA);
  await (await card(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();
}

/**
 * A maps Jita with wormhole signature ABC-123, plus a connection to each
 * system named in `connected` (`{ name, id }`), founded on no signature. B
 * joins. Both end up with Jita selected.
 */
async function shareJita(a, b, connected = []) {
  const ba = a.browser;
  const bb = b.browser;
  await createMap(ba, "Shared chain");
  await addHome(ba, "Jita", JITA);
  await (await card(ba, JITA)).click();
  for (const { name, id } of connected) {
    await searchAndPick(ba, "Connect to a system", name, await panel(ba));
    await waitForCard(ba, id);
  }
  await paste(ba, wormholeScan("ABC-123"));
  await waitForNotice(ba, "Scan pasted into Jita: 1 added");
  // Each open connection asks whether ABC-123 is its hole: claim nothing.
  for (const { name } of connected) {
    const asking = await ba.$(
      `//section[contains(@class, "prompt")][.//strong[normalize-space(.)="Which signature is the hole to ${name}?"]]`,
    );
    await asking.waitForDisplayed();
    await (await asking.$("button[aria-label='Dismiss']")).click();
    await asking.waitForExist({ reverse: true });
  }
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
}

/** Claims ABC-123 for Jita's connection to `name`, with its panel's Sig picker. */
async function claimFor(browser, name, id) {
  await waitForConnection(browser, JITA, id);
  await fitView(browser);
  await clickConnection(browser, JITA, id);
  const opened = await browser.$(`aside[aria-label='Connection Jita to ${name}']`);
  await opened.waitForDisplayed();
  const sig = await opened.$("//section[h3[normalize-space(.)='In Jita']]//select");
  await sig.selectByVisibleText("ABC-123");
  await waitForGhosts(browser, []);
}

/** Picks `choice` in "Which hole" on ABC-123's row, and presses Keep. */
async function keepHole(browser, choice) {
  const fix = await (await openWormhole(browser, "ABC-123")).$(".argument[role=group]");
  const keep = await fix.$("button=Keep");
  assert.equal(await keep.isEnabled(), false, "Keep waits for a hole to be chosen");
  await (await fix.$("select[aria-label='Which hole ABC-123 is']")).selectByVisibleText(choice);
  await keep.waitForEnabled();
  await keep.click();
}

sharedTest("a conflicting claim is shown on the row and resolved", "conflicting-claims", async (a, b) => {
  let ba = a.browser;
  let bb = b.browser;

  // A maps Jita with one wormhole signature, and B joins.
  await shareJita(a, b);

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
  await waitForLeadsTo(ba, "ABC-123", CONFLICT, 90000);
  await a.shot("conflict");
  await selectJita(bb);
  await waitForLeadsTo(bb, "ABC-123", CONFLICT, 30000);
  await b.shot("conflict");

  // A keeps J214534: J120335's connection, founded on ABC-123, is
  // previewed for removal and removed.
  // "Which hole" and Keep are one unit, and Keep waits for a choice (#341).
  const row = await openWormhole(ba, "ABC-123");
  const fix = await row.$(".argument[role=group]");
  assert.match(await fix.getText(), /Which hole/i);
  await keepHole(ba, "J214534");
  // The row asks which, and has no other field for the wormhole.
  assert.match(await row.getText(), /Conflict: leads to J\d+ or J\d+\?/);
  assert.equal(await (await row.$('input[placeholder="Leads to"]')).isExisting(), false, "it offers Leads to");
  assert.doesNotMatch(await row.getText(), /This side|Far side|hole type/i, "it has a wormhole's fields");
  // The question takes Keep's place (#337).
  const question = await row.$(".ask[role=group]");
  await question.waitForDisplayed({ timeoutMsg: "the losing founding claim showed no removal question" });
  assert.match(await question.getText(), /Point ABC-123 at J214534\?/);
  await a.shot("resolve-preview");
  await (await question.$("button=Point at J214534")).click();
  await question.waitForExist({ reverse: true });
  await waitForLeadsTo(ba, "ABC-123", "J214534");
  await waitForConnection(ba, JITA, J120335, { via: VIA, gone: true });
  await a.shot("resolved");

  // And B follows.
  await waitForLeadsTo(bb, "ABC-123", "J214534", 30000);
  await b.shot("resolved");
});

sharedTest("a conflict with no founding claim is resolved at once, and undone", "conflicting-claims-undo", async (a, b) => {
  // Jita's connections to J214534 and J120335 are founded on no signature.
  await shareJita(a, b, [
    { name: "J214534", id: J214534 },
    { name: "J120335", id: J120335 },
  ]);

  // Each claims ABC-123 for another one while the other app is shut down.
  await a.quit();
  await claimFor(b.browser, "J214534", J214534);
  await b.quit();
  const ba = await a.open();
  await waitForSyncedCard(ba, JITA);
  await claimFor(ba, "J120335", J120335);
  await b.open();

  // Once they sync, the row shows the conflict.
  await selectJita(ba);
  await waitForLeadsTo(ba, "ABC-123", CONFLICT, 90000);
  await waitForMarks(ba, "ABC-123", { warned: "Conflict: leads to J214534 or J120335?" });
  await a.shot("conflict");

  const toast = await ba.$(".toast");
  const bothConnected = async () => {
    await waitForConnection(ba, JITA, J214534);
    await waitForConnection(ba, JITA, J120335);
  };
  const noQuestion = async () =>
    assert.equal(await (await ba.$(".ask[role=group]")).isExisting(), false, "it asked about a removal");

  // Keeping one un-claims the other at once; the toast's Undo restores it.
  await keepHole(ba, "J214534");
  await waitForText(ba, toast, /Kept ABC-123 as the hole to J214534/);
  await noQuestion();
  await waitForLeadsTo(ba, "ABC-123", "J214534");
  await bothConnected();
  await a.shot("kept");
  await (await toast.$("button=Undo")).click();
  await toast.waitForExist({ reverse: true });
  await waitForLeadsTo(ba, "ABC-123", CONFLICT);
  await bothConnected();
  await a.shot("kept-undone");

  // Keeping neither un-claims both, so the unknown system comes back;
  // Ctrl+Z presses the toast's Undo.
  await keepHole(ba, "Neither (unknown)");
  await waitForText(ba, toast, /Set ABC-123 back to unknown/);
  await noQuestion();
  await waitForLeadsTo(ba, "ABC-123", "?");
  await waitForGhosts(ba, [`${JITA}/ABC-123`]);
  await bothConnected();
  await a.shot("neither");
  await ba.keys(["Control", "z"]);
  await toast.waitForExist({ reverse: true });
  await waitForLeadsTo(ba, "ABC-123", CONFLICT);
  await waitForGhosts(ba, []);
  await bothConnected();
  await a.shot("neither-undone");
});
