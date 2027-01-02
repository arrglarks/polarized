// #591 (spec #585 W21, W24 to W27): a wormhole's opened row sets its class,
// size, EOL and mass, and marks it collapsed. Size, EOL and mass are toggles:
// pressing one sets it, and pressing the one that is on clears it. The map's
// label and the row's own line follow.

import { appTest } from "../lib/harness.js";
import {
  assert,
  connectionId,
  cutOff,
  fitView,
  focused,
  invoke,
  leadToFromRow,
  narrowPanel,
  openDetails,
  resetPanelWidth,
  restoringSettings,
  searchAndPick,
  setTextSize,
  startInJita,
  startWithWormholes,
  waitForConnection,
  waitForFocus,
  waitForGhosts,
  waitForLabel,
  waitForLeadsTo,
  waitForLine,
  waitForText,
  waitUntil,
} from "../lib/ui.js";

const JITA = 30000142;
/** A C14: only an S877, which is L, leads there from high-sec. */
const SENTINEL_MZ = 31000001;

/** Leads ABC-123 to the C14, opens its row with the details, and returns the connection's ID. */
async function connect(browser) {
  await leadToFromRow(browser, "ABC-123", "Sentinel MZ");
  await waitForLeadsTo(browser, "ABC-123", "Sentinel MZ");
  await openDetails(browser, "ABC-123");
  await fitView(browser);
  return connectionId(JITA, SENTINEL_MZ, { system: JITA, sig: "ABC-123" });
}

/** The strips of toggles in the opened row, by name: each button as its name,
 * with "on" if it is pressed, "inferred" if it is marked so, and "disabled". */
function strips(browser) {
  return browser.execute(() =>
    Object.fromEntries(
      [...document.querySelectorAll("aside .opened .toggles")].map((strip) => [
        strip.getAttribute("aria-label"),
        [...strip.querySelectorAll("button")].map((b) =>
          [
            b.getAttribute("aria-label") ?? b.textContent.trim(),
            b.getAttribute("aria-pressed") === "true" && "on",
            b.classList.contains("inferred") && "inferred",
            b.disabled && "disabled",
          ]
            .filter(Boolean)
            .join(" "),
        ),
      ]),
    ),
  );
}

/** Waits until the strip `name` reads `want`, or with `null` is gone. */
async function waitForStrip(browser, name, want) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = (await strips(browser))[name] ?? null;
      return JSON.stringify(last) === JSON.stringify(want);
    },
    () => `${name} never was ${want}; last: ${last}`,
  );
}

/** Presses the button `name` in the opened row, by keyboard. */
async function press(browser, name) {
  await browser.waitUntil(
    () =>
      browser.execute((name) => {
        const button = [...document.querySelectorAll("aside .opened button")].find(
          (b) => (b.getAttribute("aria-label") ?? b.textContent.trim()) === name,
        );
        button?.focus();
        return button !== undefined && document.activeElement === button;
      }, name),
    { timeoutMsg: `the opened row has no ${name} to press` },
  );
  await browser.keys("Enter");
}

/** Whether the opened row offers Collapsed. */
function offersCollapsed(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll("aside .opened button")].some((b) => b.textContent.trim() === "Collapsed"),
  );
}

/** What the details of the opened row say of `name`; empty without it. */
function detail(browser, name) {
  return browser.execute(
    (name) =>
      [...document.querySelectorAll("aside .opened .table > .label")].find((label) => label.textContent.trim() === name)
        ?.nextElementSibling.innerText ?? "",
    name,
  );
}

/** What says why the strip `name` can't be set. */
function reasonFor(browser, name) {
  return browser.execute((name) => {
    const strip = document.querySelector(`aside .opened .toggles[aria-label="${name}"]`);
    return document.getElementById(strip.getAttribute("aria-describedby"))?.textContent.trim();
  }, name);
}

const COMMON = ["C1", "C2", "C3", "C4", "C5", "C6", "HS", "LS", "NS"];
const OTHER = ["Pochven", "Thera", "C13", "C14", "C15", "C16", "C17", "C18"];

/** The Class strip with this one on. */
const classes = (on = null) => [...COMMON.map((cls) => (cls === on ? `${cls} on` : cls)), "Other classes"];

/** Undo in the toast, once it says this. */
async function undo(browser, pattern) {
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, pattern);
  await (await toast.$("button=Undo")).click();
  await toast.waitForExist({ reverse: true });
}

/** Closes the toast once it says this, so that a later one is seen. */
async function dismissToast(browser, pattern) {
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, pattern);
  await (await toast.$("button[aria-label=Dismiss]")).click();
  await toast.waitForExist({ reverse: true });
}

appTest("a connection's EOL and mass are toggled on and off from its row", "wormhole-toggles", async (app, browser) => {
  await startWithWormholes(browser, "Toggles", "ABC-123");
  await connect(browser);
  await waitForLabel(browser, /^L$/);
  await waitForStrip(browser, "EOL", ["EOL 4h", "EOL 1h"]);
  await waitForStrip(browser, "Mass left", ["Mass reduced", "Mass critical"]);
  const named = await browser.execute(() =>
    [...document.querySelectorAll("aside .opened .toggles button[aria-label]")].map((b) => [b.textContent.trim(), b.title]),
  );
  assert.deepEqual(named, [
    ["4h", "EOL 4h"],
    ["1h", "EOL 1h"],
    ["<50%", "Mass reduced"],
    ["<10%", "Mass critical"],
  ]);

  // One press reports it, seen now, and at most one is on.
  await press(browser, "EOL 4h");
  await waitForStrip(browser, "EOL", ["EOL 4h on", "EOL 1h"]);
  await waitForLabel(browser, /^L · EOL · (4h 00|3h 59)m$/);
  assert.match(await detail(browser, "EOL"), /reported .*\d:\d\d/);
  assert.equal(await focused(browser), "EOL 4h", "pressing it moved focus");
  await press(browser, "EOL 1h");
  await waitForStrip(browser, "EOL", ["EOL 4h", "EOL 1h on"]);
  await waitForLabel(browser, /^L · EOL · (1h 00m|59m \d\ds)$/);
  await waitForLine(browser, "ABC-123", /^ABC-123 S877 C14 Sentinel MZ L · (1h|59m)$/);

  // Mass has an undo toast; undone, its toggle is off again.
  await press(browser, "Mass reduced");
  await waitForStrip(browser, "Mass left", ["Mass reduced on", "Mass critical"]);
  await waitForLabel(browser, /reduced$/);
  await undo(browser, /Reported Jita → Sentinel MZ mass reduced/);
  await waitForStrip(browser, "Mass left", ["Mass reduced", "Mass critical"]);
  await press(browser, "Mass critical");
  await waitForStrip(browser, "Mass left", ["Mass reduced", "Mass critical on"]);
  await waitForLabel(browser, /crit$/);
  assert.match(await detail(browser, "Mass left"), /reported .*\d:\d\d/);
  await dismissToast(browser, /mass critical/);
  await app.shot("on");

  // Pressing the one that is on clears it, with no toast.
  await press(browser, "Mass critical");
  await waitForStrip(browser, "Mass left", ["Mass reduced", "Mass critical"]);
  await waitForLabel(browser, /^L · EOL · (1h 00m|\d+m \d\ds)$/);
  await press(browser, "EOL 1h");
  await waitForStrip(browser, "EOL", ["EOL 4h", "EOL 1h"]);
  await waitForLabel(browser, /^L$/);
  assert.equal(await focused(browser), "EOL 1h", "clearing it moved focus");
  assert.doesNotMatch(await detail(browser, "EOL"), /reported/);
  assert.equal(await (await browser.$(".toast")).isExisting(), false, "clearing has an undo toast");
});

appTest("a connection with no signature here is toggled from its row too", "wormhole-toggles-no-signature", async (app, browser) => {
  await startInJita(browser, "No signature");
  await searchAndPick(browser, "Connect to a system", "Sentinel MZ", await browser.$("aside"));
  await waitForConnection(browser, JITA, SENTINEL_MZ);
  await openDetails(browser, "no sig");
  await press(browser, "L");
  await waitForStrip(browser, "Size", ["S", "M", "L on", "XL"]);
  await press(browser, "EOL 4h");
  await waitForStrip(browser, "EOL", ["EOL 4h on", "EOL 1h"]);
  await press(browser, "Mass reduced");
  await waitForLine(browser, "no sig", /L · (4h|3h) · <50%$/);
  await press(browser, "Mass reduced");
  await press(browser, "EOL 4h");
  await waitForLine(browser, "no sig", /L$/);
  await press(browser, "Collapsed");
  await waitForLine(browser, "no sig", /collapsed$/);
  await waitForStrip(browser, "Size", null);
});

appTest("a connection's size is set from its row, and Collapsed marks it", "wormhole-size", async (app, browser) => {
  await startWithWormholes(browser, "Sizes", "ABC-123");
  const connection = await connect(browser);

  // An inferred size is marked, not pressed: pressing it sets it by hand.
  await waitForStrip(browser, "Size", ["S", "M", "L inferred", "XL"]);
  await app.shot("inferred");
  await press(browser, "L");
  await waitForStrip(browser, "Size", ["S", "M", "L on", "XL"]);
  await press(browser, "L");
  await waitForStrip(browser, "Size", ["S", "M", "L inferred", "XL"]);
  await press(browser, "M");
  await waitForStrip(browser, "Size", ["S", "M on", "L", "XL"]);
  await waitForLabel(browser, /M$/);

  // An entered hole type gives it: the strip says so, and what was set by
  // hand is warned about under it.
  await invoke(browser, "set_hole_type", { connection, systemId: JITA, holeType: "S877" });
  await waitForStrip(browser, "Size", ["S disabled", "M disabled", "L on disabled", "XL disabled"]);
  assert.equal(await reasonFor(browser, "Size"), "from its type");
  const warning = await browser.$("aside .opened .warn");
  await waitForText(browser, warning, /Size was set to M by hand, but it is L\./);
  await app.shot("given");
  await press(browser, "Clear M");
  await warning.waitForExist({ reverse: true });
  await waitForFocus(browser, "row ABC-123");

  // Collapsed takes what no longer matters with it, and can be undone.
  await press(browser, "Collapsed");
  for (const name of ["Size", "EOL", "Mass left"]) await waitForStrip(browser, name, null);
  assert.equal(await offersCollapsed(browser), false, "Collapsed stayed");
  await waitForLabel(browser, /^collapsed$/);
  await waitForFocus(browser, "row ABC-123");
  await app.shot("collapsed");
  await undo(browser, /Marked Jita → Sentinel MZ collapsed/);
  await waitForStrip(browser, "EOL", ["EOL 4h", "EOL 1h"]);
  await waitForLabel(browser, /L$/);
});

appTest("an unknown system's class, EOL and mass are set from its row", "wormhole-toggles-unknown", async (app, browser) => {
  await startWithWormholes(browser, "Unknown toggles", "ABC-123");
  await fitView(browser);
  await openDetails(browser, "ABC-123");
  assert.equal(await offersCollapsed(browser), false, "an unknown system can't be collapsed");

  // Its class, set by hand with one press and cleared with another.
  await waitForStrip(browser, "Class", classes());
  await press(browser, "C3");
  await waitForStrip(browser, "Class", classes("C3"));
  await waitForLine(browser, "ABC-123", /^ABC-123 \S+ C3 \?/);
  assert.equal(await focused(browser), "C3", "pressing it moved focus");
  await press(browser, "C3");
  await waitForStrip(browser, "Class", classes());
  await waitForLine(browser, "ABC-123", /^ABC-123 — \?$/);

  // The classes that few holes lead to are behind "…". Folded again, the one
  // that is on still shows.
  await waitForStrip(browser, "Other classes", null);
  await press(browser, "Other classes");
  await waitForStrip(browser, "Other classes", OTHER);
  await press(browser, "Thera");
  await waitForLine(browser, "ABC-123", /^ABC-123 \S+ Thera \?/);
  await app.shot("other-classes");
  await press(browser, "Other classes");
  await waitForStrip(browser, "Other classes", ["Thera on"]);
  await press(browser, "C3");
  await waitForStrip(browser, "Other classes", null);
  await waitForStrip(browser, "Class", classes("C3"));
  await waitForLine(browser, "ABC-123", /^ABC-123 \S+ C3 \?/);

  // An O128 leads to a C4, whatever was picked by hand.
  await invoke(browser, "set_signature_hole", { systemId: JITA, sigId: "ABC-123", holeType: "O128" });
  await waitForStrip(browser, "Class", classes("C4").map((cls) => `${cls} disabled`));
  assert.equal(await reasonFor(browser, "Class"), "from its type");
  const warning = await browser.$("aside .opened .warn");
  await waitForText(browser, warning, /Class was set to C3 by hand, but it is C4\./);
  await app.shot("class-given");
  await (await warning.$("button=Clear C3")).click();
  await warning.waitForExist({ reverse: true });
  await invoke(browser, "set_signature_hole", { systemId: JITA, sigId: "ABC-123", holeType: null });
  await waitForStrip(browser, "Class", classes());
  await waitForLabel(browser, null);

  await press(browser, "EOL 4h");
  await waitForStrip(browser, "EOL", ["EOL 4h on", "EOL 1h"]);
  await waitForLabel(browser, /^EOL · (4h 00|3h 59)m$/);
  await press(browser, "Mass reduced");
  await waitForStrip(browser, "Mass left", ["Mass reduced on", "Mass critical"]);
  await waitForLabel(browser, /· reduced$/);
  await dismissToast(browser, /mass reduced/);
  await press(browser, "Mass reduced");
  await waitForStrip(browser, "Mass left", ["Mass reduced", "Mass critical"]);
  await press(browser, "EOL 4h");
  await waitForStrip(browser, "EOL", ["EOL 4h", "EOL 1h"]);
  await waitForLabel(browser, null);
  assert.equal(await (await browser.$(".toast")).isExisting(), false, "clearing has an undo toast");

  // Expired by its report, it is off the map, and its row still clears it.
  await press(browser, "EOL 1h");
  await waitForStrip(browser, "EOL", ["EOL 4h", "EOL 1h on"]);
  await browser.execute(() => {
    const now = Date.now.bind(Date);
    Date.now = () => now() + 2 * 60 * 60 * 1000;
  });
  await waitForGhosts(browser, []);
  await waitForLine(browser, "ABC-123", /expired$/);
  await app.shot("expired");
  await press(browser, "EOL 1h");
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  await waitForLine(browser, "ABC-123", /^ABC-123 — \?$/);
});

appTest("at the panel's narrowest, with text at 200%, the toggles fit", "wormhole-toggles-narrow", async (app, browser) => {
  await restoringSettings(app, async () => {
    await startWithWormholes(browser, "Narrow", "ABC-123");
    const connection = await connect(browser);
    await invoke(browser, "set_hole_type", { connection, systemId: JITA, holeType: "S877" });
    await press(browser, "EOL 1h");
    await press(browser, "Mass critical");
    await waitForLine(browser, "ABC-123", /<10%$/);
    await narrowPanel(browser);
    await setTextSize(browser, 200);
    assert.deepEqual(await cutOff(browser), []);
    const past = await browser.execute(() =>
      [...document.querySelectorAll("aside .opened .toggles")]
        .filter((strip) => strip.lastElementChild.getBoundingClientRect().right > strip.getBoundingClientRect().right)
        .map((strip) => strip.getAttribute("aria-label")),
    );
    assert.deepEqual(past, [], "toggles run past their strip");
    await browser.execute(() => document.querySelector("aside .opened .toggles").scrollIntoView());
    await browser.pause(1500); // The screenshot shows what is painted.
    await app.shot("narrow");
    await setTextSize(browser, 100);
    await resetPanelWidth(browser);
  });
});
