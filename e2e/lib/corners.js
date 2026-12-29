// What lies over the map's corners (#447, #618), raised for a test.

import { FULL_SCAN, paste } from "./scans.js";
import { holdToast, signatureRow, waitForGhosts, waitForNotice, waitForText, WRITE_TIMEOUT } from "./ui.js";

/** Pushes an event to the UI as Rust does. */
export function push(browser, event, payload) {
  return browser.execute(
    (event, payload) => window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event, payload }),
    event,
    payload,
  );
}

/** Raises a prompt, a notice and the undo toast, held, in a map with the
 * panel of `system` open. */
export async function raiseAll(browser, system) {
  await paste(browser, FULL_SCAN);
  await (await browser.$("section.prompt")).waitForDisplayed({ timeout: WRITE_TIMEOUT });
  await waitForGhosts(browser, [`${system}/ABC-123`]);
  const removed = await signatureRow(browser, "DEF-456");
  await (await removed.$("button[aria-label='Remove DEF-456']")).click();
  await waitForText(browser, await browser.$(".toast"), /Deleted signature DEF-456/, WRITE_TIMEOUT);
  await holdToast(browser);
  // The map without it comes a moment later, and would replace a stand-in.
  await removed.waitForExist({ reverse: true, timeout: WRITE_TIMEOUT });
  await push(browser, "notice", { kind: "BackgroundFailure", message: "A stand-in problem" });
  await waitForNotice(browser, "A stand-in problem");
}

/** Shows `hub` as an EVE-Scout hub whose dead end is `deadEnd`, both of them
 * on the map, until Rust's next push: the feed can't be reached in e2e. */
async function pushDeadEnds(browser, hub, deadEnd) {
  const { map } = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
  const dead_ends = [{ hub, systems: [deadEnd], hs: 0, ls: 0, ns: 0, wh: 1 }];
  await push(browser, "active-map-view", { map: { ...map, dead_ends } });
}

/** Pushes the dead ends until `isDone`. Rust combines the changes of a burst
 * into a last push that can come after the stand-in and replace it (#564). */
async function pushDeadEndsUntil(browser, hub, deadEnd, isDone, timeoutMsg) {
  await browser.waitUntil(
    async () => {
      if (await isDone()) return true;
      await pushDeadEnds(browser, hub, deadEnd);
      return false;
    },
    { timeoutMsg },
  );
}

/** Shows them again once `unfoldDeadEnds` has unfolded them, with their fold
 * button. */
export async function showUnfoldedDeadEnds(browser, hub, deadEnd) {
  const isShown = async () => (await browser.$(".folds button")).isDisplayed();
  await pushDeadEndsUntil(browser, hub, deadEnd, isShown, "the dead ends' fold button never showed");
}

/** Shows them, and unfolds them, so that their fold button shows. */
export async function unfoldDeadEnds(browser, hub, deadEnd) {
  // Found and clicked in one go, as a push may take the group away.
  const click = () =>
    browser.execute(() => {
      const group = document.querySelector(".svelte-flow__node-deadEnds");
      group?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      return group !== null;
    });
  await pushDeadEndsUntil(browser, hub, deadEnd, click, "the folded dead ends never showed");
  await showUnfoldedDeadEnds(browser, hub, deadEnd);
}
