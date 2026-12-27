// #588 (spec #585): each wormhole of a system is one line in the System
// panel's Wormholes section, and pressing it opens its fields under it. The
// rules for which row is open are unit tested (openRow.test.ts); this is what
// a member sees, and where focus goes.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  connectionId,
  createMap,
  leadToFromRow,
  openLeadsTo,
  openWormhole,
  pressesLikeMacWebKit,
  resetPanelWidth,
  restoringSettings,
  searchAndPick,
  setTextSize,
  signatureLine,
  signatureRow,
  waitForConnection,
  waitForGhosts,
  waitForLeadsTo,
  waitForNotice,
  waitForPanel,
  waitForText,
  waitUntil,
  wormholeButton,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;
const SIGNATURES = "aside section[aria-label=Signatures]";

/** Runs one of Rust's commands on the active map, as another control or
 * member would. */
function invoke(browser, command, args) {
  return browser.execute(
    async (command, args) => {
      const { invoke } = window.__TAURI_INTERNALS__;
      const { active_map: mapId } = await invoke("get_installation");
      await invoke(command, { mapId, ...args });
    },
    command,
    args,
  );
}

/** Creates a map with Jita as home, selected, and pastes `scan` there. */
async function startWith(browser, name, scan) {
  await createMap(browser, name);
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  await paste(browser, scan);
}

/** Waits until the section lists exactly these: headings and sig IDs. */
async function waitForSections(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(
        (s) => [...document.querySelectorAll(`${s} :is(li h4, li strong)`)].map((e) => e.textContent.trim()),
        SIGNATURES,
      );
      return last.join() === want.join();
    },
    () => `the sections never were ${want}; last: ${last}`,
  );
}

/** Waits until a wormhole's line says this. Read from the page, as WebDriver
 * leaves a name out that may be cut off. */
async function waitForLine(browser, sig, pattern) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute((el) => el.innerText.replace(/\s+/g, " ").trim(), await wormholeButton(browser, sig));
      return pattern.test(last);
    },
    () => `${sig}'s line never matched ${pattern}; last: "${last}"`,
  );
}

/** The sig IDs of the rows that are open. */
const openRows = (browser) =>
  browser.execute(
    (s) =>
      [...document.querySelectorAll(`${s} button.line[aria-expanded=true] strong`)].map((e) => e.textContent.trim()),
    SIGNATURES,
  );

async function waitForOpen(browser, ...want) {
  let last;
  await waitUntil(
    browser,
    async () => (last = await openRows(browser)).join() === want.join(),
    () => `the open row was never ${want.join() || "none"}; last: ${last.join() || "none"}`,
  );
}

/** What has focus: "row ABC-123" for a wormhole's button, or else the
 * control's label or text. */
function focused(browser) {
  return browser.execute(() => {
    const el = document.activeElement;
    if (el === null || el === document.body) return "body";
    if (el.matches("button.line")) return `row ${el.querySelector("strong").textContent.trim()}`;
    return (
      el.getAttribute("aria-label") ??
      el.closest("label")?.querySelector(".label")?.textContent.trim() ??
      el.textContent.trim()
    );
  });
}

async function waitForFocus(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () => (last = await focused(browser)) === want,
    () => `focus never went to ${want}; last: ${last}`,
  );
}

/** Waits until the map outlines exactly these connections and systems. */
async function waitForOutline(browser, ...want) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(() =>
        [...document.querySelectorAll(":is(.svelte-flow__edge, .svelte-flow__node).outlined")].map((e) => e.dataset.id),
      );
      return last.sort().join() === want.sort().join();
    },
    () => `the map never outlined ${want.join() || "nothing"}; last: ${last}`,
  );
}

/** Waits until the map does, or doesn't, show a removal asked about. */
function waitForRemovalShown(browser, shown) {
  return browser.waitUntil(
    async () => (await browser.execute(() => document.querySelector(".svelte-flow__edge.removing") !== null)) === shown,
    { timeoutMsg: `the map ${shown ? "never showed" : "kept showing"} what the removal takes` },
  );
}

const focusOn = (browser, element) => browser.execute((el) => el.focus(), element);
const nameField = async (browser, sig) => (await signatureRow(browser, sig)).$(".field input");

appTest("a wormhole's row opens onto its fields, one at a time", "wormhole-rows", async (app, browser) => {
  await startWith(browser, "Rows", FULL_SCAN + wormholeScan("GHI-789"));
  await waitForSections(browser, ["Unknown (1)", "DEF-456", "Wormholes (2)", "ABC-123", "GHI-789"]);
  await waitForText(browser, await browser.$(`${SIGNATURES} h3`), /^Signatures \(3\)$/);
  assert.deepEqual(await openRows(browser), [], "a row is open when the panel opens");
  await resetPanelWidth(browser);
  await app.shot("closed");

  // By keyboard: Enter opens it, and focus stays on its button.
  await focusOn(browser, await wormholeButton(browser, "ABC-123"));
  await browser.keys("Enter");
  await waitForOpen(browser, "ABC-123");
  assert.equal(await focused(browser), "row ABC-123");
  await browser.keys("Tab");
  assert.equal(await focused(browser), "Leads to", "Tab didn't go into the row");
  await app.shot("opened");

  // Another row opens in its place, once the name being edited in it has
  // committed.
  await (await nameField(browser, "ABC-123")).setValue("Big hole");
  await (await wormholeButton(browser, "GHI-789")).click();
  await waitForOpen(browser, "GHI-789");
  await openWormhole(browser, "ABC-123");
  await browser.waitUntil(async () => (await (await nameField(browser, "ABC-123")).getValue()) === "Big hole", {
    timeoutMsg: "opening another row lost the name being edited",
  });

  // Esc in a changed name puts it back; the next closes the row, with focus
  // on its button, and the one after that the panel.
  await (await nameField(browser, "ABC-123")).setValue("Typo");
  await browser.keys("Escape");
  await waitForOpen(browser, "ABC-123");
  await browser.keys("Escape");
  await waitForOpen(browser);
  await waitForFocus(browser, "row ABC-123");
  await waitForPanel(browser, "System Jita");
  await browser.keys("Escape");
  await waitForPanel(browser, null);
});

appTest("a wormhole's row stays open with a name that didn't commit", "wormhole-row-refused", async (app, browser) => {
  await startWith(browser, "Refused", wormholeScan("ABC-123"));
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  // XYZ-999 is in the view but not in Rust, as when a peer has just removed
  // it: Rust refuses its name.
  await browser.execute(async (jita) => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const { map } = await invoke("get_active_map_view");
    const withGone = (list) => [...list, { ...list.find((s) => s.sig_id === "ABC-123"), sig_id: "XYZ-999" }];
    const payload = {
      map: {
        ...map,
        systems: map.systems.map((s) => (s.id === jita ? { ...s, signatures: withGone(s.signatures) } : s)),
        unknowns: withGone(map.unknowns),
      },
    };
    await invoke("plugin:event|emit", { event: "active-map-view", payload });
  }, JITA);
  await waitForSections(browser, ["Wormholes (2)", "ABC-123", "XYZ-999"]);

  const row = await openWormhole(browser, "XYZ-999");
  await (await nameField(browser, "XYZ-999")).setValue("Mine");
  await (await wormholeButton(browser, "ABC-123")).click();
  const refusal = await row.$("[role=group] .failure");
  await waitForText(browser, refusal, /XYZ-999/);
  await waitForOpen(browser, "XYZ-999");
  assert.equal(await (await nameField(browser, "XYZ-999")).getValue(), "Mine");
  await app.shot("refused");
  // Nor does it close by its own button. Esc puts the old name back, and then
  // closes it.
  await (await wormholeButton(browser, "XYZ-999")).click();
  await browser.pause(300);
  assert.deepEqual(await openRows(browser), ["XYZ-999"]);
  await focusOn(browser, await nameField(browser, "XYZ-999"));
  await browser.keys("Escape");
  await waitForText(browser, row, /^(?![\s\S]*isn't)/);
  await browser.keys("Escape");
  await waitForOpen(browser);
  await waitForFocus(browser, "row XYZ-999");
});

appTest("a wormhole's row stays open as where it leads changes", "wormhole-row-leads", async (app, browser) => {
  await startWith(browser, "Leads", wormholeScan("ABC-123", "GHI-789"));
  await waitForSections(browser, ["Wormholes (2)", "ABC-123", "GHI-789"]);
  await waitForLine(browser, "ABC-123", /^ABC-123 — \?$/);

  // Named: the search gives way to the system, and focus goes to Change.
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForLeadsTo(browser, "ABC-123", "J214534");
  await waitForOpen(browser, "ABC-123");
  await waitForFocus(browser, "Change");
  await waitForConnection(browser, JITA, J214534, { via: { system: JITA, sig: "ABC-123" } });
  await app.shot("named");

  // Its connection and far system are outlined while it has focus.
  const outlineIs = (...want) => waitForOutline(browser, ...want);
  const id = connectionId(JITA, J214534, { system: JITA, sig: "ABC-123" });
  const title = await browser.$("aside h2");
  await title.moveTo(); // Off the row, where the pointer picked the system.
  await focusOn(browser, await wormholeButton(browser, "GHI-789"));
  await outlineIs();
  await focusOn(browser, await wormholeButton(browser, "ABC-123"));
  await outlineIs(id, String(J214534));
  await focusOn(browser, await wormholeButton(browser, "GHI-789"));
  await outlineIs();
  await (await wormholeButton(browser, "ABC-123")).moveTo();
  await outlineIs(id, String(J214534));

  // Change puts the search in its place, with focus; Esc goes back.
  await focusOn(browser, await (await signatureRow(browser, "ABC-123")).$("button=Change"));
  await browser.keys("Enter");
  await waitForFocus(browser, "Leads to");
  // The search lists what it offers at once, and Esc closes that list first.
  await browser.waitUntil(
    async () => {
      await browser.keys("Escape");
      return (await focused(browser)) === "Change";
    },
    { timeoutMsg: "Esc never put Change back" },
  );
  await waitForOpen(browser, "ABC-123");

  // Set back to unknown: the cascade removal's question takes the search's
  // place, and then the search stays, with focus.
  await openLeadsTo(browser, "ABC-123");
  const row = await signatureRow(browser, "ABC-123");
  await (await row.$("button=Unknown")).click();
  const question = await row.$(".ask[role=group]");
  await question.waitForDisplayed();
  await (await question.$("button=Set back to unknown")).click();
  await waitForLeadsTo(browser, "ABC-123", "?");
  await waitForGhosts(browser, [`${JITA}/ABC-123`, `${JITA}/GHI-789`]);
  await waitForOpen(browser, "ABC-123");
  await waitForFocus(browser, "Leads to");
  await app.shot("unknown-again");

  // Named again, and changed.
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForLeadsTo(browser, "ABC-123", "J214534");
  await leadToFromRow(browser, "ABC-123", "Amarr");
  await question.waitForDisplayed();
  await (await question.$("button=Point at Amarr")).click();
  await waitForLeadsTo(browser, "ABC-123", "Amarr");
  await waitForOpen(browser, "ABC-123");
  await waitForFocus(browser, "Change");
});

appTest("a connection with no signature is listed, and claims one in its row", "wormhole-row-claims", async (app, browser) => {
  await createMap(browser, "Claims");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  await searchAndPick(browser, "Connect to a system", "J214534", await browser.$("aside"));
  await waitForConnection(browser, JITA, J214534);
  await waitForSections(browser, ["Wormholes (1)", "no sig"]);
  await paste(browser, wormholeScan("ABC-123", "GHI-789"));
  await waitForSections(browser, ["Wormholes (3)", "no sig", "ABC-123", "GHI-789"]);
  await waitForText(browser, await browser.$(`${SIGNATURES} h3`), /^Signatures \(2\)$/);
  await waitForLine(browser, "no sig", /^no sig — C1 J214534 M$/);
  await resetPanelWidth(browser);

  const bare = connectionId(JITA, J214534);
  await focusOn(browser, await wormholeButton(browser, "GHI-789"));
  await waitForOutline(browser);
  await focusOn(browser, await wormholeButton(browser, "no sig"));
  await waitForOutline(browser, bare, String(J214534));
  await focusOn(browser, await wormholeButton(browser, "GHI-789"));
  await waitForOutline(browser);
  await (await wormholeButton(browser, "no sig")).moveTo();
  await waitForOutline(browser, bare, String(J214534));

  // Opened, it says where it leads. That can't be changed, and there is no
  // signature to name.
  const fields = await (await openWormhole(browser, "no sig")).$("[role=group]");
  const pick = await fields.$("select[aria-label='Signature on this side']");
  assert.equal(await pick.getValue(), "");
  assert.match(await fields.getText(), /Leads to\s+C1\s+J214534/);
  assert.doesNotMatch(await fields.getText(), /Change|Name|Kind/);
  await app.shot("no-signature");

  // Its removal asks in the button's place, as the Connection panel's does.
  await focusOn(browser, await fields.$("button=Remove…"));
  await browser.keys("Enter");
  const question = await fields.$(".ask[role=group]");
  await question.waitForDisplayed();
  await waitForText(browser, question, /Remove /);
  assert.equal(await (await fields.$("button=Remove…")).isExisting(), false, "Remove… stayed");
  await waitForFocus(browser, "Cancel");
  await app.shot("asking");
  await browser.keys("Escape");
  await question.waitForExist({ reverse: true });
  await waitForFocus(browser, "Remove…");

  // A claim takes the question away, and the removal it showed on the map.
  await browser.keys("Enter");
  await question.waitForDisplayed();
  await waitForRemovalShown(browser, true);
  await focusOn(browser, pick);
  await pick.selectByVisibleText("ABC-123");
  await waitForSections(browser, ["Wormholes (2)", "ABC-123", "GHI-789"]);
  await waitForGhosts(browser, [`${JITA}/GHI-789`]);
  await waitForOpen(browser, "ABC-123");
  await waitForFocus(browser, "Signature on this side");
  await question.waitForExist({ reverse: true });
  await waitForRemovalShown(browser, false);
  assert.equal(await pick.getValue(), "ABC-123", "the picker was made anew");
  await app.shot("claimed");

  // Another one, which has a row already; then none again.
  await pick.selectByVisibleText("GHI-789");
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  await waitForOpen(browser, "GHI-789");
  await waitForLine(browser, "GHI-789", /J214534 M$/);
  await waitForLine(browser, "ABC-123", /\?$/);
  await waitForFocus(browser, "Signature on this side");
  await pick.selectByVisibleText("none");
  await waitForSections(browser, ["Wormholes (3)", "no sig", "ABC-123", "GHI-789"]);
  await waitForOpen(browser, "no sig");
  await waitForFocus(browser, "Signature on this side");

  // A refused pick goes back: XYZ-999 is gone, as when a peer has just
  // removed it.
  await browser.execute((el) => el.append(new Option("XYZ-999", "XYZ-999")), pick);
  await pick.selectByVisibleText("XYZ-999");
  await waitForNotice(browser, "signature XYZ-999 isn't in system");
  await browser.waitUntil(async () => (await pick.getValue()) === "", {
    timeoutMsg: "the picker kept showing the refused signature",
  });
  await waitForOpen(browser, "no sig");

  // Collapsed with no signature, it goes last.
  await invoke(browser, "mark_collapsed", { connection: bare });
  await waitForSections(browser, ["Wormholes (3)", "ABC-123", "GHI-789", "no sig"]);
  await waitForOpen(browser, "no sig");

  // Removed: the row goes, and focus to the one before it.
  await focusOn(browser, await fields.$("button=Remove…"));
  await browser.keys("Enter");
  await question.waitForDisplayed();
  await (await question.$("button=Remove")).click();
  await waitForConnection(browser, JITA, J214534, { gone: true });
  await waitForSections(browser, ["Wormholes (2)", "ABC-123", "GHI-789"]);
  await waitForOpen(browser);
  await waitForFocus(browser, "row GHI-789");
});

appTest("a wormhole's row follows a switch of its founding signature", "wormhole-row-switch", async (app, browser) => {
  await startWith(browser, "Switch", wormholeScan("ABC-123", "GHI-789"));
  await waitForSections(browser, ["Wormholes (2)", "ABC-123", "GHI-789"]);
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForLeadsTo(browser, "ABC-123", "J214534");
  await waitForOpen(browser, "ABC-123");
  const pick = await (await signatureRow(browser, "ABC-123")).$("select[aria-label='Signature on this side']");
  await focusOn(browser, pick);

  // The other signature founds the connection that takes its place.
  await pick.selectByVisibleText("GHI-789");
  await waitForConnection(browser, JITA, J214534, { via: { system: JITA, sig: "GHI-789" } });
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  await waitForSections(browser, ["Wormholes (2)", "ABC-123", "GHI-789"]);
  await waitForOpen(browser, "GHI-789");
  await waitForLine(browser, "GHI-789", /J214534 M$/);
  await waitForFocus(browser, "Signature on this side");
  assert.equal(await pick.getValue(), "GHI-789", "the picker was made anew");
  // So does the outline, though neither focus nor the pointer moved.
  await waitForOutline(browser, connectionId(JITA, J214534, { system: JITA, sig: "GHI-789" }), String(J214534));
  await app.shot("switched");

  // To none: the pair's bare connection.
  await pick.selectByVisibleText("none");
  await waitForConnection(browser, JITA, J214534);
  await waitForSections(browser, ["Wormholes (3)", "no sig", "ABC-123", "GHI-789"]);
  await waitForOpen(browser, "no sig");
  await waitForFocus(browser, "Signature on this side");
  await waitForOutline(browser, connectionId(JITA, J214534), String(J214534));
  await app.shot("switched-to-none");

  // Every row still opens by its own button.
  await openWormhole(browser, "ABC-123");
  await waitForOpen(browser, "ABC-123");
  await openWormhole(browser, "GHI-789");
  await waitForOpen(browser, "GHI-789");
});

appTest("a wormhole's row goes with its wormhole, and only then", "wormhole-row-leaves", async (app, browser) => {
  await startWith(browser, "Leaves", wormholeScan("ABC-123", "GHI-789", "JKL-012"));
  await waitForSections(browser, ["Wormholes (3)", "ABC-123", "GHI-789", "JKL-012"]);
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForLeadsTo(browser, "ABC-123", "J214534");

  /** Picks `kind` in the opened row, by keyboard so focus is in it. */
  async function pickKind(sig, kind) {
    const row = await openWormhole(browser, sig);
    await focusOn(browser, await row.$(".kind-toggle"));
    await browser.keys("Enter");
    const option = await row.$(`.//*[@role="menu"]//button[normalize-space(.)="${kind}"]`);
    await option.waitForDisplayed();
    await focusOn(browser, option);
    await browser.keys("Enter");
  }

  // Claimed, it stays under Wormholes whatever its kind, and nowhere else.
  await pickKind("ABC-123", "Gas");
  await waitForFocus(browser, "Kind of ABC-123: Gas");
  await waitForSections(browser, ["Wormholes (3)", "ABC-123", "GHI-789", "JKL-012"]);
  await waitForOpen(browser, "ABC-123");

  // Unclaimed, it is a gas site's, and focus goes to the next wormhole.
  await openLeadsTo(browser, "ABC-123");
  const row = await signatureRow(browser, "ABC-123");
  await (await row.$("button=Unknown")).click();
  await (await row.$("button=Set back to unknown")).click();
  await waitForSections(browser, ["Wormholes (2)", "GHI-789", "JKL-012", "Other Signatures (1)", "ABC-123"]);
  await waitForOpen(browser);
  await waitForFocus(browser, "row GHI-789");
  await app.shot("gas");

  // A peer's change takes it the same way, and a name being typed in it is
  // committed.
  await openWormhole(browser, "GHI-789");
  await (await nameField(browser, "GHI-789")).setValue("Typed");
  await invoke(browser, "set_signature_kind", {
    systemId: JITA,
    sigId: "GHI-789",
    scanGroup: "Signature",
    group: "Relic",
  });
  await waitForSections(browser, ["Wormholes (1)", "JKL-012", "Other Signatures (2)", "ABC-123", "GHI-789"]);
  await waitForOpen(browser);
  await waitForFocus(browser, "row JKL-012");
  await browser.waitUntil(async () => (await (await nameField(browser, "GHI-789")).getValue()) === "Typed", {
    timeoutMsg: "the name being typed was lost with the row",
  });

  // A press that leaves focus on body moves it on too: with no wormhole
  // left, to the heading.
  await pressesLikeMacWebKit(browser);
  await (await (await openWormhole(browser, "JKL-012")).$("button=Remove")).click();
  await waitForSections(browser, ["Other Signatures (2)", "ABC-123", "GHI-789"]);
  await waitForFocus(browser, "Signatures (2)");
});

appTest("a claimed signature's removal asks in its row", "wormhole-row-removal", async (app, browser) => {
  await startWith(browser, "Removal", wormholeScan("ABC-123", "GHI-789"));
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForLeadsTo(browser, "ABC-123", "J214534");
  const row = await openWormhole(browser, "ABC-123");
  await focusOn(browser, await row.$("button=Remove"));
  await browser.keys("Enter");
  const question = await row.$(".ask[role=group]");
  await question.waitForDisplayed();
  assert.equal(await (await row.$("button[aria-label='Remove ABC-123']")).isExisting(), false, "Remove stayed");
  await waitForFocus(browser, "Cancel");
  await app.shot("asking");
  // Esc cancels the question alone.
  await browser.keys("Escape");
  await question.waitForExist({ reverse: true });
  await waitForFocus(browser, "Remove ABC-123");
  await waitForOpen(browser, "ABC-123");

  await browser.keys("Enter");
  await question.waitForDisplayed();
  await waitForFocus(browser, "Cancel");
  await browser.keys("Tab");
  await waitForFocus(browser, "Remove");
  await browser.keys("Enter");
  await waitForSections(browser, ["Wormholes (1)", "GHI-789"]);
  await waitForFocus(browser, "row GHI-789");
});

appTest("a wormhole's line says its state, and an open row lets the panel go", "wormhole-row-state", async (app, browser) => {
  await startWith(browser, "States", wormholeScan("ABC-123", "GHI-789"));
  await searchAndPick(browser, "Pin a system", "Amarr");
  await waitForSections(browser, ["Wormholes (2)", "ABC-123", "GHI-789"]);
  await resetPanelWidth(browser);
  await leadToFromRow(browser, "ABC-123", "J214534");
  await waitForLeadsTo(browser, "ABC-123", "J214534");
  const connection = connectionId(JITA, J214534, { system: JITA, sig: "ABC-123" });

  // An N110 leads from a C1 to high sec, so its other end is a K162. It is
  // M; EOL 4h, seen just now.
  await invoke(browser, "set_hole_type", { connection, systemId: J214534, holeType: "N110" });
  await invoke(browser, "report_eol", { connection, stage: "Eol4h" });
  await invoke(browser, "report_mass", { connection, mass: "Reduced" });
  const abc = await wormholeButton(browser, "ABC-123");
  await waitForLine(browser, "ABC-123", /^ABC-123 K162 C1 J214534 M · (4h|3h) · <50%$/);
  assert.equal(await (await abc.$(".type i.inferred")).getText(), "K162");
  assert.match(await (await abc.$(".life-eol4h")).getAttribute("title"), /^EOL · [34]h \d\dm · reduced$/);
  const line = await signatureLine(browser, "ABC-123");
  assert.ok(line.oneLine, "the row isn't one line");

  // An unknown system's: its class, and a "?" for its name.
  await invoke(browser, "set_signature_hole", { systemId: JITA, sigId: "GHI-789", holeType: "O128" });
  await invoke(browser, "report_signature_eol", { systemId: JITA, sigId: "GHI-789", stage: "Eol1h" });
  await waitForLine(browser, "GHI-789", /^GHI-789 O128 C4 \? \S+ · (1h|59m)$/);
  await app.shot("states");
  // Cleared there: its button goes, and focus to the row's.
  const row = await openWormhole(browser, "GHI-789");
  await focusOn(browser, await row.$("button=Clear EOL"));
  await browser.keys("Enter");
  await waitForLine(browser, "GHI-789", /^GHI-789 O128 C4 \? \S+$/);
  await waitForFocus(browser, "row GHI-789");

  await invoke(browser, "mark_collapsed", { connection });
  await waitForText(browser, await abc.$(".state"), /collapsed$/);
  assert.ok(Number((await (await abc.$("strong")).getCSSProperty("opacity")).value) < 1, "it isn't dimmed");

  // Your character jumps: with no field being edited in the open row, the
  // panel follows. Pushed as Rust does, as no character is logged in.
  await waitForOpen(browser, "GHI-789");
  await browser.execute(async (selected) => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const { map } = await invoke("get_active_map_view");
    await invoke("plugin:event|emit", { event: "active-map-view", payload: { map: { ...map, selected } } });
  }, AMARR);
  await waitForPanel(browser, "System Amarr");
});

appTest("in a narrow panel a wormhole takes two lines, and only its system is cut off", "wormhole-row-narrow", async (app, browser) => {
  await restoringSettings(app, async () => {
    await startWith(browser, "Narrow", wormholeScan("ABC-123"));
    await leadToFromRow(browser, "ABC-123", "J214534");
    await waitForLeadsTo(browser, "ABC-123", "J214534");
    const connection = connectionId(JITA, J214534, { system: JITA, sig: "ABC-123" });
    await invoke(browser, "set_hole_type", { connection, systemId: J214534, holeType: "N110" });
    await invoke(browser, "report_eol", { connection, stage: "Eol4h" });
    await invoke(browser, "report_mass", { connection, mass: "Reduced" });
    await waitForLine(browser, "ABC-123", /<50%$/);
    await browser.execute(() => {
      const edge = document.querySelector("[role=separator][aria-label='Resize panel']");
      for (let i = 0; i < 40; i++) edge.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    });
    await setTextSize(browser, 200);
    const measure = () =>
      browser.execute((line) => {
        const at = (selector) => line.querySelector(selector).getBoundingClientRect();
        const cut = [...line.querySelectorAll("*")].filter((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== "inline");
        return {
          panel: Math.round(document.querySelector("aside").getBoundingClientRect().width),
          twoLines:
            at(".to").top >= at("strong").bottom - 1 &&
            at(".state").top >= at("strong").bottom - 1 &&
            at(".state").bottom <= at("strong").bottom + 2 * at("strong").height,
          besideType: Math.abs(at(".type").top - at("strong").top) < 10,
          inside: [...line.children].every((e) => e.getBoundingClientRect().right <= line.getBoundingClientRect().right + 1),
          cut: cut.map((e) => e.className.split(" ")[0]).filter((c) => c !== "name"),
        };
      }, wormholeLine);
    const wormholeLine = await wormholeButton(browser, "ABC-123");
    await browser.waitUntil(async () => (await measure()).panel === 240, { timeoutMsg: "the panel never was at its narrowest" });
    assert.deepEqual(await measure(), { panel: 240, twoLines: true, besideType: true, inside: true, cut: [] });
    await browser.execute((line) => line.scrollIntoView(), wormholeLine);
    await browser.pause(300); // The screenshot shows what is painted.
    await app.shot("two-lines");
    await setTextSize(browser, 100);
    await resetPanelWidth(browser);
  });
});
