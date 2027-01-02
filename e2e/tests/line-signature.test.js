// The signature that leads into a system stays on the map once the system is
// known: on the line, in front of the system's card. The tree shows the one
// on the way out from the home (#805), the web both of a connection's (#806).

import { push } from "../lib/corners.js";
import { appTest } from "../lib/harness.js";
import {
  assert,
  boxes,
  clickMiddleOf,
  connectionId,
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
  waitForRest,
} from "../lib/ui.js";
import { waitUntil } from "../lib/waitUntil.js";
import { partsOf, pickLayout, places } from "../lib/web.js";

const JITA = 30000142;
const J214534 = 31000100;
const SIGNATURE = ".line-signature";

/** Waits until the signatures on the map's lines are `want`, in any order, each with its tooltip. */
async function waitForSignatures(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(
        (selector) => Object.fromEntries([...document.querySelectorAll(selector)].map((s) => [s.textContent.trim(), s.title])),
        SIGNATURE,
      );
      return JSON.stringify(Object.entries(last).sort()) === JSON.stringify(Object.entries(want).sort());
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
    await waitForSignatures(browser, { "ABC-123": "ABC-123 in Jita leads here" });
  });
});

/** Every signature on the lines: its text, its box, and how far that is from
 * each card, in px on the map, by the card's ID; 0 if they touch or overlap. */
function signaturesAtCards(browser) {
  return browser.execute((selector) => {
    const zoom = new DOMMatrix(getComputedStyle(document.querySelector(".svelte-flow__viewport")).transform).a;
    const boxOf = (el) => {
      const { left, right, top, bottom } = el.getBoundingClientRect();
      return { left, right, top, bottom };
    };
    const cards = [...document.querySelectorAll(".svelte-flow__node")].map((el) => [el.dataset.id, boxOf(el)]);
    return [...document.querySelectorAll(selector)].map((el) => {
      const box = boxOf(el);
      const from = (o) => Math.max(0, o.left - box.right, box.left - o.right, o.top - box.bottom, box.top - o.bottom) / zoom;
      return { text: el.textContent.trim(), box, from: Object.fromEntries(cards.map(([id, card]) => [id, from(card)])) };
    });
  }, SIGNATURE);
}

/** Waits until each signature of `want` is at the card with the ID it has there. */
async function waitAtCards(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await signaturesAtCards(browser);
      return Object.entries(want).every(([text, card]) => last.find((s) => s.text === text)?.from[card] < 4);
    },
    () => `the signatures never were at ${JSON.stringify(want)}; last: ${JSON.stringify(last)}`,
  );
}

appTest("in the web, both signatures of a connection are at the cards they lead into", "web-line-signatures", async (app, browser) => {
  await restoringSettings(app, async () => {
    await startWithWormholes(browser, "Both ends", "ABC-123");
    await pickLayout(browser, "Web");
    await waitForGhosts(browser, [`${JITA}/ABC-123`]);
    await waitForSignatures(browser, {});

    // Known, the system has its signature on the line.
    await leadToFromRow(browser, "ABC-123", "J214534");
    await waitForConnection(browser, JITA, J214534, { via: { system: JITA, sig: "ABC-123" } });
    await waitForCard(browser, J214534);
    await waitForSignatures(browser, { ABC: "ABC-123 in Jita leads here" });
    await waitForRest(browser);
    await waitAtCards(browser, { ABC: J214534 });

    // The one back too, once it is known. That moves no card.
    const before = await places(browser);
    const add = (systemId, sigId, group) =>
      invoke(browser, "add_signature", { systemId, sigId, scanGroup: "Signature", group, name: null });
    await add(J214534, "XYZ-789", "Wormhole");
    const connection = connectionId(JITA, J214534, { system: JITA, sig: "ABC-123" });
    await invoke(browser, "claim_signature", { connection, systemId: J214534, sigId: "XYZ-789" });
    await waitForSignatures(browser, { ABC: "ABC-123 in Jita leads here", XYZ: "XYZ-789 in J214534 leads here" });
    await waitForGhosts(browser, []);
    await waitForRest(browser);
    await waitAtCards(browser, { ABC: J214534, XYZ: JITA });
    assert.deepEqual(await places(browser), before);

    // One that starts alike and is no wormhole changes nothing else on the map.
    await add(JITA, "ABC-999", "Data");
    await waitForSignatures(browser, { "ABC-123": "ABC-123 in Jita leads here", XYZ: "XYZ-789 in J214534 leads here" });
    await waitAtCards(browser, { "ABC-123": J214534, XYZ: JITA });
    assert.deepEqual(await places(browser), before);

    await waitForGone(browser, ".svelte-flow__edge.marked");
    await fitView(browser);
    await app.shot("both");
    for (const title of ["ABC-123 in Jita leads here", "XYZ-789 in J214534 leads here"]) {
      await clickMiddleOf(browser, await browser.$(`${SIGNATURE}[title="${title}"]`));
      await waitForPanel(browser, "Connection Jita to J214534");
      await (await browser.$("aside button[aria-label=Close]")).click();
      await waitForPanel(browser, "System Jita");
    }

    // Three connections between the same two systems, whose ends are close together.
    const map = await partsOf(browser);
    const [one] = map.connections;
    const three = [["ABC-123", "XYZ-789"], ["DEF-123", "UVW-789"], ["GHI-123", "RST-789"]];
    const connections = three.map(([a, b]) => ({
      ...one,
      id: connectionId(JITA, J214534, { system: JITA, sig: a }),
      a_wormhole: { ...one.a_wormhole, sig_id: a },
      b_wormhole: { ...one.b_wormhole, sig_id: b },
    }));
    await push(browser, "active-map-view", { map: { ...map, connections, selected: null } });
    const into = (sig, from) => `${sig} in ${from} leads here`;
    await waitForSignatures(browser, Object.fromEntries(three.flatMap(([a, b]) => [
      [a === "ABC-123" ? a : a.slice(0, 3), into(a, "Jita")],
      [b.slice(0, 3), into(b, "J214534")],
    ])));
    await waitForRest(browser);
    await fitView(browser);
    // The line that was there may still be bending into its new way.
    let all;
    await waitUntil(
      browser,
      async () => {
        all = await signaturesAtCards(browser);
        return all.length === 6 && all.every((p, i) => all.slice(0, i).every((q) => !overlap(p.box, q.box)));
      },
      () => `the six signatures were never clear of each other; last: ${JSON.stringify(all)}`,
    );
    await app.shot("parallel");
  });
});
