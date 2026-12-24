// #506: a kill near an online character on the active map shows a notice,
// one per system, which stays current as the character moves. It is read
// out as it appears, never takes focus, and goes when dismissed or when its
// kills get old.

import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  createMap,
  cutOff,
  openCharacters,
  panel,
  pickSetting,
  restoringSettings,
  searchAndPick,
  switchTo,
  waitForCard,
  waitForPanel,
  waitForText,
} from "../lib/ui.js";

const PILOT = 90000002;
const NAME = "Jump Pilot";
const AMARR = 30002187;
const JITA = 30000142;
const HEK = 30002053;
const LOKI = 29990;

const dismissOf = (system) => `.warnings li[data-system="${system}"] button[aria-label^="Dismiss kills in "]`;

/** The notices about kills, from the top: what each says, and its count's colour. */
function warnings(browser) {
  return browser.execute(() => {
    const text = (el) => el.textContent.replace(/\s+/g, " ").trim();
    return [...document.querySelectorAll(".warnings li")].map((li) => ({
      jumps: text(li.querySelector(".jumps")),
      says: text(li.querySelector(".what")),
      red: li.classList.contains("near"),
    }));
  });
}

/** Waits until the notices say `expected`, a pattern each, and gives them. */
async function waitForWarnings(browser, ...expected) {
  let last = [];
  await browser.waitUntil(
    async () => {
      last = await warnings(browser);
      return last.length === expected.length && expected.every((pattern, i) => pattern.test(`${last[i].jumps} ${last[i].says}`));
    },
    { timeout: 40000, timeoutMsg: `the warnings were never ${expected.join(", ")}` },
  );
  return last;
}

/** What was last read out about kills. */
const announced = (browser) =>
  browser.execute(() => {
    const regions = [...document.querySelectorAll(".stack > .visually-hidden[aria-live]")];
    return regions.map((el) => el.textContent.trim()).find((text) => /kill/i.test(text)) ?? "";
  });

const isFocused = (browser, selector) =>
  browser.execute((s) => document.activeElement === document.querySelector(s), selector);

/** Connects `to` to the system `from` through its panel, and closes that:
 * it covers part of the map. */
async function connectTo(browser, from, to, id) {
  await (await card(browser, from)).click();
  await browser.waitUntil(async () => (await panel(browser)).isExisting());
  await searchAndPick(browser, "Connect to a system", to, await panel(browser));
  await waitForCard(browser, id);
  await (await (await panel(browser)).$('button[aria-label="Close"]')).click();
  await waitForPanel(browser, null);
}

appTest(
  "a kill near a character shows a notice that stays current",
  "kill-warnings",
  async (app, browser) => {
    await createMap(browser, "Warnings");
    await addHome(browser, "Amarr", AMARR);
    await connectTo(browser, AMARR, "Jita", JITA);
    await connectTo(browser, JITA, "Hek", HEK);
    await app.eve.putCharacter(PILOT, AMARR);
    await app.eve.willLogIn(PILOT, NAME);
    const characters = await openCharacters(browser);
    await (await characters.$("button=Log in a character")).click();
    await waitForText(browser, characters, /Jump Pilot\s+Logged in/);
    const toggle = "//button[starts-with(normalize-space(.), 'Characters')]";
    await (await browser.$(toggle)).click();

    // One jump away: red. Focus stays where it was.
    await browser.execute(() => document.querySelector("button[aria-label='Open settings']").focus());
    const loki = app.zkillboard.publish({ system: JITA, minutesAgo: 4, shipType: LOKI });
    app.zkillboard.publish({ system: JITA, minutesAgo: 1, npc: true });
    const [jita] = await waitForWarnings(browser, /^1 jump Jita HS from Jump Pilot Loki [45] min ago$/);
    assert.ok(jita.red);
    assert.equal(await announced(browser), "Kill in Jita, 1 jump from Jump Pilot. Latest: Loki.");
    assert.ok(await isFocused(browser, "button[aria-label='Open settings']"), "it took focus");
    assert.deepEqual(await cutOff(browser), []);
    await app.shot("one");

    assert.deepEqual(app.openedInBrowser(), [], "nothing opens without a click");
    await (await browser.$(".warnings").$("button=Loki")).click();
    await browser.waitUntil(() => app.openedInBrowser().length > 0, { timeoutMsg: "the kill wasn't opened" });
    assert.deepEqual(app.openedInBrowser(), [`https://zkillboard.com/kill/${loki}/`]);

    // A later kill there updates its notice. Two jumps away: amber, below.
    app.zkillboard.publish({ system: JITA, minutesAgo: 0 });
    await waitForWarnings(browser, /^1 jump Jita HS from Jump Pilot Rifter (<1|1) min ago, \+1 more$/);
    assert.match(await announced(browser), /^Kill in Jita/, "only a new notice is read out");
    app.zkillboard.publish({ system: HEK, minutesAgo: 2 });
    const [, hek] = await waitForWarnings(browser, /Jita/, /^2 jumps Hek HS from Jump Pilot Rifter [23] min ago$/);
    assert.ok(!hek.red);
    assert.equal(await announced(browser), "Kill in Hek, 2 jumps from Jump Pilot. Latest: Rifter.");
    await app.shot("two");

    // The character moves past Jita. The notices change places, and focus
    // stays on the one it was on.
    await app.eve.putCharacter(PILOT, JITA);
    await waitForWarnings(browser, /^0 jumps Jita/, /^1 jump Hek/);
    await browser.execute((s) => document.querySelector(s).focus(), dismissOf(JITA));
    await app.eve.putCharacter(PILOT, HEK);
    await waitForWarnings(browser, /^0 jumps Hek/, /^1 jump Jita/);
    assert.ok(await isFocused(browser, dismissOf(JITA)), "focus moved off Jita's ×");
    await app.shot("moved");

    // Dismissed, the focus goes to the other notice, and Jita stays silent.
    await browser.keys("Enter");
    await waitForWarnings(browser, /Hek/);
    assert.ok(await isFocused(browser, dismissOf(HEK)), "focus didn't go to Hek's ×");
    app.zkillboard.publish({ system: JITA });
    app.zkillboard.publish({ system: HEK });
    await waitForWarnings(browser, /^0 jumps Hek .* \+1 more$/);

    // Another map has no warnings, and the first gets them back.
    await createMap(browser, "Elsewhere");
    await waitForWarnings(browser);
    await switchTo(browser, "Warnings");
    await waitForWarnings(browser, /^0 jumps Hek .* \+1 more$/);

    await restoringSettings(app, async () => {
      await pickSetting(browser, "Notifications", "Top left");
      assert.deepEqual(await cutOff(browser), []);
      await app.shot("top-left");
    });

    // Without warnings the kills still show.
    await pickSetting(browser, "Kills from zKillboard", "Show");
    await waitForWarnings(browser);
    assert.ok(await (await browser.$(`.svelte-flow__node[data-id="${HEK}"] .kills`)).isExisting());
  },
  { kills: true },
);

appTest(
  "a kill's notice goes by itself after 15 minutes, and focus moves on",
  "kill-warnings-end",
  async (app, browser) => {
    await createMap(browser, "Ends");
    await addHome(browser, "Amarr", AMARR);
    await app.eve.putCharacter(PILOT, AMARR);
    await app.eve.willLogIn(PILOT, NAME);
    const characters = await openCharacters(browser);
    await (await characters.$("button=Log in a character")).click();
    await waitForText(browser, characters, /Jump Pilot\s+Logged in/);

    app.zkillboard.publish({ system: AMARR, minutesAgo: 14.25 });
    await waitForWarnings(browser, /^0 jumps Amarr HS from Jump Pilot Rifter 14 min ago$/);
    await browser.execute((s) => document.querySelector(s).focus(), dismissOf(AMARR));
    await browser.$(".warnings").waitForExist({ reverse: true, timeout: 60000 });
    assert.ok(await isFocused(browser, "#map-canvas"), "focus didn't go to the canvas");
  },
  { kills: true },
);
