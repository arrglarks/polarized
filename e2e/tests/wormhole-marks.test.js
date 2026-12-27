// #592 (spec #585 W9, W10, W22): a wormhole's closed row has a dot while
// something about it is still to fill in, and a ⚠ while its facts can't all be
// true. Which of them it has is unit tested (systemWormholes.test.ts); this is
// what a member sees, and how the marks go away.

import { appTest } from "../lib/harness.js";
import { paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  connectionId,
  createMap,
  invoke,
  leadToFromRow,
  openWormhole,
  pickKind,
  resetPanelWidth,
  signatureLine,
  signatureRow,
  waitForConnection,
  waitForFocus,
  waitForGhosts,
  waitForLeadsTo,
  waitForLine,
  waitForMarks,
  waitForPanel,
  waitForText,
  waitUntil,
} from "../lib/ui.js";

const JITA = 30000142;
/** A C1. */
const J214534 = 31000100;

/** Creates a map with Jita as home, selected, and wormholes `sigs` there. */
async function startWith(browser, name, ...sigs) {
  await createMap(browser, name);
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  await paste(browser, wormholeScan(...sigs));
  await waitForGhosts(browser, sigs.map((sig) => `${JITA}/${sig}`));
  await resetPanelWidth(browser);
}

/** Leads ABC-123 to J214534, and returns the connection's ID. */
async function connect(browser) {
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForLeadsTo(browser, "ABC-123", "J214534");
  return connectionId(JITA, J214534, { system: JITA, sig: "ABC-123" });
}

/** Waits until the one connection's label on the map says this. */
async function waitForLabel(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () =>
      (last = await browser.execute(
        () => document.querySelector(".connection-label")?.textContent.replace(/\s+/g, " ").trim() ?? null,
      )) === want,
    () => `the map's label never was ${want}; last: ${last}`,
  );
}

appTest("a wormhole's row marks what is still to fill in", "wormhole-missing", async (app, browser) => {
  await startWith(browser, "Missing", "ABC-123", "GHI-789");
  await waitForMarks(browser, "ABC-123", { missing: "Missing: type, system, size" });
  const connection = await connect(browser);
  await waitForMarks(browser, "ABC-123", { missing: "Missing: type" });
  await app.shot("missing");
  assert.ok((await signatureLine(browser, "GHI-789")).oneLine, "the dot isn't on the row's line");

  // The far signature counts once the far system has one to pick, until it
  // is claimed.
  await invoke(browser, "add_signature", {
    systemId: J214534,
    sigId: "ZZZ-999",
    scanGroup: "Signature",
    group: "Wormhole",
    name: null,
  });
  await waitForMarks(browser, "ABC-123", { missing: "Missing: type, far signature" });
  await invoke(browser, "claim_signature", { connection, systemId: J214534, sigId: "ZZZ-999" });
  await waitForMarks(browser, "ABC-123", { missing: "Missing: type" });

  // An N110 on the far side makes this one a K162: nothing is left.
  await invoke(browser, "set_hole_type", { connection, systemId: J214534, holeType: "N110" });
  await waitForMarks(browser, "ABC-123", {});
  await app.shot("filled-in");

  // Un-claimed here, it misses its signature, and its type went with that
  // (ADR 0010); collapsed, nothing.
  const pick = await (await openWormhole(browser, "ABC-123")).$("select[aria-label='Signature on this side']");
  await pick.selectByVisibleText("none");
  await waitForMarks(browser, "no sig", { missing: "Missing: signature, type" });
  await app.shot("no-signature");
  await invoke(browser, "mark_collapsed", { connection: connectionId(JITA, J214534) });
  await waitForLine(browser, "no sig", /collapsed$/);
  await waitForMarks(browser, "no sig", {});
});

appTest("a claimed signature that isn't a wormhole is warned about in its row", "wormhole-kind-warning", async (app, browser) => {
  await startWith(browser, "Kinds", "ABC-123");
  await connect(browser);
  await waitForLabel(browser, "M");
  await waitForMarks(browser, "ABC-123", { missing: "Missing: type" });

  const warned = "Its kind is Gas, but it leads to J214534.";
  await pickKind(browser, "ABC-123", "Gas");
  await waitForMarks(browser, "ABC-123", { warned, missing: "Missing: type" });
  const row = await signatureRow(browser, "ABC-123");
  const underKind = await row.$("[role=group] [role=alert]");
  await waitForText(browser, underKind, /Its kind is Gas, but it leads to J214534\./);
  const below = await browser.execute(
    (alert) => {
      const kind = alert.closest("[role=group]").querySelector(".kind-toggle").getBoundingClientRect();
      const box = alert.getBoundingClientRect();
      return box.top >= kind.bottom - 1 && Math.abs(box.left - kind.left) < 10;
    },
    underKind,
  );
  assert.ok(below, "the warning isn't under Kind");
  await waitForLabel(browser, "M"); // The map says nothing of it.
  await browser.pause(500); // The screenshot shows what is painted.
  await app.shot("gas");

  // Picking Wormhole ends it, and focus stays on the kind.
  await pickKind(browser, "ABC-123", "Wormhole");
  await waitForMarks(browser, "ABC-123", { missing: "Missing: type" });
  await underKind.waitForExist({ reverse: true });
  await waitForFocus(browser, "Kind of ABC-123: Wormhole");

  // So does taking the claim away: the signature is then a gas site's, and
  // the connection stays with none.
  await pickKind(browser, "ABC-123", "Gas");
  await waitForMarks(browser, "ABC-123", { warned, missing: "Missing: type" });
  await (await row.$("select[aria-label='Signature on this side']")).selectByVisibleText("none");
  await waitForConnection(browser, JITA, J214534);
  await waitForMarks(browser, "no sig", { missing: "Missing: signature, type" });
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(() =>
        [...document.querySelectorAll("section[aria-label=Signatures] :is(li h4, li strong)")].map((e) =>
          e.textContent.trim(),
        ),
      );
      return last.join() === "Wormholes (1),no sig,Other Signatures (1),ABC-123";
    },
    () => `ABC-123 never went to its own kind's section; last: ${last}`,
  );
  await app.shot("unclaimed");
});

appTest("a wormhole whose facts can't all be true says which in its row", "wormhole-warning", async (app, browser) => {
  await startWith(browser, "Warnings", "ABC-123", "GHI-789");
  // An H296 leads to a C5, and J214534 is a C1.
  const connection = await connect(browser);
  await invoke(browser, "set_hole_type", { connection, systemId: JITA, holeType: "H296" });
  await waitForMarks(browser, "ABC-123", { warned: "No hole type fits what is known." });
  // An O128 leads to a C4.
  await invoke(browser, "set_signature_class", { systemId: JITA, sigId: "GHI-789", targetClass: "C3" });
  await invoke(browser, "set_signature_hole", { systemId: JITA, sigId: "GHI-789", holeType: "O128" });
  await waitForMarks(browser, "GHI-789", {
    warned: "Class was set to C3 by hand, but it is C4.",
    missing: "Missing: system",
  });
  await app.shot("warnings");
});
