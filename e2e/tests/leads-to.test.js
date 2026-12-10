// #101, #105 and #108: "Leads to" names the system an unknown system is,
// from a signature's row or from the unknown system's panel. It adds the
// connection keyed by that signature and the ghost goes; the row shows the
// far end. Naming a system already connected by a hole whose end here is
// open claims the signature onto that hole instead of adding a line.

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
  await searchAndPick(browser, "Leads to which system?", "J120335", unknownPanel);
  await waitForConnection(browser, JITA, J120335, {
    via: { system: JITA, sig: "GHI-789" },
    timeoutMsg: "naming from the panel never added the signature's connection",
  });
  await waitForGhosts(browser, [`${JITA}/JKL-012`]);
  await unknownPanel.waitForExist({ reverse: true, timeoutMsg: "the resolved ghost's panel stayed" });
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
