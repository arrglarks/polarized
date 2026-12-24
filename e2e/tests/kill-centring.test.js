// #507: a kill warning's jump count and system name centre the map on the
// system, by mouse or keyboard, without selecting it: the next scan still
// goes to the system that was selected. A system folded into an EVE-Scout
// card stays folded, and the map centres on that card.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  createMap,
  fitView,
  hasClass,
  offCentre,
  openCharacters,
  panel,
  searchAndPick,
  viewport,
  waitForCard,
  waitForGhosts,
  waitForNotice,
  waitForPanel,
  waitForText,
} from "../lib/ui.js";

const PILOT = 90000002;
const AMARR = 30002187;
const JITA = 30000142;
const HEK = 30002053;

const COUNT = `.warnings li[data-system="${HEK}"] .jumps button`;
const NAME = `.warnings li[data-system="${HEK}"] .name`;
/** The Svelte Flow node ID of Jita's folded dead ends. */
const GROUP = `group:${JITA}`;

/** Whether node `id`'s card has a ring around it now. */
const isRinged = (browser, id) =>
  browser.execute((id) => {
    const node = document.querySelector(`.svelte-flow__node[data-id="${id}"]`);
    return node.getAnimations().some((a) => a.effect.getKeyframes().some((k) => /3px/.test(k.boxShadow ?? "")));
  }, id);

/**
 * Moves the view off node `id`'s card, does `act`, and checks that the map
 * centres on the card at the same zoom and rings it, with Amarr still
 * selected and its panel open.
 */
async function centres(browser, id, act) {
  await fitView(browser);
  const { zoom } = await viewport(browser);
  assert.ok((await offCentre(browser, id)) > 20, "the fitted view isn't already centred on it");
  await act();
  await browser.waitUntil(() => isRinged(browser, id), { interval: 50, timeout: 2000, timeoutMsg: "no ring" });
  await browser.waitUntil(async () => (await offCentre(browser, id)) < 2, {
    timeoutMsg: `the map never centred on ${id}`,
  });
  // The pan zooms out a little on the way, and is back only on its last frame.
  await browser.waitUntil(async () => (await viewport(browser)).zoom === zoom, { timeoutMsg: "the zoom isn't kept" });
  assert.ok(await hasClass(await (await card(browser, AMARR)).$(".card"), "selected"), "Amarr isn't selected any more");
  assert.equal(await (await panel(browser)).getAttribute("aria-label"), "System Amarr");
  assert.ok(await (await browser.$(COUNT)).isDisplayed(), "the notice went");
}

/** Presses `key` on the control `selector` finds. */
async function press(browser, selector, key) {
  await browser.execute((s) => document.querySelector(s).focus(), selector);
  await browser.keys(key);
}

appTest(
  "a kill's notice centres the map on the system without selecting it",
  "kill-centring",
  async (app, browser) => {
    await createMap(browser, "Centring");
    await addHome(browser, "Amarr", AMARR);
    await (await card(browser, AMARR)).click();
    await waitForPanel(browser, "System Amarr");
    await searchAndPick(browser, "Connect to a system", "Jita", await panel(browser));
    await waitForCard(browser, JITA);
    await fitView(browser);
    await (await card(browser, JITA)).click();
    await waitForPanel(browser, "System Jita");
    await searchAndPick(browser, "Connect to a system", "Hek", await panel(browser));
    await waitForCard(browser, HEK);

    // The character is in Jita, but the member picked Amarr.
    await app.eve.putCharacter(PILOT, JITA);
    await app.eve.willLogIn(PILOT, "Jump Pilot");
    const characters = await openCharacters(browser);
    await (await characters.$("button=Log in a character")).click();
    await waitForText(browser, characters, /Jump Pilot\s+Logged in/);
    await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();
    await fitView(browser);
    await (await card(browser, AMARR)).click();
    await waitForPanel(browser, "System Amarr");
    const kill = app.zkillboard.publish({ system: HEK, minutesAgo: 1 });
    await browser.$(COUNT).waitForDisplayed({ timeout: 40000 });

    await centres(browser, HEK, async () => (await browser.$(COUNT)).click());
    await app.shot("centred");
    await centres(browser, HEK, async () => (await browser.$(NAME)).click());
    await centres(browser, HEK, () => press(browser, COUNT, "Enter"));
    await app.shot("focused");
    await centres(browser, HEK, () => press(browser, NAME, "Space"));

    await paste(browser, FULL_SCAN);
    await waitForNotice(browser, "Scan pasted into Amarr: 2 added");
    // The scan pushes the view twice, 100 ms apart. A push after the stand-in
    // below would replace it.
    await waitForGhosts(browser, [`${AMARR}/ABC-123`]);
    await browser.pause(1000);

    assert.deepEqual(app.openedInBrowser(), [], "centring opens nothing");
    await (await browser.$(".warnings").$("button=Rifter")).click();
    await browser.waitUntil(() => app.openedInBrowser().length > 0, { timeoutMsg: "the kill wasn't opened" });
    assert.deepEqual(app.openedInBrowser(), [`https://zkillboard.com/kill/${kill}/`]);

    // EVE-Scout's feed can't be reached in e2e, so the view is a stand-in.
    await browser.execute(
      async (hub, systems) => {
        const { invoke } = window.__TAURI_INTERNALS__;
        const { map } = await invoke("get_active_map_view");
        const dead_ends = [{ hub, systems, hs: 1, ls: 0, ns: 0, wh: 0 }];
        await invoke("plugin:event|emit", { event: "active-map-view", payload: { map: { ...map, dead_ends } } });
      },
      JITA,
      [HEK],
    );
    await waitForCard(browser, GROUP);
    await centres(browser, GROUP, async () => (await browser.$(COUNT)).click());
    assert.ok(!(await (await card(browser, HEK)).isExisting()), "it was unfolded");
    await app.shot("folded");
  },
  { kills: true },
);
