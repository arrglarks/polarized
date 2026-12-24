// #504: the setting that switches zKillboard's kills off. The app then asks
// zKillboard for nothing and shows no kills, until it is switched on again.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  closeNetwork,
  createMap,
  gear,
  networkButton,
  openNetwork,
  openSettings,
  panel,
  pickSetting,
  pressesLikeMacWebKit,
  waitForCard,
  waitForPanel,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const SETTING = "Kills from zKillboard";
const STRIP = `.svelte-flow__node[data-id="${JITA}"] .kills`;
const LIST = "section[aria-label='Recent kills']";

/** The setting's options in the open Settings panel, the picked one in brackets. */
const options = (browser) =>
  browser.execute(
    (label) =>
      [...document.querySelectorAll(`[role=radiogroup][aria-label="${label}"] [role=radio]`)].map((chip) =>
        chip.getAttribute("aria-checked") === "true" ? `[${chip.textContent}]` : chip.textContent,
      ),
    SETTING,
  );

async function waitForOptions(browser, expected) {
  let last;
  await browser.waitUntil(async () => String((last = await options(browser))) === String(expected), {
    timeoutMsg: `the options never were ${expected}`,
  });
  return last;
}

/** The Network menu's section about zKillboard, once it reads like `pattern`. */
async function waitForFeed(browser, pattern) {
  const menu = await openNetwork(browser);
  await waitForText(browser, await menu.$("section[aria-label=zKillboard]"), pattern, 30000);
}

appTest(
  "kills can be switched off and on",
  "kill-settings",
  async (app, browser) => {
    app.zkillboard.publish({ system: JITA, minutesAgo: 20 });
    await createMap(browser, "Kills off");
    await addHome(browser, "Jita", JITA);
    await (await card(browser, JITA)).click();
    await waitForPanel(browser, "System Jita");
    await (await browser.$(STRIP)).waitForExist({ timeout: 30000 });
    await (await (await panel(browser)).$(LIST)).waitForExist();

    await pressesLikeMacWebKit(browser);
    const settings = await openSettings(browser);
    assert.deepEqual(await options(browser), ["Off", "[Show]"], "on by default");
    // Pressing the default doesn't make it a choice, so nothing is stored.
    const saved = () => JSON.parse(readFileSync(join(app.dataDir, "installation.json"), "utf8")).settings.kills;
    await (await settings.$(`[role=radiogroup][aria-label="${SETTING}"]`).$("button=Show")).click();
    await browser.pause(500);
    assert.equal(saved(), undefined);
    const off = await settings.$(`[role=radiogroup][aria-label="${SETTING}"]`).$("button=Off");
    await off.click();
    await waitForOptions(browser, ["[Off]", "Show"]);
    assert.equal(saved(), "off");
    assert.ok(await off.isFocused(), "focus stays on the chip");
    await app.shot("off");
    await browser.keys("Escape");
    assert.ok(await (await gear(browser)).isFocused(), "Esc closed Settings");

    await (await browser.$(STRIP)).waitForExist({ reverse: true });
    await (await browser.$(LIST)).waitForExist({ reverse: true });
    const words =
      /off\s+Kills are off on this computer\. Turn them on in Settings\. Kills other members send are still passed on\./;
    // It would be a danger, and is none with kills off.
    app.zkillboard.refuse(503);
    await waitForFeed(browser, words);
    await app.shot("network-off");
    await closeNetwork(browser);

    // Off is kept, and asks nothing. A request can still have been under way
    // as it was switched off.
    browser = await app.restart();
    await waitForCard(browser, JITA);
    const asked = app.zkillboard.requests.length;
    await browser.pause(5000);
    assert.equal(app.zkillboard.requests.length, asked, "it asked zKillboard while off");
    await waitForFeed(browser, words);
    await closeNetwork(browser);
    const badge = await (await networkButton(browser)).$(".badge");
    const label = (await badge.isExisting()) ? await badge.getAttribute("aria-label") : "";
    assert.doesNotMatch(label, /zKillboard/);
    assert.equal(await (await browser.$(STRIP)).isExisting(), false);
    await openSettings(browser);
    assert.deepEqual(await options(browser), ["[Off]", "Show"]);

    // On again, the kills come back.
    app.zkillboard.recover();
    app.zkillboard.publish({ system: JITA, minutesAgo: 5 });
    await pickSetting(browser, SETTING, "Show");
    await browser.waitUntil(
      async () => /^2/.test((await browser.execute((s) => document.querySelector(s)?.textContent, STRIP)) ?? ""),
      { timeout: 30000, timeoutMsg: "the kills never came back" },
    );
    await waitForFeed(browser, /reading, latest kill [56] min ago/);
    await app.shot("on-again");
  },
  { kills: true },
);
