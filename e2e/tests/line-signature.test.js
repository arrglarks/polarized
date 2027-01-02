// #805: in the tree, the signature that leads into a system stays on the map
// once the system is known: on the line, in front of the system's card. The
// web doesn't show it (#806).

import { push } from "../lib/corners.js";
import { appTest } from "../lib/harness.js";
import {
  assert,
  boxes,
  clickMiddleOf,
  fitView,
  ghost,
  invoke,
  leadToFromRow,
  overlap,
  pickSetting,
  restoringSettings,
  startWithWormholes,
  waitForCard,
  waitForConnection,
  waitForGhosts,
  waitForGone,
  waitForLabel,
  waitForPanel,
} from "../lib/ui.js";
import { waitUntil } from "../lib/waitUntil.js";
import { pickLayout } from "../lib/web.js";

const JITA = 30000142;
const J214534 = 31000100;
const SIGNATURE = ".line-signature";

/** Waits until the signatures on the map's lines are `want`, each with its tooltip. */
async function waitForSignatures(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(
        (selector) => Object.fromEntries([...document.querySelectorAll(selector)].map((s) => [s.textContent.trim(), s.title])),
        SIGNATURE,
      );
      return JSON.stringify(last) === JSON.stringify(want);
    },
    () => `the signatures on the lines never were ${JSON.stringify(want)}; last: ${JSON.stringify(last)}`,
  );
}

/** Waits until the map's one signature is at the edge of J214534's card where its
 * line arrives in this tree direction, and covers neither card nor label. */
async function waitForSignatureAtCard(browser, direction) {
  let last;
  await waitUntil(
    browser,
    async () => {
      const [signature, label, card] = (last = await boxes(
        browser,
        SIGNATURE,
        ".connection-label",
        `.svelte-flow__node[data-id="${J214534}"]`,
      ));
      const gap = direction === "Left to right" ? card.left - signature.right : card.top - signature.bottom;
      return gap >= 0 && gap < 4 && !overlap(signature, label);
    },
    () => `${direction}, the signature never was at the card and clear of the label: ${JSON.stringify(last)}`,
  );
}

appTest("the signature into a system stays on its line once the system is known", "line-signature", async (app, browser) => {
  await restoringSettings(app, async () => {
    await startWithWormholes(browser, "Ways in", "ABC-123", "DEF-456");
    await invoke(browser, "set_signature_size", { systemId: JITA, sigId: "ABC-123", size: "M" });
    await waitForLabel(browser, "M");
    // An unknown system's card has it.
    assert.match(await (await ghost(browser, JITA, "ABC-123")).getText(), /ABC-123/);
    await waitForSignatures(browser, {});

    await leadToFromRow(browser, "ABC-123", "J214534");
    await waitForConnection(browser, JITA, J214534, { via: { system: JITA, sig: "ABC-123" } });
    await waitForCard(browser, J214534);
    await waitForGhosts(browser, [`${JITA}/DEF-456`]);
    await waitForSignatures(browser, { ABC: "ABC-123 in Jita leads here" });

    // Another signature in Jita that starts alike.
    const other = { systemId: JITA, sigId: "ABC-999", scanGroup: "Signature", group: "Wormhole", name: null };
    await invoke(browser, "add_signature", other);
    await waitForGhosts(browser, [`${JITA}/ABC-999`, `${JITA}/DEF-456`]);
    await waitForSignatures(browser, { "ABC-123": "ABC-123 in Jita leads here" });

    // It is dimmed as the label is while the line is an import's.
    const { map } = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
    const connections = map.connections.map((c) => ({ ...c, eve_scout_entry: "80341" }));
    const opacities = () =>
      browser.execute(
        (selectors) => selectors.map((s) => getComputedStyle(document.querySelector(s)).opacity).join(),
        [SIGNATURE, ".connection-label"],
      );
    await push(browser, "active-map-view", { map: { ...map, connections, selected: null } });
    await waitUntil(browser, async () => (await opacities()) === "0.3,0.3", () => "an import's signature was never dimmed");
    await push(browser, "active-map-view", { map });
    await waitUntil(browser, async () => (await opacities()) === "1,1", () => "the signature stayed dimmed");

    for (const direction of ["Left to right", "Top to bottom"]) {
      if (direction !== "Left to right") await pickSetting(browser, "Tree direction", direction);
      // The marks of what is new, which take clicks too, have gone.
      await waitForGone(browser, ".svelte-flow__edge.marked");
      await fitView(browser);
      await waitForSignatureAtCard(browser, direction);
      await app.shot(direction.replaceAll(" ", "-"));

      await clickMiddleOf(browser, await browser.$(SIGNATURE));
      await waitForPanel(browser, "Connection Jita to J214534");
      // Closing it goes back to the system's.
      await (await browser.$("aside button[aria-label=Close]")).click();
      await waitForPanel(browser, "System Jita");
    }

    await pickLayout(browser, "Web");
    await waitForCard(browser, J214534);
    await waitForSignatures(browser, {});
  });
});
