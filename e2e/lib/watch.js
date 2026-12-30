// Watches a card in every frame while an update plays.

import { waitForRest } from "./ui.js";

/** Notes where `systemId`'s card is on screen in every frame from now on, and
 * where it is on the map. */
export function watch(browser, systemId) {
  return browser.execute((id) => {
    const seen = (window.__seen = { left: [], top: [], map: new Set() });
    const look = () => {
      if (window.__seen !== seen) return;
      const element = document.querySelector(`.svelte-flow__node[data-id="${id}"]`);
      const { left, top } = element.getBoundingClientRect();
      seen.left.push(left);
      seen.top.push(top);
      seen.map.add(element.style.transform);
      requestAnimationFrame(look);
    };
    look();
  }, String(systemId));
}

/** How far the watched card went on screen, in px, and whether it got another
 * place on the map. */
export async function watched(browser) {
  await waitForRest(browser);
  return browser.execute(async () => {
    // At least one look at the map at rest: with reduced motion that is all.
    for (let i = 0; i < 2; i++) await new Promise(requestAnimationFrame);
    const { left, top, map } = window.__seen;
    window.__seen = null;
    const spread = (all) => Math.max(...all) - Math.min(...all);
    return { off: Math.hypot(spread(left), spread(top)), moved: map.size > 1 };
  });
}
