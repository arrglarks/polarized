// What a user does in the app, in WebDriver terms. Selectors follow what is
// on screen (button labels, ARIA names) rather than implementation details
// where the UI offers them.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { isDeepStrictEqual } from "node:util";
import { paste, wormholeScan } from "./scans.js";
import { waitForWritten } from "./storage.js";
import { waitUntil, WRITE_TIMEOUT } from "./waitUntil.js";

export { waitUntil, WRITE_TIMEOUT };

/**
 * Makes mouse presses on buttons leave focus on body, as the Mac's WebKit
 * does (it never focuses a clicked button); WebKitGTK under test focuses
 * them. The press and click still land, so the app sees a real mouse press.
 */
export async function pressesLikeMacWebKit(browser) {
  await browser.execute(() => {
    document.addEventListener(
      "mousedown",
      (e) => {
        if (!e.target.closest?.("button")) return;
        e.preventDefault();
        document.activeElement?.blur?.();
      },
      true,
    );
  });
}

/**
 * Clicks "Create a map…" or "Join a map…": the empty state's, or else the
 * one in the Map menu.
 */
export async function pressMapButton(browser, label) {
  if (!(await (await browser.$("h1=No maps yet")).isExisting())) await openMapMenu(browser);
  await (await browser.$(`button=${label}`)).click();
}

/** Creates a map through the empty state's or the Map menu's button. */
export async function createMap(browser, name) {
  await pressMapButton(browser, "Create a map…");
  await submitName(browser, name, "Create");
}

/** The header's Map menu toggle. */
export function mapMenuToggle(browser) {
  return browser.$("button=Map");
}

/** Opens the header's Map menu if it is closed, and returns its panel. */
export async function openMapMenu(browser) {
  const toggle = await mapMenuToggle(browser);
  if ((await toggle.getAttribute("aria-expanded")) !== "true") await toggle.click();
  const panel = await browser.$(".map-panel");
  await panel.waitForDisplayed();
  return panel;
}

export async function closeMapMenu(browser) {
  const toggle = await mapMenuToggle(browser);
  if ((await toggle.getAttribute("aria-expanded")) === "true") await toggle.click();
}

/** Opens the header's Map menu and returns its Map name field. */
export async function openMapName(browser) {
  await openMapMenu(browser);
  const input = await browser.$(`.//label[span[normalize-space(.)="Map name"]]/input`);
  await input.waitForDisplayed();
  return input;
}

/** Renames the active map in the Map menu's Map name field, and closes
 * the menu, which commits it: it closes once the name is on disk. */
export async function renameActiveMap(browser, name) {
  const input = await openMapName(browser);
  await input.waitForEnabled();
  await input.clearValue();
  await input.setValue(name);
  const toggle = await mapMenuToggle(browser);
  await toggle.click();
  await browser.waitUntil(async () => (await toggle.getAttribute("aria-expanded")) === "false", {
    timeout: WRITE_TIMEOUT,
    timeoutMsg: "the Map menu didn't close after renaming",
  });
}

async function submitName(browser, name, submit) {
  const dialog = await browser.$("dialog[open]");
  const input = await dialog.$("input");
  await input.waitForDisplayed();
  await input.clearValue();
  await input.setValue(name);
  await (await dialog.$(`button=${submit}`)).click();
  await waitForMapSaved(dialog);
}

/** Waits until a create or join dialog has closed, which it does once the
 * map is on disk. */
export async function waitForMapSaved(dialog) {
  await dialog.waitForExist({ reverse: true, timeout: WRITE_TIMEOUT });
}

/**
 * The names in the map switcher, the one its `<select>` has `picked`, and the
 * `active` map's, drawn over that.
 */
export function switcher(browser) {
  return browser.execute(() => ({
    names: [...document.querySelectorAll("header select option")].map((o) => o.textContent.trim()),
    picked: document.querySelector("header select option:checked")?.textContent.trim() ?? null,
    active: document.querySelector("header .switcher .name")?.textContent.trim() ?? null,
  }));
}

/**
 * Waits until the switcher lists `names` (in order) and the app has made
 * `active` the active map. The name drawn over the `<select>` tells: it is
 * what the app says. The `<select>` has a map as soon as it is picked, before
 * the app has heard of it (#564).
 */
export async function waitForSwitcher(browser, names, active) {
  const want = { names, picked: active, active };
  let last;
  await waitUntil(
    browser,
    async () => isDeepStrictEqual((last = await switcher(browser)), want),
    () => `the switcher never was ${JSON.stringify(want)}; last: ${JSON.stringify(last)}`,
    { timeout: WRITE_TIMEOUT },
  );
}

/** Picks `name` in the map switcher. `waitForSwitcher` tells when the app has
 * switched, and `waitForSwitchSaved` when a restart keeps it. */
export async function switchTo(browser, name) {
  await (await browser.$("header select")).selectByVisibleText(name);
}

/**
 * Waits until `installation.json` has the app's active map. The app switches
 * first and saves that afterwards (#638), and `restart()` kills it, so a
 * restart before this can bring the previous map back (#564).
 */
export async function waitForSwitchSaved(app) {
  const active = await app.browser.execute(
    async () => (await window.__TAURI_INTERNALS__.invoke("get_installation")).active_map,
  );
  let last;
  await waitUntil(
    app.browser,
    () => {
      const record = JSON.parse(readFileSync(join(app.dataDir, "installation.json"), "utf8"));
      // The file has the ID as bytes, the app gives it in hex.
      last = Buffer.from(record.settings.active_map ?? []).toString("hex");
      return last === active;
    },
    () => `the active map ${active} was never saved; last: ${last}`,
    { timeout: WRITE_TIMEOUT },
  );
}

/** Types into a system search box and picks the first hit named `system`. */
export async function searchAndPick(browser, placeholder, system, scope = browser) {
  const input = await scope.$(`input[placeholder="${placeholder}"]`);
  await input.setValue(system);
  const hit = await input
    .parentElement()
    .$(`//li[@role="option"][contains(normalize-space(.), "${system}")]`);
  await hit.waitForDisplayed();
  await hit.click();
}

/**
 * Fits the map to the window with the zoom controls' button. Pan and zoom
 * are the user's: the view is fitted only when a map first shows or its
 * layout or tree direction changes, so systems added since can be off screen
 * until the user fits it.
 */
export async function fitView(browser) {
  await (await browser.$(".svelte-flow__controls-fitview")).click();
  await browser.pause(300);
}

/** The flow's pan and zoom, from its viewport element's transform. */
export async function viewport(browser) {
  const transform = await browser.execute(
    () => document.querySelector(".svelte-flow__viewport").style.transform,
  );
  const [, x, y, zoom] = transform.match(/translate\(([-\d.]+)px, ?([-\d.]+)px\) scale\(([-\d.]+)\)/);
  return { x: Number(x), y: Number(y), zoom: Number(zoom) };
}

/** Presses the map's zoom out button `times` times, further out than a small
 * map is when fitted, and returns the view once it has come to rest. */
export async function zoomOut(browser, times = 3) {
  let last = await viewport(browser);
  for (let i = 0; i < times; i++) {
    const { zoom } = last;
    await (await browser.$(".svelte-flow__controls-zoomout")).click();
    await waitUntil(
      browser,
      async () => {
        const before = last;
        last = await viewport(browser);
        return last.zoom < zoom && ["x", "y", "zoom"].every((of) => last[of] === before[of]);
      },
      () => `the map never came to rest further out than ${zoom}; last: ${JSON.stringify(last)}`,
    );
  }
  return last;
}

/** Asserts that the map is fitted to the window: fitting it changes nothing. */
export async function assertFitted(browser, when) {
  const shown = await viewport(browser);
  await fitView(browser);
  const fitted = await viewport(browser);
  for (const [of, most] of [["x", 1], ["y", 1], ["zoom", 0.01]]) {
    assert.ok(Math.abs(shown[of] - fitted[of]) < most, `${when}: ${of} is ${shown[of]}, and ${fitted[of]} once fitted`);
  }
}

/** How far, in px, the centre of node `id`'s card is from the canvas's. */
export function offCentre(browser, id) {
  return browser.execute((id) => {
    const centre = (el) => {
      const r = el.getBoundingClientRect();
      return [r.left + r.width / 2, r.top + r.height / 2];
    };
    const [px, py] = centre(document.querySelector(".svelte-flow"));
    const [nx, ny] = centre(document.querySelector(`.svelte-flow__node[data-id="${id}"]`));
    return Math.hypot(nx - px, ny - py);
  }, id);
}

/** Waits until node `id`'s card is in the middle of the canvas, with the map
 * at rest and at the same `zoom` as before. */
export async function waitForCentred(browser, id, zoom) {
  let last;
  await waitUntil(
    browser,
    async () => {
      await waitForRest(browser);
      const before = last?.view;
      last = { off: await offCentre(browser, id), view: await viewport(browser) };
      // A pan is within a px of its end for a few frames.
      return last.off < 2 && Math.abs(last.view.zoom - zoom) < 1e-6 && isDeepStrictEqual(last.view, before);
    },
    () => `${id} was never in the middle at zoom ${zoom}; last: ${JSON.stringify(last)}`,
  );
}

/** Drags the map by its top left corner, `x` and `y` px, as a user does by
 * hand. With `hold` the mouse stays down until `releaseMap`. */
export async function dragMap(browser, x, y, { hold = false } = {}) {
  const before = await viewport(browser);
  await browser.execute(
    (x, y, hold) => {
      const pane = document.querySelector(".svelte-flow__pane");
      const { left, top } = pane.getBoundingClientRect();
      const event = (type, x, y, target = window) =>
        target.dispatchEvent(
          new MouseEvent(type, { bubbles: true, cancelable: true, view: window, clientX: left + x, clientY: top + y }),
        );
      event("mousedown", 5, 5, pane);
      event("mousemove", 5 + x / 2, 5 + y / 2);
      event("mousemove", 5 + x, 5 + y);
      window.__letGo = () => event("mouseup", 5 + x, 5 + y);
      if (!hold) window.__letGo();
    },
    x,
    y,
    hold,
  );
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await viewport(browser);
      return Math.abs(last.x - before.x - x) < 1 && Math.abs(last.y - before.y - y) < 1;
    },
    () => `the map wasn't dragged by ${x}, ${y} from ${JSON.stringify(before)}; last: ${JSON.stringify(last)}`,
  );
}

/** Lets go of a map that `dragMap` holds. */
export function releaseMap(browser) {
  return browser.execute(() => window.__letGo());
}

/** The bounding box of the first element matching each selector, in order. */
export function boxes(browser, ...selectors) {
  return browser.execute(
    (all) =>
      all.map((s) => {
        const el = document.querySelector(s);
        if (!el) throw new Error(`nothing matches ${s}`);
        const r = el.getBoundingClientRect();
        return { left: r.left, right: r.right, top: r.top, bottom: r.bottom };
      }),
    selectors,
  );
}

/** Whether two boxes from `boxes` overlap. */
export function overlap(a, b) {
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
}

/** Gives the window this size, in px, and waits until the page has it. */
export async function resize(browser, width, height) {
  await browser.setWindowSize(width, height);
  await browser.waitUntil(
    async () => (await browser.execute(() => `${innerWidth}x${innerHeight}`)) === `${width}x${height}`,
    { timeoutMsg: `the window never was ${width}x${height}` },
  );
}

/** What each element `selector` matches is called, if a press in its middle
 * goes to something else even once it is scrolled to. It stays scrolled. */
export function outOfReach(browser, selector) {
  return browser.execute(
    (selector) =>
      [...document.querySelectorAll(selector)]
        .filter((el) => {
          el.scrollIntoView({ block: "nearest" });
          const r = el.getBoundingClientRect();
          return !el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
        })
        .map((el) => el.getAttribute("aria-label") ?? el.textContent.trim()),
    selector,
  );
}

/** A system's card on the map, by system ID. */
export function card(browser, systemId) {
  return browser.$(`.svelte-flow__node[data-id="${systemId}"]`);
}

/** Waits until no card or line is on its way (#688 section 7): an update
 * plays for ½ s, and a card can't be clicked or measured while it moves. */
export async function waitForRest(browser) {
  const moving = ["[style*='translate:']", "[style*='--opacity']", "[data-under]", ".leaving"];
  await waitForGone(browser, `.svelte-flow__node:is(${moving}), .svelte-flow__edge.leaving`, {
    timeoutMsg: "the map never came to rest",
  });
}

/** Waits for a card to show and the map to come to rest, and returns the
 * card. The map shows a system once the edit that adds it is on disk. */
export async function waitForCard(browser, systemId) {
  const found = await card(browser, systemId);
  await found.waitForDisplayed({
    timeout: WRITE_TIMEOUT,
    timeoutMsg: `system ${systemId} never showed on the map`,
  });
  await waitForRest(browser);
  return found;
}

/** Waits until the map shows `systemId` as the selected system. A field being
 * edited can hold the panel of another one meanwhile (ADR 0016 rule 6). */
export async function waitForSelected(browser, systemId) {
  await browser.waitUntil(
    () =>
      browser.execute(
        (id) => document.querySelector(`.svelte-flow__node[data-id="${id}"] .card.selected`) !== null,
        String(systemId),
      ),
    { timeoutMsg: `${systemId} never became the selected system` },
  );
}

/**
 * Waits until nothing on the page matches `selector`, in CSS. It asks the
 * page rather than WebKitWebDriver, whose element lookup can fail with a
 * stale element while what it finds is going away (#580, #668).
 */
export async function waitForGone(browser, selector, { timeout, timeoutMsg = `${selector} stayed on the page` } = {}) {
  await browser.waitUntil(
    () => browser.execute((selector) => document.querySelector(selector) === null, selector),
    { timeout, timeoutMsg },
  );
}

/** Waits until a system's card has left the map. */
export async function waitForCardGone(browser, systemId, timeout = WRITE_TIMEOUT) {
  await waitForGone(browser, `.svelte-flow__node[data-id="${systemId}"]`, {
    timeout,
    timeoutMsg: `system ${systemId} stayed on the map`,
  });
}

/**
 * A connection's ID: `low:high`, or `low:high@<system>/<sig>` for one
 * founded on a signature (`via`: `{ system, sig }`).
 */
export function connectionId(a, b, via = null) {
  const [low, high] = a < b ? [a, b] : [b, a];
  return via === null ? `${low}:${high}` : `${low}:${high}@${via.system}/${via.sig}`;
}

/** A connection's line on the map, by its ends (and founding signature). */
export function connection(browser, a, b, via = null) {
  return browser.$(`.svelte-flow__edge[data-id="${connectionId(a, b, via)}"]`);
}

/**
 * Waits until a connection's line is on the map (or, with `gone`, until it
 * isn't). It asks the page rather than WebKitWebDriver, whose element
 * lookup can fail with a stale element while the map is being redrawn.
 */
export async function waitForConnection(browser, a, b, { via = null, gone = false, timeout = WRITE_TIMEOUT, timeoutMsg } = {}) {
  const id = connectionId(a, b, via);
  await browser.waitUntil(
    async () =>
      (await browser.execute(
        (id) => document.querySelector(`.svelte-flow__edge[data-id="${id}"]`) !== null,
        id,
      )) !== gone,
    { timeout, timeoutMsg: timeoutMsg ?? `connection ${id} never ${gone ? "went" : "showed"}` },
  );
}

/** Waits until the label of the map's one line says `want`, a text or a
 * pattern, or with `null` until it has none. */
export async function waitForLabel(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(
        () => document.querySelector(".connection-label")?.textContent.replace(/\s+/g, " ").trim() ?? null,
      );
      return want instanceof RegExp ? last !== null && want.test(last) : last === want;
    },
    () => `the map's label never was ${want}; last: ${last}`,
    { timeout: WRITE_TIMEOUT },
  );
}

/** Waits until the lines between `a` and `b` are exactly the one with this ID. */
export async function waitForOnlyConnection(browser, a, b, via = null) {
  const id = connectionId(a, b, via);
  let last;
  await waitUntil(
    browser,
    async () => (last = await connectionsBetween(browser, a, b)).join() === id,
    () => `the only line was never ${id}; last: ${last.join() || "none"}`,
    { timeout: WRITE_TIMEOUT },
  );
}

/** The IDs of every connection line on the map between `a` and `b`. */
export function connectionsBetween(browser, a, b) {
  return browser.execute(
    (pair) =>
      [...document.querySelectorAll(".svelte-flow__edge")]
        .map((e) => e.getAttribute("data-id"))
        .filter((id) => id === pair || id.startsWith(`${pair}@`)),
    connectionId(a, b),
  );
}

/** The ghost card of the unknown system through `sig` in `systemId`. */
export function ghost(browser, systemId, sig) {
  return browser.$(`.svelte-flow__node[data-id="unknown:${systemId}/${sig}"]`);
}

/** Clicks an unknown system's card, and waits until the row of its signature
 * is open in the panel of the system it leads out of, `name`. Returns the row. */
export async function clickGhost(browser, name, systemId, sig) {
  await (await ghost(browser, systemId, sig)).click();
  await waitForPanel(browser, `System ${name}`);
  await waitForOpenRow(browser, sig);
  return signatureRow(browser, sig);
}

/** Waits until the wormhole's row that is open is `sig`'s, or none for null. */
export async function waitForOpenRow(browser, sig) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(
        () => document.querySelector("aside button.line[aria-expanded=true] strong")?.textContent.trim() ?? null,
      );
      return last === sig;
    },
    () => `the open row was never ${sig ?? "none"}; last: ${last}`,
  );
}

/** Waits until focus is on the card with this Svelte Flow node ID. */
export async function waitForFocusedCard(browser, id) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(() => {
        const el = document.activeElement;
        return el?.matches(".svelte-flow__node") ? el.dataset.id : `${el?.tagName} ${el?.id}`;
      });
      return last === String(id);
    },
    () => `focus never went to the card ${id}; last: ${last}`,
  );
}

/** The dashed line to the unknown system through `sig` in `systemId`. */
export function ghostLine(browser, systemId, sig) {
  return browser.$(`.svelte-flow__edge[data-id="unknown:${systemId}/${sig}"]`);
}

/** The IDs (`unknown:<system>/<sig>`) of the ghost cards on the map, sorted. */
export function ghosts(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll(".svelte-flow__node-unknown")]
      .map((n) => n.getAttribute("data-id"))
      .sort(),
  );
}

/** Waits until the map's ghost cards are exactly `ids` (`<system>/<sig>`),
 * and the map has come to rest. */
export async function waitForGhosts(browser, ids, timeout = WRITE_TIMEOUT) {
  const want = ids.map((id) => `unknown:${id}`).sort();
  let last = [];
  await waitUntil(
    browser,
    async () => {
      last = await ghosts(browser);
      return JSON.stringify(last) === JSON.stringify(want);
    },
    () => `ghosts never were ${want}; last: ${last}`,
    { timeout },
  );
  await waitForRest(browser);
}

/** Whether `element`'s class list has `name`. */
export async function hasClass(element, name) {
  return ((await element.getAttribute("class")) ?? "").split(" ").includes(name);
}

/** The row of signature `sig` in the open system panel's list. */
export function signatureRow(browser, sig) {
  return browser.$(
    `//section[@aria-label="Signatures"]//li[.//strong[normalize-space(.)="${sig}"]]`,
  );
}

/** The side panel's default width, and its narrowest, in px (`panelWidth.ts`). */
const DEFAULT_WIDTH = 330;
const MIN_WIDTH = 240;

/** Waits until the side panel is `width` px wide, or as wide as the window
 * lets it be. */
async function waitForPanelWidth(browser, width) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(() => ({
        width: Math.round(document.querySelector("aside").getBoundingClientRect().width),
        most: Number(document.querySelector("[role=separator][aria-label='Resize panel']").getAttribute("aria-valuemax")),
      }));
      return last.width === Math.min(width, last.most);
    },
    () => `the panel never was ${width} px wide; last: ${last.width}, of at most ${last.most}`,
  );
}

/** Puts the side panel back to its default width: tests share what is saved. */
export async function resetPanelWidth(browser) {
  await browser.execute(() =>
    document
      .querySelector("[role='separator'][aria-label='Resize panel']")
      .dispatchEvent(new MouseEvent("dblclick", { bubbles: true })),
  );
  await waitForPanelWidth(browser, DEFAULT_WIDTH);
}

/** Makes the side panel, on the right, as narrow as it goes. */
export async function narrowPanel(browser) {
  await browser.execute(() => {
    const edge = document.querySelector("[role=separator][aria-label='Resize panel']");
    for (let i = 0; i < 40; i++) edge.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
  });
  await waitForPanelWidth(browser, MIN_WIDTH);
}

/**
 * Whether what shows on a signature's line (kind icon with sig ID, name and
 * remove; or a wormhole's icon, sig ID, hole type, system and state) is on
 * one line, in that order and inside the panel; and the width of its name,
 * a wormhole's being its system's (#363, #588).
 */
export async function signatureLine(browser, sig) {
  return browser.execute((li) => {
    const row = li.querySelector(".row, .line");
    const parts = [
      ...(row.matches(".line") ? row.children : row.querySelectorAll(".kind-toggle, input, .remove")),
    ].map((e) => e.getBoundingClientRect());
    const box = row.getBoundingClientRect();
    const middle = (r) => r.y + r.height / 2;
    return {
      oneLine: parts.every(
        (r, i) =>
          Math.abs(middle(r) - middle(parts[0])) < 4 &&
          r.right <= box.right + 1 &&
          (i === 0 || r.left >= parts[i - 1].right),
      ),
      nameWidth: row.querySelector("input, .name").getBoundingClientRect().width,
    };
  }, await signatureRow(browser, sig));
}

/** The button that a wormhole's row in the open system panel is. */
export async function wormholeButton(browser, sig) {
  return (await signatureRow(browser, sig)).$("button.line");
}

/** Opens a wormhole's row in the open system panel if it is closed, and
 * returns the row. */
export async function openWormhole(browser, sig) {
  const button = await wormholeButton(browser, sig);
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  const row = await signatureRow(browser, sig);
  await (await row.$("[role=group]")).waitForDisplayed({ timeoutMsg: `${sig}'s row never opened` });
  return row;
}

/** Opens a wormhole's row and the details in it: its far side, its name and
 * kind, when it was first seen, and Collapsed and Remove. By keyboard, as a
 * change that is still to show can move the button from under a click. Returns
 * the row. */
export async function openDetails(browser, sig) {
  const row = await openWormhole(browser, sig);
  const details = await row.$("button=Details");
  if ((await details.getAttribute("aria-expanded")) !== "true") {
    await focusOn(browser, details);
    await browser.keys("Enter");
  }
  await (await row.$("button.details[aria-expanded=true]")).waitForExist({ timeoutMsg: `${sig}'s details never opened` });
  return row;
}

/**
 * Opens a wormhole's row and the "Leads to" search in it, behind "Change"
 * once it is known where the hole leads, and returns the row.
 */
export async function openLeadsTo(browser, sig) {
  const row = await openWormhole(browser, sig);
  const change = await row.$("button=Change");
  if (await change.isExisting()) await change.click();
  await (await row.$('input[placeholder="Leads to"]')).waitForDisplayed();
  return row;
}

/**
 * Waits until a wormhole's line in the open system panel says it leads to
 * `expected`: a system's name, "?", or for a conflicting claim a pattern for
 * its question. What else the row says, a search or a question, doesn't
 * count.
 */
export async function waitForLeadsTo(browser, sig, expected, timeout = WRITE_TIMEOUT) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(
        (sig) =>
          [...document.querySelectorAll("section[aria-label=Signatures] button.line")]
            .find((line) => line.querySelector("strong").textContent.trim() === sig)
            ?.querySelector(".name")
            .textContent.trim() ?? null,
        sig,
      );
      return typeof expected === "string" ? last === expected : last !== null && expected.test(last);
    },
    () => `${sig} never led to ${expected}; last: ${last}`,
    { timeout },
  );
}

/** Waits until a wormhole's line says this. Read from the page, as WebDriver
 * leaves a name out that may be cut off. */
export async function waitForLine(browser, sig, pattern) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute((el) => el.innerText.replace(/\s+/g, " ").trim(), await wormholeButton(browser, sig));
      return pattern.test(last);
    },
    () => `${sig}'s line never matched ${pattern}; last: "${last}"`,
    { timeout: WRITE_TIMEOUT },
  );
}

/** What has focus: "row ABC-123" for a wormhole's button, or else the
 * control's label or text. */
export function focused(browser) {
  return browser.execute(() => {
    const el = document.activeElement;
    if (el === null || el === document.body) return "body";
    const sig = el.matches("button.line") ? el.querySelector("strong") : null;
    if (sig) return `row ${sig.textContent.trim()}`;
    return (
      el.getAttribute("aria-label") ??
      el.closest("label")?.querySelector(".label")?.textContent.trim() ??
      el.textContent.trim()
    );
  });
}

export async function waitForFocus(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () => (last = await focused(browser)) === want,
    () => `focus never went to ${want}; last: ${last}`,
  );
}

/** Runs one of Rust's commands on the active map, as another control or
 * member would. */
export function invoke(browser, command, args) {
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

/** Puts focus on `element`, as Tab would. */
export function focusOn(browser, element) {
  return browser.execute((el) => el.focus(), element);
}

/** Picks a kind in a wormhole's opened row, by keyboard so that focus is in
 * the row, and waits until its signature's row shows it. A warning can come
 * with it and push down what is below, from under the next click. */
export async function pickKind(browser, sig, kind) {
  const row = await openDetails(browser, sig);
  await focusOn(browser, await row.$(".kind-toggle"));
  await browser.keys("Enter");
  const option = await row.$(`.//*[@role="menu"]//button[normalize-space(.)="${kind}"]`);
  await option.waitForDisplayed();
  await focusOn(browser, option);
  await browser.keys("Enter");
  await (await (await signatureRow(browser, sig)).$(`.kind-toggle[aria-label="Kind of ${sig}: ${kind}"]`)).waitForExist({
    timeout: WRITE_TIMEOUT,
    timeoutMsg: `${sig}'s kind never became ${kind}`,
  });
}

/**
 * Waits until a wormhole's closed line marks exactly this: `warned`, the
 * reason of its ⚠, and `missing`, what its dot names; `null` for no mark.
 * Each is the mark's tooltip, and in the line's accessible description.
 */
export async function waitForMarks(browser, sig, { warned = null, missing = null }) {
  const want = JSON.stringify([warned, missing, [warned, missing].filter(Boolean).join(" ")]);
  let last;
  await waitUntil(
    browser,
    async () => {
      last = JSON.stringify(
        await browser.execute((line) => {
          const title = (selector) => line.querySelector(selector)?.getAttribute("title") ?? null;
          const described = document.getElementById(line.getAttribute("aria-describedby"))?.textContent ?? "";
          return [title(".warn-mark"), title(".dot"), described];
        }, await wormholeButton(browser, sig)),
      );
      return last === want;
    },
    () => `${sig}'s line never was marked ${want}; last: ${last}`,
    { timeout: WRITE_TIMEOUT },
  );
}

/** Names the system a wormhole leads to from its row's "Leads to". */
export async function leadToFromRow(browser, sig, system) {
  const row = await openLeadsTo(browser, sig);
  await searchAndPick(browser, "Leads to", system, row);
  return row;
}

/**
 * Clicks the middle of `element` with the pointer, as a user would: what
 * gets the click is whatever is on top there, not necessarily `element`.
 */
export async function clickMiddleOf(browser, element) {
  const { x, y } = await browser.execute((el) => {
    const r = el.getBoundingClientRect();
    return { x: Math.round(r.x + r.width / 2), y: Math.round(r.y + r.height / 2) };
  }, element);
  await browser.action("pointer").move({ x, y, origin: "viewport" }).down().up().perform();
}

/**
 * The spot on screen that is `share` (0 to 1) of the way along the line with
 * ID `edgeId`, on its whole way even where it has a gap (#688 D20). Worked out
 * from the map's pan and zoom, as `getScreenCTM` is off in WebKitGTK while the
 * map is zoomed.
 */
export function spotOnLine(browser, edgeId, share) {
  return browser.execute(
    (id, share) => {
      const line = document.querySelector(`.svelte-flow__edge[data-id="${id}"] .svelte-flow__edge-interaction`);
      const p = line.getPointAtLength(line.getTotalLength() * share);
      const map = document.querySelector(".svelte-flow").getBoundingClientRect();
      const { e, f, a: zoom } = new DOMMatrix(document.querySelector(".svelte-flow__viewport").style.transform);
      return { x: Math.round(map.left + e + p.x * zoom), y: Math.round(map.top + f + p.y * zoom) };
    },
    edgeId,
    share,
  );
}

/**
 * Clicks a connection's line a quarter of the way along, clear of a label in
 * its middle (a label at either end opens the connection too).
 * WebKitWebDriver won't click SVG elements, so this clicks the spot with the
 * pointer, on the line itself so it works on a curved line too.
 */
export async function clickConnection(browser, a, b, via = null) {
  await waitForRest(browser);
  const { x, y } = await spotOnLine(browser, connectionId(a, b, via), 1 / 4);
  await browser
    .action("pointer")
    .move({ x, y, origin: "viewport" })
    .down()
    .up()
    .perform();
}

/** Clicks the line to an unknown system most of the way along, clear of the
 * system it leads out of. */
export async function clickGhostLine(browser, systemId, sig) {
  await waitForRest(browser);
  const { x, y } = await spotOnLine(browser, `unknown:${systemId}/${sig}`, 3 / 4);
  await browser.action("pointer").move({ x, y, origin: "viewport" }).down().up().perform();
}

/** The open side panel (a system's or a connection's). */
export function panel(browser) {
  return browser.$("aside");
}

/**
 * Waits until the open side panel is the one labelled `label`, or none for
 * null. Asks the page, as WebKitWebDriver's lookups can fail while panels
 * swap.
 */
export async function waitForPanel(browser, label) {
  await browser.waitUntil(
    () =>
      browser.execute(
        (label) => (document.querySelector("aside")?.getAttribute("aria-label") ?? null) === label,
        label,
      ),
    { interval: 50, timeoutMsg: `the open panel was never ${label ?? "none"}` },
  );
}

/** Waits for the notice that contains `text`. */
export async function waitForNotice(browser, text, timeout = 10000) {
  const notice = await browser.$(`//ul[contains(@class, "notices")]/li[contains(., "${text}")]`);
  await notice.waitForDisplayed({ timeout, timeoutMsg: `no notice saying "${text}"` });
  return notice;
}

/**
 * Waits for the notice that a scan was pasted into the system named `system`,
 * with `summary` as what came of it ("2 added", "nothing new"). Rust sends it
 * once the scan is on disk, so it may take as long as a write.
 */
export function waitForScanPasted(browser, system, summary) {
  return waitForNotice(browser, `Scan pasted into ${system}: ${summary}`, WRITE_TIMEOUT);
}

/**
 * Keeps the undo toast from running out, as the pointer over it does, until
 * it is used. Focus in it would too, but only until the test uses another
 * control: then the countdown goes on with the time that was left, and on a
 * slow machine it runs out (#479). The real pointer would end the hold in the
 * same way as it crosses the toast, so the toast doesn't hear it leave.
 */
export function holdToast(browser) {
  return browser.execute(() => {
    const toast = document.querySelector(".toast");
    toast.addEventListener("mouseleave", (e) => e.stopImmediatePropagation(), { capture: true });
    toast.dispatchEvent(new MouseEvent("mouseenter"));
  });
}

/** Waits for `element`'s text to match `pattern`, and returns the text. */
export async function waitForText(browser, element, pattern, timeout = 10000) {
  let last = "";
  await waitUntil(
    browser,
    async () => {
      last = await element.getText();
      return pattern.test(last);
    },
    () => `text never matched ${pattern}; last: "${last}"`,
    { timeout },
  );
  return last;
}

/** Waits until the character `name` is shown on `systemId`'s card, selected. */
export async function waitForCharacterOn(browser, systemId, systemName, name) {
  const found = await waitForCard(browser, systemId);
  await waitForText(browser, await found.$(".characters"), new RegExp(`^${name}`), 20000);
  await browser.waitUntil(
    async () => (await (await found.$(".card")).getAttribute("class")).includes("selected"),
    { timeoutMsg: `${systemId} never became the selected system` },
  );
  await (await browser.$(`aside[aria-label="System ${systemName}"]`))
    .waitForDisplayed();
}

/** The header's Characters button, whose name says what is wrong. */
export function charactersButton(browser) {
  return browser.$("header button[aria-label^='Characters: ']");
}

/** Opens the characters menu if it is closed. */
export async function openCharacters(browser) {
  const button = await charactersButton(browser);
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  return browser.$("[role=region][aria-label=Characters]");
}

/** Closes the characters menu if it is open. */
export async function closeCharacters(browser) {
  const button = await charactersButton(browser);
  if ((await button.getAttribute("aria-expanded")) === "true") await button.click();
}

/** What the characters `panel` shows of `name`, once it is listed, after
 * picking it there if another one shows. */
export async function showCharacter(panel, name) {
  const row = panel.$(
    `.//div[contains(@class, "picked") and @aria-label="${name}"]//div[contains(@class, "character") and not(@hidden)]`,
  );
  await panel.waitUntil(
    async () => {
      if (await row.isExisting()) return true;
      // From inside the page: a push can draw the list again at any time.
      await panel.execute((panel, name) => {
        const named = (el) => el.textContent.trim().startsWith(name);
        const entry = [...panel.querySelectorAll("nav > button")].find(named);
        if (entry) entry.click();
        const option = [...panel.querySelectorAll("select option")].find(named);
        if (option) {
          const select = option.closest("select");
          select.value = option.value;
          select.dispatchEvent(new Event("change", { bubbles: true }));
        }
      }, name);
      return row.isExisting();
    },
    { timeout: WRITE_TIMEOUT, timeoutMsg: `the characters menu never showed ${name}` },
  );
  return row;
}

/** Waits until the Characters button is at `level`, as `waitForNetwork`. */
export function waitForCharacters(browser, level, pattern, timeout) {
  return waitForHealth(browser, "Characters", level, pattern, timeout);
}

/**
 * Clicks a character's switch, given its checkbox, on the label around it.
 * The label is as wide as the row, so the click still hits it if something
 * moves by the checkbox's width meanwhile (#711).
 */
export async function pressSwitch(checkbox) {
  await (await checkbox.$("..")).click();
}

/** The map toolbar's count of `kind` ("online" or "offline") characters. */
export function presenceCount(browser, kind) {
  return browser.$(`.toolbar button.${kind}-count`);
}

/** Waits until `count` characters are `kind`, as the toolbar counts them. */
export async function waitForPresenceCount(browser, kind, count, timeout = 20000) {
  const button = await presenceCount(browser, kind);
  await browser.waitUntil(async () => (await button.getText()) === `${count} ${kind}`, {
    timeout,
    timeoutMsg: `the toolbar never counted ${count} ${kind}`,
  });
}

/** Opens the list under a count if it is closed, and returns it. */
export async function openPresence(browser, kind) {
  const button = await presenceCount(browser, kind);
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  const panel = await browser.$(`.${kind}-panel`);
  await panel.waitForDisplayed();
  return panel;
}

/** The header's Network button, whose name says what is wrong. */
export function networkButton(browser) {
  return browser.$("header button[aria-label^='Network: ']");
}

/** Waits until the Network button is at `level` ("ok", "trouble" or
 * "failed"), and its name after "Network: " matches `pattern`. */
export function waitForNetwork(browser, level, pattern, timeout) {
  return waitForHealth(browser, "Network", level, pattern, timeout);
}

async function waitForHealth(browser, menu, level, pattern, timeout = 30000) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute((name) => {
        const button = document.querySelector(`header button[aria-label^='${name}']`);
        return button && { level: button.dataset.level, text: button.ariaLabel.replace(name, "") };
      }, `${menu}: `);
      return last?.level === level && pattern.test(last.text);
    },
    () => `the ${menu} button was never at ${level} with ${pattern}; last: ${JSON.stringify(last)}`,
    { timeout },
  );
}

/** Opens the Network menu if it is closed, and returns its panel. */
export async function openNetwork(browser) {
  const button = await networkButton(browser);
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  const panel = await browser.$(".network-panel");
  await panel.waitForDisplayed();
  return panel;
}

export async function closeNetwork(browser) {
  const button = await networkButton(browser);
  if ((await button.getAttribute("aria-expanded")) === "true") await button.click();
}

/** Waits for Tor: until then, the Network button's name has it as wrong. */
export async function waitForTor(browser) {
  await browser.waitUntil(
    async () => {
      const button = await networkButton(browser);
      return (await button.isExisting()) && !/\bTor\b/.test(await button.getAttribute("aria-label"));
    },
    { timeout: 10000, timeoutMsg: "Tor never connected" },
  );
}

/** Opens the join dialog from the empty state or the Map menu. */
export async function openJoin(browser) {
  await pressMapButton(browser, "Join a map…");
  const dialog = await browser.$("dialog[open]");
  await dialog.waitForDisplayed();
  return dialog;
}

/**
 * Copies an invite to the active map from its Map menu, and returns it.
 *
 * An invite copied earlier would still be on the clipboard, and can't be told
 * from the new one, so other text takes its place first (#564).
 *
 * The app makes the invite once the map's writes before it are done, such as
 * a character just switched on being written to the roster.
 */
export async function copyInvite(app) {
  const browser = app.browser;
  await app.setClipboard("no invite yet");
  const menu = await openMapMenu(browser);
  await (await menu.$("button=Copy invite")).click();
  let invite = "";
  await browser.waitUntil(
    async () => {
      invite = await app.clipboardText();
      return /^polarized:[a-z2-7]+$/.test(invite);
    },
    { timeout: WRITE_TIMEOUT, timeoutMsg: "the invite never reached the clipboard" },
  );
  await closeMapMenu(browser);
  return invite;
}

/** Pastes `invite` into the join dialog and joins. */
export async function joinMap(browser, invite) {
  const dialog = await openJoin(browser);
  await (await dialog.$("textarea")).setValue(invite);
  await (await dialog.$("button=Join")).click();
  await waitForMapSaved(dialog);
}

/** Adds a home, and fits the view to it once the edit is on disk: without a
 * system on the map there is no button for that. */
export async function addHome(browser, name, id) {
  await searchAndPick(browser, "Add a home", name);
  await (await card(browser, id)).waitForExist({
    timeout: WRITE_TIMEOUT,
    timeoutMsg: `home ${id} never got on the map`,
  });
  await fitView(browser);
  await waitForCard(browser, id);
}

const JITA = 30000142;

/** Creates a map with Jita as home, selected, and pastes `scan` there. */
export async function startInJita(browser, name, scan = null) {
  await createMap(browser, name);
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  if (scan !== null) await paste(browser, scan);
}

/** `startInJita` with the wormholes `sigs` there, once the map shows them, and
 * the side panel at its default width. */
export async function startWithWormholes(browser, name, ...sigs) {
  await startInJita(browser, name, wormholeScan(...sigs));
  await waitForGhosts(browser, sigs.map((sig) => `${JITA}/${sig}`));
  await resetPanelWidth(browser);
}

/** Waits for a card that arrives by sync, fitting the view as it may land off screen. */
export async function waitForSyncedCard(browser, id) {
  await browser.waitUntil(
    async () => {
      await fitView(browser);
      return (await browser.$(`.svelte-flow__node[data-id="${id}"]`)).isDisplayed();
    },
    { timeout: 30000, timeoutMsg: `system ${id} never arrived by sync` },
  );
}

/** The colour CSS variable `variable` (`--eol-4h`) stands for, as computed. */
export function variableColour(browser, variable) {
  return browser.execute((variable) => {
    const probe = document.createElement("span");
    probe.style.color = `var(${variable})`;
    document.body.append(probe);
    const colour = getComputedStyle(probe).color;
    probe.remove();
    return colour;
  }, variable);
}

/**
 * The stroke colour of the map line with ID `edgeId` (`connectionId`, or
 * `unknown:<system>/<sig>`). It asks the page by selector: the line is
 * redrawn often, which leaves a WebDriver element stale.
 */
export function lineStroke(browser, edgeId) {
  return browser.execute(
    (id) => getComputedStyle(document.querySelector(`.svelte-flow__edge[data-id="${id}"] .svelte-flow__edge-path`)).stroke,
    edgeId,
  );
}

/** The text colour of the element `selector` finds, asked by selector. */
export function textColour(browser, selector) {
  return browser.execute((selector) => getComputedStyle(document.querySelector(selector)).color, selector);
}

/**
 * Waits until the map line with ID `edgeId` and the text of every element
 * `selectors` find are all in the colour of CSS variable `variable`.
 */
export async function waitForColours(browser, variable, edgeId, selectors) {
  const want = await variableColour(browser, variable);
  let last;
  await waitUntil(
    browser,
    async () => {
      last = [await lineStroke(browser, edgeId)];
      for (const selector of selectors) last.push(await textColour(browser, selector));
      return last.every((c) => c === want);
    },
    () => `line ${edgeId} and ${selectors.join(", ")} aren't all ${variable} (${want}): ${last}`,
  );
}

/** The top bar's Settings toggle. */
export function gear(browser) {
  return browser.$("button[aria-label='Open settings']");
}

/** Opens the Settings panel if it is closed, and returns it. */
export async function openSettings(browser) {
  const button = await gear(browser);
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  const panel = await browser.$(".settings-panel");
  await panel.waitForDisplayed();
  return panel;
}

/** Opens Settings if it is closed, shows `group` ("Map view") in it, and
 * returns the element with its settings. */
export async function openSettingsGroup(browser, group) {
  return showGroup(browser, await openSettings(browser), group);
}

/** Opens the Network menu if it is closed, shows `group` ("Peers") in it, and
 * returns the element with its contents. */
export async function openNetworkGroup(browser, group) {
  return showGroup(browser, await openNetwork(browser), group);
}

/** Picks `group` in `panel`, a menu in groups, from the list or from the
 * select that a narrow panel has instead. Returns the element with the
 * group's contents, whose name starts with the group's ("Peers of Home"). */
async function showGroup(browser, panel, group) {
  const select = await panel.$(".groups select");
  if (await select.isExisting()) {
    const value = await browser.execute(
      (el, group) => [...el.options].find((o) => o.textContent.startsWith(group)).value,
      select,
      group,
    );
    await select.selectByAttribute("value", value);
  } else {
    await (await panel.$(`.//nav//button[starts-with(normalize-space(.), "${group}")]`)).click();
  }
  const shown = await panel.$(`.picked[aria-label^="${group}"]`);
  await shown.waitForDisplayed();
  return shown;
}

/** What the groups in the open `panel`, Settings or the Network menu, are at,
 * as its list says it: "Kills: Off". */
export function groupValues(browser, panel = ".settings-panel") {
  return browser.execute((panel) =>
    [...document.querySelectorAll(`${panel} nav > button`)].map((button) =>
      [...button.childNodes].map((n) => n.textContent.trim()).filter(Boolean).join(": "),
    ),
    panel,
  );
}

/** Presses − or + until text size reads `percent`, and closes Settings. */
export async function setTextSize(browser, percent) {
  const panel = await openSettingsGroup(browser, "Appearance");
  const shown = async () => Number.parseInt(await (await panel.$("output")).getText(), 10);
  while ((await shown()) !== percent) {
    const label = (await shown()) < percent ? "Increase text size" : "Decrease text size";
    await (await panel.$(`button[aria-label='${label}']`)).click();
  }
  await (await gear(browser)).click();
}

/** What the UI saves, by its key in the webview's storage: the Settings
 * panel's, auto-centre, and how the Destinations box, the signatures and the
 * anomalies were left. */
const SETTINGS = [
  "textSize",
  "theme",
  "panelSide",
  "panelWidth",
  "notificationCorner",
  "layout",
  "treeDirection",
  "lineSignature",
  "lineSize",
  "lineTimeLeft",
  "lineMass",
  "autoCentre",
  "destinationsFolded",
  "signatureOrder",
  "anomalyOrder",
];

/** Runs `body`, then puts the settings back: tests share what is saved. */
export async function restoringSettings(app, body) {
  try {
    await body();
  } finally {
    await app.browser
      ?.execute((keys) => keys.forEach((k) => localStorage.removeItem(`polarized.${k}`)), SETTINGS)
      .catch(() => {});
    // The next test would start with them. Only said, as throwing it would
    // hide why `body` failed.
    const gone = Object.fromEntries(SETTINGS.map((k) => [k, null]));
    if (app.browser) {
      await waitForWritten(app.browser, gone).catch((e) => console.error("settings are left behind:", e));
    }
  }
}

/** Each select in Settings by its accessible name: the group it is in and,
 * if Rust keeps the setting, where `get_installation` has it. */
const SELECTS = {
  Theme: { group: "Appearance" },
  Layout: { group: "Map view" },
  "Tree direction": { group: "Map view" },
  "Side panel": { group: "Map view" },
  Notifications: { group: "Map view" },
  "Prefer routes that are": { group: "Routes", kept: ["routes", "preference"] },
  "End-of-life connections that routes use": { group: "Routes", kept: ["routes", "eol"] },
  "Low-mass connections that routes use": { group: "Routes", kept: ["routes", "mass"] },
  "Smallest hole for routes": { group: "Routes", kept: ["routes", "smallest_hole"] },
  "Kills from zKillboard": { group: "Kills", kept: ["kills", "choice"] },
};

/** The select for `setting`, with its group showing in Settings. */
export async function settingSelect(browser, setting) {
  const group = await openSettingsGroup(browser, SELECTS[setting].group);
  return group.$(`.//select[@aria-label="${setting}" or @id=//label[normalize-space(.)="${setting}"]/@for]`);
}

/** The selects of the group that shows in Settings, by accessible name:
 * their options, with the picked one in brackets. */
export function shownSelects(browser) {
  return browser.execute(() =>
    Object.fromEntries(
      [...document.querySelectorAll(".settings-panel [role=group] select")].map((select) => [
        select.getAttribute("aria-label") ?? select.labels[0].textContent,
        [...select.options].map((o) => (o.selected ? `[${o.textContent}]` : o.textContent)).join(", "),
      ]),
    ),
  );
}

/**
 * Picks `option` for `setting` in the Settings panel, and closes it once the
 * app has taken it. A select shows it before that, so for a setting that Rust
 * keeps this waits for what Rust says.
 */
export async function pickSetting(browser, setting, option) {
  const select = await settingSelect(browser, setting);
  await select.selectByVisibleText(option);
  const { kept } = SELECTS[setting];
  if (kept) {
    const want = await select.getValue();
    await browser.waitUntil(
      async () => {
        const installation = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_installation"));
        return installation[kept[0]][kept[1]] === want;
      },
      { timeout: WRITE_TIMEOUT, timeoutMsg: `${setting} was never ${option}` },
    );
  }
  await (await gear(browser)).click();
  await (await browser.$(".settings-panel")).waitForExist({ reverse: true });
}

/**
 * What can't be seen or reached: anything outside the map canvas that runs
 * past the window, or past a box that cuts it off without scrolling to it.
 * Nothing should need scrolling sideways. The map switcher may shorten its
 * name, and a field its text.
 */
export function cutOff(browser) {
  return browser.execute(() => {
    const problems = [];
    const page = document.documentElement;
    if (page.scrollHeight > innerHeight) problems.push(`the page is ${page.scrollHeight} high in ${innerHeight}`);
    if (page.scrollWidth > innerWidth) problems.push(`the page is ${page.scrollWidth} wide in ${innerWidth}`);
    const name = (el) => {
      const label = el.getAttribute("aria-label") ?? el.textContent.trim().replace(/\s+/g, " ").slice(0, 40);
      return `<${el.tagName.toLowerCase()} class="${el.getAttribute("class") ?? ""}"> ${label}`;
    };
    const modal = document.querySelector("dialog[open]");
    for (const el of (modal ?? document.querySelector(".shell")).querySelectorAll("*")) {
      if (el.closest(".svelte-flow, .visually-hidden, .resize, .switcher, option, svg *")) continue;
      const r = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      if (/auto|scroll/.test(style.overflowX) && !el.matches("input, textarea") && el.scrollWidth > el.clientWidth) {
        problems.push(`${name(el)}: scrolls sideways, ${el.scrollWidth} wide in ${el.clientWidth}`);
      }
      if (r.width === 0 || r.height === 0 || style.visibility === "hidden") continue;
      let [left, right, top, bottom] = [0, innerWidth, 0, innerHeight];
      let scrolls = false;
      for (let box = el.parentElement; box; box = box.parentElement) {
        const { overflowX, overflowY } = getComputedStyle(box);
        if (overflowX === "visible" && overflowY === "visible") continue;
        const b = box.getBoundingClientRect();
        left = Math.max(left, b.left);
        right = Math.min(right, b.right);
        if (overflowY === "auto" || overflowY === "scroll") scrolls = true;
      }
      if (r.left < left - 1 || r.right > right + 1) {
        problems.push(`${name(el)}: ${Math.round(r.left)}–${Math.round(r.right)} in ${Math.round(left)}–${Math.round(right)}`);
      } else if (!scrolls && (r.top < top - 1 || r.bottom > bottom + 1)) {
        problems.push(`${name(el)}: down to ${Math.round(r.bottom)} of ${bottom}`);
      } else if (el.matches("button, p, h1, h2, h3, h4, label, li") && el.scrollWidth > el.clientWidth + 1 && style.display !== "inline" && style.display !== "contents") {
        problems.push(`${name(el)}: its content is ${el.scrollWidth} wide in ${el.clientWidth}`);
      }
      // A select can't wrap: what it shows must fit beside its arrow.
      if (el.matches("select")) {
        const ruler = document.createElement("canvas").getContext("2d");
        ruler.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
        const wide = ruler.measureText(el.selectedOptions[0]?.textContent.trim() ?? "").width;
        const room = el.clientWidth - Number.parseFloat(style.paddingLeft) - Number.parseFloat(style.paddingRight);
        if (wide > room + 1) problems.push(`${name(el).slice(0, 60)}: “${el.selectedOptions[0].textContent.trim()}” is ${Math.round(wide)} wide in ${Math.round(room)}`);
      }
    }
    return problems;
  });
}

export { assert };
