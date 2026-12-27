// The Destinations box over the map (#614), as the tests see it.

import { isDeepStrictEqual } from "node:util";

import { focusOn, searchAndPick, waitUntil } from "./ui.js";

/** The box, by CSS. */
export const BOX = "section[aria-labelledby='destinations-heading']";

/** The toolbar's button that opens and closes the box. */
export function destinationsButton(browser) {
  return browser.$("button.destinations-toggle");
}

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
    { timeout: 20000 },
  );
}

/** The icon on `system`'s line that puts it on the private list or takes it off. */
export function privateIcon(browser, system) {
  return browser.$(`${BOX} li[data-system="${system}"] button.private`);
}

/** The icon on `system`'s line that puts it on every member's list or takes
 * it off, which only whoever may edit map-wide destinations has. */
export function mapWideIcon(browser, system) {
  return browser.$(`${BOX} li[data-system="${system}"] button.map-wide`);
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
