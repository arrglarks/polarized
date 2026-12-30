// #498: each system card shows how many recent kills zKillboard has for the
// system and how old the latest is, and so does a hub's folded card for its
// dead ends together. Read from a fake zKillboard.

import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  createMap,
  fitView,
  panel,
  pickSetting,
  restoringSettings,
  searchAndPick,
  variableColour,
  waitForCard,
  waitForRest,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const HEK = 30002053;
const J214534 = 31000100;
const J120335 = 31000200;

/** The Svelte Flow node ID of `hub`'s folded dead ends. */
const group = (hub) => `group:${hub}`;

/** The strip on node `id`'s card, as text such as "3 24m", or null; its
 * tooltip and colour, how far it is dimmed, and the card's size. */
function strip(browser, id) {
  return browser.execute((id) => {
    const node = document.querySelector(`.svelte-flow__node[data-id="${id}"]`);
    const card = node.querySelector(".card");
    const size = `${card.offsetWidth}x${card.offsetHeight}`;
    const kills = node.querySelector(".kills");
    if (kills === null) return { text: null, size };
    const shown = (el) => {
      let opacity = 1;
      for (; el !== null; el = el.parentElement) opacity *= Number(getComputedStyle(el).opacity);
      return opacity;
    };
    return {
      text: [...kills.children].map((el) => el.textContent).join(" "),
      title: kills.title,
      colour: getComputedStyle(kills).color,
      shown: shown(kills),
      bodyShown: shown(node.querySelector(".body")),
      size,
    };
  }, String(id));
}

/** Waits until node `id`'s strip reads like `pattern`, and gives it. */
async function waitForStrip(browser, id, pattern) {
  let last;
  await browser.waitUntil(async () => pattern.test((last = await strip(browser, id)).text ?? ""), {
    timeout: 30000,
    timeoutMsg: `node ${id}'s strip never read ${pattern}`,
  });
  return last;
}

const connectTo = async (browser, name, id) => {
  await (await card(browser, JITA)).click();
  await searchAndPick(browser, "Connect to a system", name, await panel(browser));
  await waitForCard(browser, id);
};

/** Where every card is on the canvas. */
const places = (browser) =>
  browser.execute(() =>
    Object.fromEntries(
      [...document.querySelectorAll(".svelte-flow__node")].map((el) => [el.dataset.id, el.style.transform]),
    ),
  );

appTest(
  "a card shows its system's recent kills, in both tree directions",
  "kills",
  async (app, browser) => {
    await restoringSettings(app, async () => {
      await createMap(browser, "Kills");
      await addHome(browser, "Jita", JITA);
      await connectTo(browser, "Amarr", AMARR);
      await connectTo(browser, "J214534", J214534);
      await connectTo(browser, "J120335", J120335);
      const before = await places(browser);

      app.zkillboard.publish({ system: JITA, minutesAgo: 170 });
      app.zkillboard.publish({ system: JITA, minutesAgo: 24 });
      app.zkillboard.publish({ system: JITA, minutesAgo: 90, npc: true });
      app.zkillboard.publish({ system: AMARR, minutesAgo: 71 });
      app.zkillboard.publish({ system: J214534, minutesAgo: 3 });
      app.zkillboard.publish({ system: HEK, minutesAgo: 40 });

      const jita = await waitForStrip(browser, JITA, /^3 2[45]m$/);
      assert.match(jita.title, /^3 kills in the last 3 hours, the latest 2[45] min ago \(zKillboard\)$/);
      assert.equal(jita.colour, await variableColour(browser, "--eol-4h"), "amber up to an hour");
      const amarr = await waitForStrip(browser, AMARR, /^1 1h1[12]$/);
      assert.equal(amarr.colour, await variableColour(browser, "--muted"), "then grey");
      const fresh = await waitForStrip(browser, J214534, /^1 [34]m$/);
      assert.equal(fresh.colour, await variableColour(browser, "--danger"), "red for 15 minutes");
      const none = await strip(browser, J120335);
      assert.equal(none.text, null, "no kills, no strip");
      for (const { size } of [jita, amarr, fresh, none]) assert.equal(size, "168x64");
      assert.deepEqual(await places(browser), before, "kills move no card");

      // Hek comes onto the map: its kill from before shows at once.
      await searchAndPick(browser, "Pin a system", "Hek");
      await waitForStrip(browser, HEK, /^1 4[01]m$/);

      for (const direction of ["Left to right", "Top to bottom"]) {
        await pickSetting(browser, "Tree direction", direction);
        await fitView(browser);
        await waitForStrip(browser, JITA, /^3 2[4-6]m$/);
        assert.equal((await strip(browser, JITA)).size, "168x64");
        await app.shot(direction.replaceAll(" ", "-"));
      }
    });
  },
  { kills: true },
);

appTest(
  "a hub's folded dead ends show their kills together, not dimmed",
  "kills-folded",
  async (app, browser) => {
    await restoringSettings(app, async () => {
      await createMap(browser, "Folded kills");
      await addHome(browser, "Jita", JITA);
      await connectTo(browser, "J214534", J214534);
      await connectTo(browser, "J120335", J120335);
      await browser.keys("Escape");
      app.zkillboard.publish({ system: J214534, minutesAgo: 50 });
      app.zkillboard.publish({ system: J214534, minutesAgo: 20 });
      app.zkillboard.publish({ system: J120335, minutesAgo: 5 });
      await waitForStrip(browser, J120335, /^1 [56]m$/);
      await waitForStrip(browser, J214534, /^2 2[01]m$/);

      for (const direction of ["Left to right", "Top to bottom"]) {
        await pickSetting(browser, "Tree direction", direction);
        // EVE-Scout's feed can't be reached in e2e, so the view is a stand-in.
        await browser.execute(
          async (hub, systems) => {
            const { invoke } = window.__TAURI_INTERNALS__;
            const { map } = await invoke("get_active_map_view");
            const dead_ends = [{ hub, systems, hs: 0, ls: 0, ns: 0, wh: 2 }];
            const payload = { map: { ...map, selected: null, dead_ends } };
            await invoke("plugin:event|emit", { event: "active-map-view", payload });
          },
          JITA,
          [J214534, J120335],
        );
        await waitForStrip(browser, group(JITA), /^3 [5-7]m$/);
        await waitForRest(browser);
        const folded = await strip(browser, group(JITA));
        assert.match(folded.title, /^3 kills in the last 3 hours, the latest [5-7] min ago \(zKillboard\)$/);
        assert.equal(folded.shown, 1, "the strip isn't dimmed");
        assert.ok(Math.abs(folded.bodyShown - 0.45) < 0.01, `the rest is: ${folded.bodyShown}`);
        assert.equal(folded.size, "168x64");
        await fitView(browser);
        await app.shot(direction.replaceAll(" ", "-"));
      }
    });
  },
  { kills: true },
);
