// #590 (spec #585 W15, W16, W21, W23): a wormhole's opened row sets the hole
// type on both of its sides, and claims the signature on the far one. The
// warnings about a side show under it.

import { appTest } from "../lib/harness.js";
import { paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  connectionId,
  createMap,
  cutOff,
  fitView,
  focusOn,
  invoke,
  leadToFromRow,
  openWormhole,
  resetPanelWidth,
  restoringSettings,
  searchAndPick,
  setTextSize,
  signatureRow,
  waitForCard,
  waitForConnection,
  waitForFocus,
  waitForLeadsTo,
  waitForLine,
  waitForMarks,
  waitForPanel,
  waitForText,
  waitUntil,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
/** A C2 whose static is a B274 to high-sec. */
const J164417 = 31000355;
const VIA = { system: JITA, sig: "ABC-123" };

/** Creates a map with Jita as home, selected, and its wormhole ABC-123. */
async function startWithHole(browser, name) {
  await createMap(browser, name);
  await addHome(browser, "Jita", JITA);
  await select(browser, "Jita", JITA);
  await paste(browser, wormholeScan("ABC-123"));
  await openWormhole(browser, "ABC-123");
  await resetPanelWidth(browser);
}

/** Selects a system by its card. */
async function select(browser, name, id) {
  await (await waitForCard(browser, id)).click();
  await waitForPanel(browser, `System ${name}`);
}

/** Leads ABC-123 to the C2, and returns the connection's ID. */
async function connect(browser) {
  await leadToFromRow(browser, "ABC-123", "J164417");
  await waitForLeadsTo(browser, "ABC-123", "J164417");
  await fitView(browser);
  return connectionId(JITA, J164417, VIA);
}

/** The control with this name in the opened row. */
const control = (browser, name) =>
  browser.execute(
    (name) =>
      [...document.querySelectorAll("aside .opened :is(input, select, button)")].find(
        (el) => (el.getAttribute("aria-label") ?? el.closest("label")?.textContent.trim() ?? el.textContent.trim()) === name,
      ),
    name,
  );
const NEAR = "Hole type on this side";
const FAR = "Hole type on the far side";
const FAR_SIG = "Signature on the far side";

/** Types a hole type in the field `name`, and commits it with Enter. */
async function setType(browser, name, code) {
  await type(browser, name, code);
  await browser.keys("Enter");
}

/** Replaces what is in the field `name`, as you type. */
async function type(browser, name, text) {
  await focusOn(browser, await control(browser, name));
  await browser.execute(() => document.activeElement.select());
  await browser.keys(text === "" ? "Delete" : [...text]);
}

/** Waits until the field `name` shows `value`, or else this placeholder. */
async function waitForType(browser, name, value, placeholder) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute((el) => el && [el.value, el.placeholder], await control(browser, name));
      return last?.[0] === value && (placeholder === undefined || last[1] === placeholder);
    },
    () => `${name} never was “${value}” (${placeholder}); last: ${last}`,
  );
}

/** What each side of the opened row warns of, without the ⚠. */
function warnings(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll("aside .opened .side")].map((side) =>
      [...side.querySelectorAll("[role=alert]")].map((w) => w.textContent.replace(/⚠|\s+/g, " ").trim()),
    ),
  );
}

async function waitForWarnings(browser, ...want) {
  let last;
  await waitUntil(
    browser,
    async () => JSON.stringify((last = await warnings(browser))) === JSON.stringify(want),
    () => `the sides never warned ${JSON.stringify(want)}; last: ${JSON.stringify(last)}`,
  );
}

/** Pushes the map's view with the system `selected`, as Rust does when your
 * character jumps. With `farSignature`, the one connection's end elsewhere
 * claims that, and another connection claims it and the signature here too. */
function pushView(browser, selected, farSignature = null) {
  return browser.execute(
    async (selected, farSignature) => {
      const { invoke } = window.__TAURI_INTERNALS__;
      const { map } = await invoke("get_active_map_view");
      map.selected = selected;
      if (farSignature !== null) {
        const [line] = map.connections;
        for (const end of [line.a_wormhole, line.b_wormhole]) {
          end.conflict = true;
          if (end.system !== selected) end.sig_id = farSignature;
        }
      }
      await invoke("plugin:event|emit", { event: "active-map-view", payload: { map } });
    },
    selected,
    farSignature,
  );
}

appTest("a wormhole's row sets both hole types and claims the far signature", "wormhole-sides", async (app, browser) => {
  await startWithHole(browser, "Sides");

  // An unknown system: a possible type takes the place of what is typed. The
  // line never shows the typed one, so only the pick was written.
  await waitForType(browser, NEAR, "", "Hole type");
  assert.equal(await control(browser, FAR), null, "an unknown system has a far side");
  await browser.execute((line) => {
    window.typesShown = [];
    new MutationObserver(() => window.typesShown.push(line.querySelector(".type").textContent)).observe(line, {
      subtree: true,
      childList: true,
      characterData: true,
    });
  }, await (await signatureRow(browser, "ABC-123")).$("button.line"));
  await type(browser, NEAR, "Q9");
  const chip = await browser.$("aside .opened .chips .chip");
  const picked = (await chip.getText()).replace("★", "");
  await chip.click();
  await waitForType(browser, NEAR, picked);
  await waitForLine(browser, "ABC-123", new RegExp(`^ABC-123 ${picked} `));
  assert.ok(!(await browser.execute(() => window.typesShown)).includes("Q9"), "the typed text was written too");
  await app.shot("unknown");
  await setType(browser, NEAR, "");
  await waitForLine(browser, "ABC-123", /^ABC-123 — \?$/);
  await waitForType(browser, NEAR, "", "Hole type");

  // Named, it has a far side. That side's type gives this one's.
  const connection = await connect(browser);
  await waitForType(browser, FAR, "", "Hole type");
  await setType(browser, FAR, "B274");
  await waitForLine(browser, "ABC-123", /^ABC-123 K162 C2 J164417 L$/);
  await waitForType(browser, FAR, "B274");
  await waitForFocus(browser, FAR);
  await waitForType(browser, NEAR, "", "K162");
  await app.shot("both-sides");

  // Set and cleared here too, though the far side's stays.
  await setType(browser, NEAR, "K162");
  await waitForType(browser, NEAR, "K162", "Hole type");
  // An entered type's facts: a K162's are those of the other end's.
  await waitForText(browser, await browser.$("aside .opened .facts"), /^24h · 2B kg · jump 375M kg \(L\) · to /);
  await setType(browser, NEAR, "");
  await waitForType(browser, NEAR, "", "K162");
  await waitForType(browser, FAR, "B274");

  // A peer's change shows on the field while you type in it.
  await type(browser, NEAR, "Q9");
  await invoke(browser, "set_hole_type", { connection, systemId: JITA, holeType: "K162" });
  const note = await browser.$("aside .opened .peer");
  await waitForText(browser, note, /A peer changed this to “K162”/);
  await (await note.$("button=Use theirs")).click();
  await waitForType(browser, NEAR, "K162");

  // The far system's signatures are offered once it has some.
  await select(browser, "J164417", J164417);
  await paste(browser, wormholeScan("YYY-888", "ZZZ-999"));
  await signatureRow(browser, "ZZZ-999").then((row) => row.waitForExist());
  await select(browser, "Jita", JITA);
  await openWormhole(browser, "ABC-123");
  const pick = await browser.$(await control(browser, FAR_SIG));
  await focusOn(browser, pick);
  await pick.selectByVisibleText("ZZZ-999");
  await waitUntil(browser, async () => (await pick.getValue()) === "ZZZ-999", () => "ZZZ-999 never was claimed");
  await waitForFocus(browser, FAR_SIG);
  await waitForType(browser, FAR, "B274");
  await waitForConnection(browser, JITA, J164417, { via: VIA });
  await app.shot("claimed");

  // The other side's row says the same, from there.
  await select(browser, "J164417", J164417);
  await waitForLine(browser, "ZZZ-999", /^ZZZ-999 B274 \S+ Jita L$/);
});

appTest("a wormhole's row stays open as its far side's founding signature is switched", "wormhole-sides-switch", async (app, browser) => {
  await createMap(browser, "Switch");
  await addHome(browser, "Jita", JITA);
  await searchAndPick(browser, "Add a home", "J164417");
  await select(browser, "J164417", J164417);
  await paste(browser, wormholeScan("YYY-888", "ZZZ-999"));
  await leadToFromRow(browser, "YYY-888", "Jita");
  await waitForLeadsTo(browser, "YYY-888", "Jita");
  await fitView(browser);

  // From Jita, where no signature is known for it.
  await select(browser, "Jita", JITA);
  await openWormhole(browser, "no sig");
  await setType(browser, NEAR, "K162");
  await waitForLine(browser, "no sig", /^no sig K162 C2 J164417/);
  const pick = await browser.$(await control(browser, FAR_SIG));
  assert.equal(await pick.getValue(), "YYY-888");
  await focusOn(browser, pick);
  await pick.selectByVisibleText("ZZZ-999");
  await waitForConnection(browser, JITA, J164417, { via: { system: J164417, sig: "ZZZ-999" } });
  await waitUntil(browser, async () => (await pick.getValue()) === "ZZZ-999", () => "the picker was made anew");
  await waitForFocus(browser, FAR_SIG);
  // And the map outlines the connection that took its place.
  const replaced = connectionId(JITA, J164417, { system: J164417, sig: "ZZZ-999" });
  await waitUntil(
    browser,
    () =>
      browser.execute(
        (id) => document.querySelector(`.svelte-flow__edge.outlined`)?.dataset.id === id,
        replaced,
      ),
    () => "the outline didn't follow",
  );
  await app.shot("switched");
});

appTest("a wormhole's row warns on the side a warning is about", "wormhole-sides-warnings", async (app, browser) => {
  await startWithHole(browser, "Warnings");
  await searchAndPick(browser, "Pin a system", "Amarr");
  await select(browser, "Jita", JITA);
  // Seen to lead to a C5 by hand, which a C2 isn't.
  await invoke(browser, "set_signature_class", { systemId: JITA, sigId: "ABC-123", targetClass: "C5" });
  await openWormhole(browser, "ABC-123");
  const connection = await connect(browser);
  // Under its field with a Clear, and on the closed row.
  const overridden = "Class was set to C5 by hand, but it is C2.";
  const near = `${overridden} Clear C5`;
  await waitForWarnings(browser, [near], []);
  await waitForMarks(browser, "ABC-123", { warned: overridden, missing: "Missing: type" });

  // No pair of types fits two B274s: said under both fields.
  await invoke(browser, "set_hole_type", { connection, systemId: J164417, holeType: "B274" });
  await setType(browser, NEAR, "B274");
  const none = "No hole type fits what is known.";
  await waitForWarnings(browser, [none, near], [none]);
  await waitForMarks(browser, "ABC-123", { warned: `${none} ${overridden}` });
  await app.shot("warnings");
  await setType(browser, NEAR, "");
  await waitForWarnings(browser, [near], []);
  await browser.$(await control(browser, "Clear C5")).click();
  await waitForWarnings(browser, [], []);
  await waitForMarks(browser, "ABC-123", {});

  // A hole type being typed holds the panel when your character jumps (rule
  // 6).
  await type(browser, NEAR, "K1");
  await pushView(browser, AMARR);
  await browser.pause(300);
  await waitForPanel(browser, "System Jita");
  // The first may only close the list of types; one puts the old value back.
  await browser.keys("Escape");
  await browser.keys("Escape");
  await waitForPanel(browser, "System Amarr");

  // The signatures are another connection's too, as when two members claim
  // them at once. The link shows the far one's row, in the far system.
  await pushView(browser, JITA, "ZZZ-999");
  await waitForPanel(browser, "System Jita");
  await openWormhole(browser, "ABC-123");
  const twice = (sig) => `${sig} is claimed by another connection too.`;
  await waitForWarnings(browser, [twice("ABC-123")], [`${twice("ZZZ-999")} Fix it on its row in J164417`]);
  await waitForMarks(browser, "ABC-123", { warned: `${twice("ABC-123")} ${twice("ZZZ-999")}` });
  await app.shot("far-conflict");
  await focusOn(browser, await control(browser, "Fix it on its row in J164417"));
  await browser.keys("Enter");
  await waitForPanel(browser, "System J164417");
  await waitForFocus(browser, "J164417");
});

appTest("at the panel's narrowest, with text at 200%, both sides fit", "wormhole-sides-narrow", async (app, browser) => {
  await restoringSettings(app, async () => {
    await startWithHole(browser, "Narrow");
    const connection = await connect(browser);
    await invoke(browser, "set_hole_type", { connection, systemId: J164417, holeType: "B274" });
    await waitForType(browser, NEAR, "", "K162");
    await browser.execute(() => {
      const edge = document.querySelector("[role=separator][aria-label='Resize panel']");
      for (let i = 0; i < 40; i++) edge.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    });
    await setTextSize(browser, 200);
    await waitUntil(
      browser,
      () => browser.execute(() => Math.round(document.querySelector("aside").getBoundingClientRect().width) === 240),
      () => "the panel never was at its narrowest",
    );
    assert.deepEqual(await cutOff(browser), []);
    await browser.execute(() => document.querySelector("aside .opened .side").scrollIntoView());
    await browser.pause(1500); // The screenshot shows what is painted.
    await app.shot("narrow");
    // Without what the far side says: every possible type, in chips.
    await invoke(browser, "set_hole_type", { connection, systemId: J164417, holeType: null });
    await waitForType(browser, NEAR, "", "Hole type");
    assert.deepEqual(await cutOff(browser), []);
    await setTextSize(browser, 100);
    await resetPanelWidth(browser);
  });
});
