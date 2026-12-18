// #101, #105 and #108: "Leads to" names the system an unknown system is,
// from a signature's row or from the unknown system's panel. It adds the
// connection keyed by that signature and the ghost goes; the row shows the
// far end. Naming a system already connected by a hole whose end here is
// open claims the signature onto that hole instead of adding a line. With
// several such holes, a follow-up question asks which (#342).

import { appTest } from "../lib/harness.js";
import { paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  connectionId,
  connectionsBetween,
  createMap,
  fitView,
  ghost,
  leadToFromRow,
  panel,
  searchAndPick,
  signatureRow,
  waitForCard,
  waitForConnection,
  waitForGhosts,
  waitForNotice,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;
const J120335 = 31000200;

appTest("Leads to names an unknown system, or claims onto an open hole", "leads-to", async (app, browser) => {
  await createMap(browser, "Naming");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();
  await paste(browser, wormholeScan("ABC-123", "GHI-789", "JKL-012"));
  await waitForNotice(browser, "Scan pasted into Jita: 3 added");
  await fitView(browser);
  await waitForGhosts(browser, [`${JITA}/ABC-123`, `${JITA}/GHI-789`, `${JITA}/JKL-012`]);

  // From the row: the connection is keyed by ABC-123, and its ghost goes.
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForConnection(browser, JITA, J214534, {
    via: { system: JITA, sig: "ABC-123" },
    timeoutMsg: "naming never added the signature's connection",
  });
  await waitForCard(browser, J214534);
  await waitForGhosts(browser, [`${JITA}/GHI-789`, `${JITA}/JKL-012`]);
  await waitForText(browser, await signatureRow(browser, "ABC-123"), /→ J214534/);
  await fitView(browser);
  await app.shot("named-from-row");

  // From the unknown system's panel.
  await (await ghost(browser, JITA, "GHI-789")).click();
  const unknownPanel = await browser.$("aside[aria-label='Unknown system through GHI-789']");
  await unknownPanel.waitForDisplayed();
  await searchAndPick(browser, "Leads to", "J120335", unknownPanel);
  await waitForConnection(browser, JITA, J120335, {
    via: { system: JITA, sig: "GHI-789" },
    timeoutMsg: "naming from the panel never added the signature's connection",
  });
  await waitForGhosts(browser, [`${JITA}/JKL-012`]);
  await unknownPanel.waitForExist({ reverse: true, timeoutMsg: "the resolved ghost's panel stayed" });
  // The claim closed the panel: focus goes to its system's card (§19.3).
  await browser.waitUntil(
    async () =>
      (await browser.execute(() => document.activeElement?.closest(".svelte-flow__node")?.dataset.id)) ===
      String(JITA),
    { timeoutMsg: "focus didn't go to Jita's card when the claim closed the panel" },
  );
  await waitForText(browser, await signatureRow(browser, "GHI-789"), /→ J120335/);
  await fitView(browser);
  await app.shot("named-from-panel");

  // Jita–Amarr connected by hand: naming Amarr claims JKL-012 onto that
  // hole, with no new line.
  await searchAndPick(browser, "Connect to a system", "Amarr", await panel(browser));
  await waitForCard(browser, AMARR);
  await leadToFromRow(browser, "JKL-012", "Amarr");
  await waitForText(browser, await signatureRow(browser, "JKL-012"), /→ Amarr/);
  await waitForGhosts(browser, []);
  assert.deepEqual(await connectionsBetween(browser, JITA, AMARR), [connectionId(JITA, AMARR)]);
  await fitView(browser);
  await app.shot("claimed-onto-open-hole");
});

appTest("With several open holes, Leads to asks which one", "leads-to-which-hole", async (app, browser) => {
  await createMap(browser, "Holes");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();
  await searchAndPick(browser, "Connect to a system", "Amarr", await panel(browser));
  await waitForConnection(browser, JITA, AMARR);

  // Two holes open in Jita to Amarr: the bare one, its end in Amarr
  // claimed by MNO-345, and one founded on PQR-678 in Amarr.
  await fitView(browser);
  await (await card(browser, AMARR)).click();
  await (await browser.$("aside[aria-label='System Amarr']")).waitForDisplayed();
  await paste(browser, wormholeScan("MNO-345", "PQR-678"));
  await waitForNotice(browser, "Scan pasted into Amarr: 2 added");
  await leadToFromRow(browser, "MNO-345", "Jita");
  await waitForText(browser, await signatureRow(browser, "MNO-345"), /→ Jita/);
  await leadToFromRow(browser, "PQR-678", "Jita");
  await waitForText(browser, await signatureRow(browser, "PQR-678"), /→ Jita/);
  const founded = connectionId(JITA, AMARR, { system: AMARR, sig: "PQR-678" });
  await waitForConnection(browser, JITA, AMARR, { via: { system: AMARR, sig: "PQR-678" } });

  // Naming Amarr from JKL-012 in Jita asks which hole, in the search's place.
  await fitView(browser);
  await (await card(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();
  await paste(browser, wormholeScan("JKL-012"));
  await waitForNotice(browser, "Scan pasted into Jita: 1 added");
  const row = await leadToFromRow(browser, "JKL-012", "Amarr");
  const question = await row.$(".ask[role=group]");
  await question.waitForDisplayed({ timeoutMsg: "two open holes asked nothing" });
  assert.match(await question.getText(), /Which hole leads to Amarr\?/);
  const options = await question.$$("[role=listbox] [role=option]");
  const labels = await Promise.all(options.map((o) => o.getText()));
  assert.equal(labels.length, 3, `options: ${labels.join(" | ")}`);
  assert.match(labels[0], /^far side MNO-345 · first seen/);
  assert.match(labels[1], /^far side PQR-678 · first seen/);
  assert.equal(labels[2], "A new hole");
  assert.equal(
    await browser.execute(() => document.activeElement?.textContent.trim()),
    "Cancel",
    "Cancel didn't take focus",
  );
  await fitView(browser);
  await app.shot("which-hole");

  // Esc cancels it and returns to the search, with focus in the field;
  // Leads to stays open.
  await browser.keys("Escape");
  await question.waitForExist({ reverse: true, timeoutMsg: "Esc didn't cancel the question" });
  await browser.waitUntil(
    async () => (await browser.execute(() => document.activeElement?.getAttribute("aria-label"))) === "Leads to",
    { timeoutMsg: "Esc didn't return focus to the search" },
  );
  assert.equal(
    await (await row.$("button.leads-to-toggle")).getAttribute("aria-expanded"),
    "true",
    "Esc in the question closed Leads to too",
  );

  // Picking an option answers it: JKL-012 goes onto the hole founded on
  // PQR-678, and no line is added.
  await searchAndPick(browser, "Leads to", "Amarr", row);
  await question.waitForDisplayed({ timeoutMsg: "naming Amarr again asked nothing" });
  await (await question.$("[role=option]*=far side PQR-678")).click();
  await waitForText(browser, await signatureRow(browser, "JKL-012"), /→ Amarr/);
  await browser.waitUntil(
    async () =>
      (await connectionsBetween(browser, JITA, AMARR)).sort().join() ===
      [connectionId(JITA, AMARR), founded].sort().join(),
    { timeoutMsg: "picking a hole added a line or lost one" },
  );
  await fitView(browser);
  await app.shot("picked-a-hole");
});
