// #593 (spec #585): every property of a wormhole is reached and edited from
// its row in the System panel, without the map and without a mouse. The rules
// of each field are tested with it (wormhole-sides, wormhole-toggles); this is
// all of them together, and that they fit the narrowest panel.

import { appTest } from "../lib/harness.js";
import { paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  connectionId,
  createMap,
  cutOff,
  fitView,
  focused,
  focusOn,
  invoke,
  leadToFromRow,
  openWormhole,
  pickKind,
  resetPanelWidth,
  restoringSettings,
  searchAndPick,
  setTextSize,
  waitForConnection,
  waitForFocus,
  waitForGhosts,
  waitForLeadsTo,
  waitForLine,
  waitForMarks,
  waitForPanel,
  waitForText,
  waitUntil,
  wormholeButton,
} from "../lib/ui.js";

const JITA = 30000142;
/** A C2 whose static is a B274 to high-sec, which is L. */
const J164417 = 31000355;
const VIA = { system: JITA, sig: "ABC-123" };

/** Creates a map with Jita as home, selected, and its wormhole ABC-123. */
async function startWithHole(browser, name) {
  await createMap(browser, name);
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  await paste(browser, wormholeScan("ABC-123"));
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  await resetPanelWidth(browser);
}

/** What the opened row names its fields, in order. */
const labels = (browser) =>
  browser.execute(() =>
    [...document.querySelectorAll("aside .opened > .label")].map((label) => label.textContent.trim()),
  );

async function waitForLabels(browser, ...want) {
  let last;
  await waitUntil(
    browser,
    async () => (last = await labels(browser)).join() === want.join(),
    () => `the opened row never had ${want}; last: ${last}`,
  );
}

/** What the opened row says beside the label `name`. */
const beside = (browser, name) =>
  browser.execute(
    (name) =>
      [...document.querySelectorAll("aside .opened > .label")]
        .find((label) => label.textContent.trim() === name)
        ?.nextElementSibling.innerText.trim(),
    name,
  );

/** The First seen field of `within`: the opened row, or a panel. */
const firstSeen = (browser, within) => browser.$(`${within} input[type="datetime-local"]`);

/** `minutes` ago as First seen shows it. */
const ago = (browser, minutes) =>
  browser.execute((minutes) => {
    const d = new Date(Date.now() - minutes * 60_000);
    const two = (n) => String(n).padStart(2, "0");
    return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}T${two(d.getHours())}:${two(d.getMinutes())}`;
  }, minutes);

/** Types `value` into a First seen field, leaving focus in it. WebDriver's
 * typing into one differs between engines, so this does as the page would. */
async function typeFirstSeen(browser, input, value) {
  await browser.execute(
    (el, value) => {
      el.focus();
      el.value = value;
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    await input,
    value,
  );
}

const press = async (browser, row, name) => {
  await focusOn(browser, await row.$(`.//button[@aria-label="${name}" or normalize-space(.)="${name}"]`));
  await browser.keys("Enter");
};

/** Waits until the map's label says this. */
async function waitForLabel(browser, pattern) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(
        () => document.querySelector(".connection-label")?.textContent.replace(/\s+/g, " ").trim() ?? "",
      );
      return pattern.test(last);
    },
    () => `the map's label never was ${pattern}; last: ${last}`,
  );
}

/** Pushes the map's view with its connections as an EVE-Scout import has them,
 * and the feed as last fetched five minutes ago: the tests' app has no feed. */
function pushImported(browser) {
  return browser.execute(async () => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const emit = (event, payload) => invoke("plugin:event|emit", { event, payload });
    const installation = await invoke("get_installation");
    installation.eve_scout.state = { kind: "Fresh", fetched_at: Date.now() - 5 * 60_000 };
    await emit("installation", installation);
    const { map } = await invoke("get_active_map_view");
    for (const line of map.connections) line.eve_scout_entry = "80341";
    await emit("active-map-view", { map });
  });
}

appTest("an unknown system is filled in completely from its row, ending as a connection", "wormhole-whole-job", async (app, browser) => {
  await startWithHole(browser, "Whole job");
  const row = await openWormhole(browser, "ABC-123");
  await waitForLabels(browser, "Leads to", "Class", "This side", "Size", "EOL", "Mass left", "First seen", "Name", "Kind");
  assert.match(await beside(browser, "First seen"), /\d:\d\d/);
  assert.equal(await (await firstSeen(browser, ".opened")).isExisting(), false, "an unknown system's first seen has a field");
  // The row never closes, not even to open again.
  await browser.execute(() => (document.querySelector("aside .opened").stillOpen = true));

  await (await row.$("select[aria-label=Class]")).selectByAttribute("value", "C2");
  await waitForLine(browser, "ABC-123", /^ABC-123 \S+ C2 \?/);
  await focusOn(browser, await row.$("input[placeholder='Hole type'], input[placeholder=K162]"));
  await browser.keys([..."K162", "Enter"]);
  await waitForLine(browser, "ABC-123", /^ABC-123 K162 C2 \?/);
  await press(browser, row, "L");
  await waitForLine(browser, "ABC-123", /^ABC-123 K162 C2 \? L$/);
  await press(browser, row, "EOL 4h");
  await press(browser, row, "Mass reduced");
  await waitForLine(browser, "ABC-123", /^ABC-123 K162 C2 \? L · [34]h · <50%$/);
  await (await row.$(".//label[normalize-space(.)='Name of ABC-123']/input")).setValue("Way in");
  await browser.keys("Enter");
  await waitForMarks(browser, "ABC-123", { missing: "Missing: system" });
  await app.shot("unknown");

  // Named, it is a connection with all of that, and has a far side to fill in.
  await leadToFromRow(browser, "ABC-123", "J164417");
  await waitForLeadsTo(browser, "ABC-123", "J164417");
  await waitForLabels(browser, "Leads to", "This side", "Far side", "Size", "EOL", "Mass left", "First seen", "Name", "Kind");
  await waitForLine(browser, "ABC-123", /^ABC-123 K162 C2 J164417 L · [34]h · <50%$/);
  await invoke(browser, "add_signature", {
    systemId: J164417,
    sigId: "ZZZ-999",
    scanGroup: "Signature",
    group: "Wormhole",
    name: null,
  });
  await waitForMarks(browser, "ABC-123", { missing: "Missing: far signature" });
  const pick = await row.$("select[aria-label='Signature on the far side']");
  await pick.selectByVisibleText("ZZZ-999");
  await waitForMarks(browser, "ABC-123", {});
  await focusOn(browser, await row.$(".//label[normalize-space(.)='Hole type on the far side']/input"));
  await browser.keys([..."B274", "Enter"]);
  await browser.waitUntil(async () => (await beside(browser, "Size")).includes("from its type"), {
    timeoutMsg: "the far side's hole type never gave the size",
  });

  // With its EOL taken back, a B274 first seen 21 h ago is at EOL by its type.
  await press(browser, row, "EOL 4h");
  await waitForLine(browser, "ABC-123", /J164417 L · <50%$/);
  const seen = await ago(browser, 21 * 60);
  await typeFirstSeen(browser, firstSeen(browser, ".opened"), seen);
  await browser.keys("Enter");
  await waitForLine(browser, "ABC-123", /J164417 L · (2h|3h) · <50%$/);
  await waitForLabel(browser, /^L · EOL · (2h 5\d|3h 00)m · reduced$/);
  await waitForMarks(browser, "ABC-123", {});
  assert.ok(
    await browser.execute(() => document.querySelector("aside .opened")?.stillOpen),
    "the row closed on the way",
  );
  await app.shot("connection");

  // The map's line opens the Connection panel, which says the same.
  await fitView(browser);
  await waitForConnection(browser, JITA, J164417, { via: VIA });
  await clickConnection(browser, JITA, J164417, VIA);
  await waitForPanel(browser, "Connection Jita to J164417");
  const values = () =>
    browser.execute(() =>
      [...document.querySelectorAll("aside :is(select, input)")].map((field) => field.value).join(" "),
    );
  assert.equal(await values(), `ABC-123 K162 ZZZ-999 B274 L ${seen}`);
  await app.shot("connection-panel");
});

appTest("a connection's first seen is edited in its row, and an import's source shows", "wormhole-first-seen", async (app, browser) => {
  await startWithHole(browser, "First seen");
  await openWormhole(browser, "ABC-123");
  await leadToFromRow(browser, "ABC-123", "J164417");
  await waitForLeadsTo(browser, "ABC-123", "J164417");
  const connection = connectionId(JITA, J164417, VIA);
  await invoke(browser, "set_hole_type", { connection, systemId: J164417, holeType: "B274" });
  await waitForLine(browser, "ABC-123", /J164417 L$/);
  const field = await firstSeen(browser, ".opened");
  const shows = async (value) => {
    let last;
    await waitUntil(browser, async () => (last = await field.getValue()) === value, () => `First seen never was ${value}; last: ${last}`);
  };

  // Leaving it commits it. A date that isn't whole stays, with why.
  await typeFirstSeen(browser, field, await ago(browser, 21 * 60));
  await focusOn(browser, await wormholeButton(browser, "ABC-123"));
  await waitForLine(browser, "ABC-123", /J164417 L · (2h|3h)$/);
  await typeFirstSeen(browser, field, "");
  await browser.keys("Enter");
  await waitForText(browser, await browser.$("aside .opened .failure"), /Enter a date and a time\./);
  await browser.keys("Escape");
  await shows(await browser.execute((el) => el.value, field));
  assert.notEqual(await field.getValue(), "");

  // While it is edited, a peer's change is offered, and your character's jump
  // waits for it (rules 6 and 7).
  const theirs = await ago(browser, 22 * 60);
  await typeFirstSeen(browser, field, await ago(browser, 60));
  await invoke(browser, "set_first_seen", { connection, at: new Date(theirs).getTime() });
  const note = await browser.$("aside .opened .peer");
  await note.waitForDisplayed();
  await browser.execute(async (selected) => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const { map } = await invoke("get_active_map_view");
    await invoke("plugin:event|emit", { event: "active-map-view", payload: { map: { ...map, selected } } });
  }, J164417);
  await browser.pause(300);
  await waitForPanel(browser, "System Jita");
  await (await note.$("button=Use theirs")).click();
  await waitForPanel(browser, "System J164417");
  // The far system's row is of the same connection.
  await openWormhole(browser, "no sig");
  assert.equal(await (await firstSeen(browser, ".opened")).getValue(), theirs);

  // An import's row says where it is from, as its panel does.
  await waitForLabels(browser, "Leads to", "This side", "Far side", "Size", "EOL", "Mass left", "First seen");
  await pushImported(browser);
  const fields = ["Leads to", "This side", "Far side", "Size", "EOL", "Mass left", "First seen", "Source", "Checked"];
  await waitForPanel(browser, "System Jita"); // Rust's own selection.
  await openWormhole(browser, "ABC-123");
  await waitForLabels(browser, ...fields, "Name", "Kind");
  assert.equal(await beside(browser, "Source"), "EVE-Scout entry 80341");
  assert.equal(await beside(browser, "Checked"), "5 min ago");
  assert.equal(await (await browser.$("aside .opened a")).getAttribute("href"), "https://eve-scout.com/#/");
  await app.shot("imported");
  await clickConnection(browser, JITA, J164417, VIA);
  await waitForPanel(browser, "Connection Jita to J164417");
  assert.equal((await (await browser.$("aside dl")).getText()).replace(/\s+/g, " "), "Source EVE-Scout entry 80341 Checked 5 min ago");
  await app.shot("imported-panel");

  // Collapsed, it keeps only what still matters.
  await (await browser.$("aside button[aria-label=Close]")).click();
  await waitForPanel(browser, "System Jita");
  await openWormhole(browser, "ABC-123");
  await invoke(browser, "mark_collapsed", { connection });
  await waitForLabels(browser, "Leads to", "This side", "Far side", "First seen", "Name", "Kind");
});

/** Presses Tab until focus is on `name`, at most `most` times, and returns
 * what had focus on the way. A date field's parts count once. */
async function tabTo(browser, name, most = 40) {
  const passed = [await focused(browser)];
  for (let i = 0; i < most && passed.at(-1) !== name; i++) {
    await browser.keys("Tab");
    const now = await focused(browser);
    if (now !== passed.at(-1)) passed.push(now);
  }
  assert.equal(passed.at(-1), name, `Tab never got to ${name}, but went ${passed.join(", ")}`);
  return passed;
}

appTest("a wormhole is reached and edited with the keyboard alone", "wormhole-keyboard", async (app, browser) => {
  await startWithHole(browser, "Keyboard");
  await openWormhole(browser, "ABC-123");
  await leadToFromRow(browser, "ABC-123", "J164417");
  await waitForLeadsTo(browser, "ABC-123", "J164417");
  await (await browser.$("aside button[aria-label=Close]")).click();
  await waitForPanel(browser, null);

  // From here on only keys are pressed: from the system's card into its
  // panel, and on to the wormhole's row.
  await focusOn(browser, await browser.$(`.svelte-flow__node[data-id="${JITA}"]`));
  await browser.keys("Enter");
  await waitForPanel(browser, "System Jita");
  await tabTo(browser, "row ABC-123", 80);
  await browser.keys("Enter");
  await waitForLabels(browser, "Leads to", "This side", "Far side", "Size", "EOL", "Mass left", "First seen", "Name", "Kind");
  assert.equal(await focused(browser), "row ABC-123");

  // Tab goes through every field, in the order they show.
  const passed = await tabTo(browser, "Remove ABC-123", 80);
  const chips = await browser.execute(() =>
    [...document.querySelectorAll("aside .opened .chips button")].map((b) => b.getAttribute("aria-label") ?? b.textContent.trim()),
  );
  assert.ok(chips.length > 0, "no hole type is possible");
  assert.deepEqual(passed.filter((name) => !chips.includes(name)), [
    "row ABC-123",
    "Change",
    "Signature on this side",
    "Hole type on this side",
    "Signature on the far side",
    "Hole type on the far side",
    "S",
    "M",
    "L",
    "XL",
    "EOL 4h",
    "EOL 1h",
    "Mass reduced",
    "Mass critical",
    "First seen",
    "Name of ABC-123",
    "Kind of ABC-123: Wormhole",
    "Collapsed",
    "Remove ABC-123",
  ]);
  await browser.keys("Escape");
  await waitForFocus(browser, "row ABC-123");

  // Through a field: Enter commits it and focus stays, so the next Esc
  // closes the row, and the one after that the panel.
  await browser.keys("Enter");
  await tabTo(browser, "Hole type on this side");
  await browser.keys([..."K162", "Enter"]);
  await waitForLine(browser, "ABC-123", /^ABC-123 K162 C2 J164417/);
  assert.equal(await focused(browser), "Hole type on this side");
  await app.shot("field");
  await browser.keys("Escape");
  await waitForFocus(browser, "row ABC-123");
  assert.equal(await (await wormholeButton(browser, "ABC-123")).getAttribute("aria-expanded"), "false");
  await waitForPanel(browser, "System Jita");
  await browser.keys("Escape");
  await waitForPanel(browser, null);
  assert.equal(
    await browser.execute(() => document.activeElement.closest(".svelte-flow__node")?.dataset.id),
    String(JITA),
    "focus didn't go back to the system's card",
  );
});

/** The panel as narrow as it goes. */
async function narrowest(browser) {
  await browser.execute(() => {
    const edge = document.querySelector("[role=separator][aria-label='Resize panel']");
    for (let i = 0; i < 40; i++) edge.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  });
  await waitUntil(
    browser,
    () => browser.execute(() => Math.round(document.querySelector("aside").getBoundingClientRect().width) === 240),
    () => "the panel never was at its narrowest",
  );
}

/** For each wormhole's closed line, by sig ID: how many lines it takes, and
 * what is wrong with it. Its name may be cut off, but not to nothing. */
const closedLines = (browser) =>
  browser.execute(() =>
    Object.fromEntries(
      [...document.querySelectorAll("aside button.line")].map((line) => {
        const box = line.getBoundingClientRect();
        const parts = [...line.querySelectorAll(":scope > svg, strong, .type, .class-tag, .name, .warn-mark, [class^=life-], .dot.on")].map(
          (el) => {
            // A text as wide as it is, and not as its column.
            const range = document.createRange();
            range.selectNodeContents(el);
            const whole = el.matches("svg, .name, .dot, .class-tag");
            return { name: el.getAttribute("class").split(" ")[0], r: (whole ? el : range).getBoundingClientRect() };
          },
        );
        const wrong = [];
        for (const [i, { name, r }] of parts.entries()) {
          if (r.left < box.left - 1 || r.right > box.right + 1 || r.top < box.top - 1 || r.bottom > box.bottom + 1) {
            wrong.push(`${name} runs out of the row`);
          }
          for (const { name: other, r: o } of parts.slice(i + 1)) {
            const wide = Math.min(r.right, o.right) - Math.max(r.left, o.left);
            const high = Math.min(r.bottom, o.bottom) - Math.max(r.top, o.top);
            if (wide > 1 && high > 4) wrong.push(`${name} is over ${other}`);
          }
        }
        const name = line.querySelector(".name");
        const letters = Math.min(name.scrollWidth, 2 * Number.parseFloat(getComputedStyle(name).fontSize));
        if (name.clientWidth < letters - 1) wrong.push(`only ${name.clientWidth}px of its name shows`);
        const dot = line.querySelector(".dot").getBoundingClientRect();
        if (dot.left < box.right - 3 * dot.width) wrong.push("its dot isn't at its end");
        // A new line starts under what is before it.
        const lines = parts.filter(({ r }, i) => i === 0 || r.top >= parts[i - 1].r.bottom - 4).length;
        return [line.querySelector("strong").textContent.trim(), { lines, wrong }];
      }),
    ),
  );

/** Whether a date field shows all of its date: how wide it is, and how wide it
 * would make itself. */
const dateFits = (browser) =>
  browser.execute(() => {
    const input = document.querySelector("aside .opened input[type='datetime-local']");
    if (!input) return true;
    const width = input.getBoundingClientRect().width;
    input.style.cssText = "width: auto; max-width: none; position: absolute";
    const wants = input.getBoundingClientRect().width;
    input.style.cssText = "";
    return width >= wants - 1 || `${width} wide for ${wants}`;
  });

appTest("with the panel at its narrowest, and with text at 200%, only names are cut off", "wormhole-narrowest", async (app, browser) => {
  await restoringSettings(app, async () => {
    await startWithHole(browser, "Narrowest");
    await paste(browser, wormholeScan("ABC-123", "GHI-789", "JKL-012", "MNO-345"));
    await waitForGhosts(browser, ["ABC-123", "GHI-789", "JKL-012", "MNO-345"].map((sig) => `${JITA}/${sig}`));
    // All a closed line can say at once: a warning, size XL, minutes left,
    // mass and a dot, with a long name or the longest class.
    for (const [sig, name, id] of [["ABC-123", "Sentinel MZ", 31000001], ["GHI-789", "Niarja", 30003504]]) {
      await leadToFromRow(browser, sig, name);
      await waitForLeadsTo(browser, sig, name);
      const connection = connectionId(JITA, id, { system: JITA, sig });
      await invoke(browser, "set_connection_size", { connection, size: "XL" });
      await invoke(browser, "report_eol", { connection, stage: "Eol1h" });
      await invoke(browser, "report_mass", { connection, mass: "Critical" });
      await pickKind(browser, sig, "Gas");
    }
    // An unknown system's, with a class set by hand that its type overrides;
    // and what an ordinary connection says at end of life.
    const jkl = { systemId: JITA, sigId: "JKL-012" };
    await invoke(browser, "set_signature_class", { ...jkl, targetClass: "Pochven" });
    await invoke(browser, "set_signature_hole", { ...jkl, holeType: "O128" });
    await invoke(browser, "report_signature_eol", { ...jkl, stage: "Eol1h" });
    await invoke(browser, "report_signature_mass", { ...jkl, mass: "Critical" });
    await leadToFromRow(browser, "MNO-345", "J164417");
    await waitForLeadsTo(browser, "MNO-345", "J164417");
    const connection = connectionId(JITA, J164417, { system: JITA, sig: "MNO-345" });
    await invoke(browser, "set_hole_type", { connection, systemId: JITA, holeType: "K162" });
    await invoke(browser, "report_eol", { connection, stage: "Eol4h" });
    await browser.execute(() => {
      const now = Date.now.bind(Date);
      Date.now = () => now() + 60_000;
    });
    await waitForLine(browser, "ABC-123", /^ABC-123 — C14 Sentinel MZ ⚠ ?XL · 5\dm · <10%$/);
    await waitForLine(browser, "GHI-789", /^GHI-789 — Pochven Niarja ⚠ ?XL · 5\dm · <10%$/);
    await waitForLine(browser, "JKL-012", /^JKL-012 O128 C4 \? ⚠ ?X?L · 5\dm · <10%$/);
    await waitForLine(browser, "MNO-345", /^MNO-345 K162 C2 J164417 \S+ · 3h$/);
    await pushImported(browser);

    const found = [];
    const look = async (step, lines) => {
      await browser.pause(300);
      for (const [sig, { lines: taken, wrong }] of Object.entries(await closedLines(browser))) {
        found.push(...wrong.map((what) => `${step}, ${sig}: ${what}`));
        if (sig === "MNO-345") assert.equal(taken, lines, `${step}: MNO-345 takes ${taken} lines`);
      }
      // Each kind of row opened, with an import's fields too.
      for (const sig of ["ABC-123", "GHI-789", "JKL-012"]) {
        const line = await wormholeButton(browser, sig);
        await browser.execute((line) => line.click(), line);
        await browser.waitUntil(async () => (await line.getAttribute("aria-expanded")) === "true");
        found.push(...(await cutOff(browser)).map((what) => `${step}, ${sig} opened: ${what}`));
        const fits = await dateFits(browser);
        if (fits !== true) found.push(`${step}, ${sig} opened: First seen is ${fits}`);
        await browser.execute((line) => line.scrollIntoView(), line);
        await browser.pause(1000); // The screenshot shows what is painted.
        await app.shot(`${step}-${sig}`);
        const more = await browser.execute(
          () => document.querySelector("aside .opened").getBoundingClientRect().height,
        );
        for (let y = 550; y < more; y += 550) {
          await browser.execute(() => document.querySelector("aside").scrollBy(0, 550));
          await browser.pause(200);
          await app.shot(`${step}-${sig}-on`);
        }
      }
    };
    await look("default", 1);
    await narrowest(browser);
    await look("narrowest", 2);
    await setTextSize(browser, 200);
    await look("narrowest-200", 2);
    await resetPanelWidth(browser);
    await look("200", 2);
    await setTextSize(browser, 100);
    assert.deepEqual(found, []);
  });
});
