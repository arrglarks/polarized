// The Destinations box over the map (#614), as the tests see it.

import { isDeepStrictEqual } from "node:util";

import { focusOn, searchAndPick, waitUntil, WRITE_TIMEOUT } from "./ui.js";

/** The box, by CSS. */
export const BOX = "section[aria-labelledby='destinations-heading']";

/** The toolbar's button that opens and closes the box. */
export function destinationsButton(browser) {
  return browser.$("button.destinations-toggle");
}

/** The heading's button, which folds the box to one line and unfolds it, by CSS. */
export const FOLD = `${BOX} h2 button`;

/** Waits until the box is folded to its heading, or shows its list, and
 * tells assistive technology which. */
export async function waitForFolded(browser, folded) {
  await browser.waitUntil(
    () =>
      browser.execute(
        (box, button, folded) =>
          document.querySelector(button)?.getAttribute("aria-expanded") === String(!folded) &&
          (document.querySelector(`${box} ul`) === null) === folded,
        BOX,
        FOLD,
        folded,
      ),
    { timeoutMsg: `the box was never ${folded ? "folded" : "unfolded"}` },
  );
}

/** Shows a stand-in list of `n` destinations, longer than any window. With
 * `jumps`, the first one is picked, and its route is that long, with many
 * legs and both notes. */
export async function showMany(browser, n, jumps = null) {
  await browser.execute(async (n, jumps) => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const topic = await invoke("get_destinations");
    const list = [...Array(n).keys()].map((i) => ({
      ...topic.list[0],
      system_id: i + 1,
      system_name: `S${i + 1}`,
      is_start: false,
      main: { jumps: i + 1, high_sec: i % 3, low_sec: i % 4, null_sec: i % 5, j_space: i % 6 },
      doubtful: i % 7 === 0 ? { jumps: i, high_sec: 0, low_sec: 0, null_sec: 0, j_space: i } : null,
    }));
    const hole = { kind: "Connection", size: "M", mass: null, doubtful: false, estimate: null };
    const systems = [...Array((jumps ?? 0) + 1).keys()].map((i) => ({
      system_id: i + 1001,
      system_name: `R${i + 1}`,
      region: "The Forge",
      security: "0.9",
      class: "HS",
      space: "HighSec",
      entered:
        i === 0 ? null : i % 5 === 0 ? { ...hole, id: `stand-in-${i}`, sig_id: "ABC-123" } : { kind: "Gate" },
    }));
    const notes = [{ kind: "GateLock" }, { kind: "Standing", system_name: "R2" }];
    const picked = jumps === null ? null : { system_id: 1, main: { systems, notes }, doubtful: null };
    await invoke("plugin:event|emit", { event: "destinations", payload: { ...topic, list, picked } });
  }, n, jumps);
  await browser.waitUntil(async () => (await browser.$$(`${BOX} li`).length) === n, {
    timeoutMsg: "the stand-in list never showed",
  });
  await (await browser.$(RIBBON)).waitForExist({ reverse: jumps === null });
}

/** What the box says instead of a start while there is none. */
export const SELECT = "Select a system to see routes.";

/** What the box says as it is read out: where routes start, or `null`, then
 * a sentence for each line. `null` while the box is closed. */
export function destinations(browser) {
  return browser.execute((box) => {
    const el = document.querySelector(box);
    if (!el) return null;
    const start = el.querySelector("p")?.textContent.trim() ?? null;
    const lines = [...el.querySelectorAll("li .line .visually-hidden")];
    return [start, ...lines.map((line) => line.textContent.trim())];
  }, BOX);
}

/** Waits until the box says exactly this. */
export async function waitForDestinations(browser, start, ...lines) {
  const want = JSON.stringify([start, ...lines]);
  let last;
  await waitUntil(
    browser,
    async () => (last = JSON.stringify(await destinations(browser))) === want,
    () => `the box never said ${want}; last: ${last}`,
    { timeout: WRITE_TIMEOUT },
  );
}

/** The icon on `system`'s line that puts it on the private list or takes it off. */
export function privateIcon(browser, system) {
  return browser.$(`${BOX} li[data-system="${system}"] button.private`);
}

/** The icon on `system`'s line that puts it on every member's list or takes
 * it off, by CSS. Only whoever may edit map-wide destinations has it. */
export function mapWideIconSelector(system) {
  return `${BOX} li[data-system="${system}"] button.map-wide`;
}

/** The icon that `mapWideIconSelector` names. */
export function mapWideIcon(browser, system) {
  return browser.$(mapWideIconSelector(system));
}

/** The mark that others have in its place, on a map-wide line. */
export function mapWideMark(browser, system) {
  return browser.$(`${BOX} li[data-system="${system}"] [aria-label="Map-wide destination"]`);
}

/** Presses `button` from the keyboard. */
export async function press(browser, button) {
  await focusOn(browser, button);
  await browser.keys("Enter");
}

/** What "+" and its search are called. */
export const ADD = "Add a private destination";

/** The "+" in the box's heading. */
export function plus(browser) {
  return browser.$(`${BOX} header button[aria-label="${ADD}"]`);
}

/** The search that "+" opens. */
export function search(browser) {
  return browser.$(`${BOX} input[placeholder="${ADD}"]`);
}

/** Adds `name` with "+", which must be closed, and closes the search. */
export async function addWithPlus(browser, name) {
  await (await plus(browser)).click();
  await searchAndPick(browser, ADD, name);
  await (await plus(browser)).click();
  await (await search(browser)).waitForExist({ reverse: true });
}

/** The heading's link with which routes are preferred. */
export function preferenceLink(browser) {
  return browser.$(BOX).$("header button.link");
}

/** The picked route's ribbon, by CSS. */
export const RIBBON = "section[aria-labelledby='route-heading']";

/** A destination's line in the box, by system ID: a button. */
export function destinationLine(browser, system) {
  return browser.$(`${BOX} li[data-system="${system}"] > .line`);
}

/** Waits until focus is on a destination's line. */
export async function waitForLineFocus(browser, system) {
  await browser.waitUntil(
    () =>
      browser.execute(
        (id) => document.activeElement?.closest(".line")?.parentElement.dataset.system === id,
        String(system),
      ),
    { timeoutMsg: `focus never went to ${system}'s line` },
  );
}

/** What the ribbon shows: what its heading and the text beside it say, its
 * link, if any, and how many systems are on the route. `null` when closed. */
export function ribbon(browser) {
  return browser.execute((ribbon) => {
    const el = document.querySelector(ribbon);
    if (!el) return null;
    const text = (part) => part.textContent.replace(/\s+/g, " ").trim();
    const link = el.querySelector("header .link");
    return {
      says: `${text(el.querySelector("h2"))}: ${text(el.querySelector("header > span"))}`,
      link: link && text(link),
      systems: el.querySelectorAll("ol button").length,
    };
  }, RIBBON);
}

/** Waits until the ribbon shows exactly this, as `ribbon` gives it. */
export async function waitForRibbon(browser, wanted) {
  const want = JSON.stringify(wanted);
  let last;
  await waitUntil(
    browser,
    async () => (last = JSON.stringify(await ribbon(browser))) === want,
    () => `the ribbon never showed ${want}; last: ${last}`,
  );
}

/** The ribbon's legs, as it says them. */
export function legs(browser) {
  return browser.execute(
    (legs) =>
      [...document.querySelectorAll(legs)].map((li) => li.textContent.replace(/\s+/g, " ").trim()),
    `${RIBBON} .legs li`,
  );
}

/** Waits until the ribbon has exactly these legs, each a pattern. */
export async function waitForLegs(browser, ...wanted) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await legs(browser);
      return last.length === wanted.length && wanted.every((want, i) => want.test(last[i]));
    },
    () => `the ribbon never had the legs ${wanted.join(", ")}; last: ${JSON.stringify(last)}`,
  );
}

/** The square of the `n`th system on the route, the start being 0. */
export function square(browser, n) {
  return browser.$(`${RIBBON} ol li:nth-child(${n + 1}) button`);
}

/** Waits until the ribbon names this system, as one that is pointed at, or
 * none with "". */
export async function waitForPointed(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () =>
      (last = await browser.execute(
        (ribbon) => document.querySelector(`${ribbon} .pointed`)?.textContent.trim(),
        RIBBON,
      )) === want,
    () => `the ribbon never named “${want}”; last: “${last}”`,
  );
}

/** The picked route's marks on the map: the lines drawn as accent-coloured
 * dashes, by connection, which of them move, and which of those from their
 * target to their source; the systems ringed, and the one ringed as pointed
 * at; and the tags where it leaves by gate, by system. */
export function routeOnMap(browser) {
  return browser.execute(() => {
    const probe = document.createElement("i");
    probe.style.color = "var(--accent)";
    document.body.append(probe);
    const accent = getComputedStyle(probe).color;
    probe.remove();
    const found = { dashes: [], move: [], back: [], rings: [], pointed: [], exits: {} };
    for (const edge of document.querySelectorAll(".svelte-flow__edge")) {
      const line = getComputedStyle(edge.querySelector(".svelte-flow__edge-path"));
      if (line.stroke !== accent || line.strokeDasharray === "none") continue;
      found.dashes.push(edge.dataset.id);
      if (line.animationName !== "none") found.move.push(edge.dataset.id);
      if (line.animationDirection === "reverse") found.back.push(edge.dataset.id);
    }
    for (const node of document.querySelectorAll(".svelte-flow__node")) {
      const ring = getComputedStyle(node, "::before");
      if (ring.content !== "none") {
        found[ring.borderTopStyle === "dashed" ? "rings" : "pointed"].push(Number(node.dataset.id));
      }
      const tags = [...node.querySelectorAll(".exit-tags > div")].map((t) => t.textContent.trim());
      if (tags.length > 0) found.exits[node.dataset.id] = tags.join(", ");
    }
    for (const list of [found.dashes, found.move, found.back]) list.sort();
    for (const list of [found.rings, found.pointed]) list.sort((a, b) => a - b);
    return found;
  });
}

/** Waits until the map marks the route exactly so. What is left out is none,
 * and dashes move unless it says otherwise. */
export async function waitForRouteOnMap(browser, wanted) {
  const { dashes = [], move = dashes, back = [], rings = [], pointed = [], exits = {} } = wanted;
  const want = { dashes: [...dashes].sort(), move: [...move].sort(), back, rings, pointed, exits };
  let last;
  await waitUntil(
    browser,
    async () => isDeepStrictEqual((last = await routeOnMap(browser)), want),
    () => `the map never marked ${JSON.stringify(want)}; last: ${JSON.stringify(last)}`,
  );
}
