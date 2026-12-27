// The Destinations box over the map (#614), as the tests see it.

import { waitUntil } from "./ui.js";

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

/** The heading's link with which routes are preferred. */
export function preferenceLink(browser) {
  return browser.$(BOX).$("header button.link");
}
