// #504: the setting that switches zKillboard's kills off. The app then asks
// zKillboard for nothing and shows no kills, until it is switched on again.
// #506: its third choice, to warn of kills too, and the warning range.
// #508: what it warns with besides the notice. No test plays or sends it.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { appTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  closeNetwork,
  createMap,
  cutOff,
  gear,
  groupValues,
  networkButton,
  openNetworkGroup,
  openSettingsGroup,
  panel,
  pickSetting,
  pressesLikeMacWebKit,
  settingSelect,
  shownSelects,
  waitForCard,
  waitForPanel,
  waitForText,
  WRITE_TIMEOUT,
} from "../lib/ui.js";
import { waitUntil } from "../lib/waitUntil.js";

const JITA = 30000142;
const SETTING = "Kills from zKillboard";
const STRIP = `.svelte-flow__node[data-id="${JITA}"] .kills`;
const LIST = "section[aria-label='Recent kills']";

/** The setting's options, the picked one in brackets, with Kills open in
 * Settings. */
const options = async (browser) => (await shownSelects(browser))[SETTING];

/** Waits until the list in the open Settings panel says `value` for Kills:
 * what Rust has pushed, where the select shows a pick before that. */
async function waitForValue(browser, value) {
  let last;
  await waitUntil(
    browser,
    async () => (last = await groupValues(browser)).includes(`Kills: ${value}`),
    () => `Kills never was ${value}: ${last}`,
    { timeout: WRITE_TIMEOUT },
  );
}

/** The Network menu's section about zKillboard, once it reads like `pattern`. */
async function waitForFeed(browser, pattern) {
  const menu = await openNetworkGroup(browser, "Integrations");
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
    const select = await settingSelect(browser, SETTING);
    assert.equal(await options(browser), "Off, Show, [Show and warn]", "on, with warnings, by default");
    await waitForValue(browser, "Warn: 3 jumps");
    const saved = () => JSON.parse(readFileSync(join(app.dataDir, "installation.json"), "utf8")).settings.kills;
    assert.equal(saved(), undefined, "nobody chose it");
    await select.selectByVisibleText("Off");
    await waitForValue(browser, "Off");
    assert.equal(await options(browser), "[Off], Show, Show and warn");
    assert.equal(saved(), "off");
    assert.ok(await select.isFocused(), "focus stays on the select");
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
    await openSettingsGroup(browser, "Kills");
    assert.equal(await options(browser), "[Off], Show, Show and warn");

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

/** The warning range in the open Settings panel, once it reads `expected`. */
async function waitForRange(browser, expected) {
  const range = await browser.$("[role=group][aria-label='Warning range'] output");
  await waitForText(browser, range, new RegExp(`^${expected}$`), WRITE_TIMEOUT);
}

appTest(
  "the warning range goes from the own system to 10 jumps, and is kept",
  "kill-range",
  async (app, browser) => {
    const less = "button[aria-label='Decrease warning range']";
    const more = "button[aria-label='Increase warning range']";
    // Quicker than Rust may answer: every press counts all the same.
    const press = async (button, times) => {
      for (let i = 0; i < times; i++) await (await browser.$(button)).click();
    };
    const saved = () =>
      JSON.parse(readFileSync(join(app.dataDir, "installation.json"), "utf8")).settings.kill_warning_range;
    await pressesLikeMacWebKit(browser);
    await openSettingsGroup(browser, "Kills");
    await waitForRange(browser, "3 jumps");
    assert.equal(saved(), undefined, "nobody chose it");
    await app.shot("default");

    await press(less, 2);
    await waitForRange(browser, "1 jump");
    await press(more, 1);
    // They count also when another group has shown in between (#766).
    await openSettingsGroup(browser, "Routes");
    await openSettingsGroup(browser, "Kills");
    await press(less, 2);
    await waitForRange(browser, "Own system");
    assert.equal(await (await browser.$(less)).getAttribute("aria-disabled"), "true");
    await press(less, 1);
    await waitForRange(browser, "Own system");
    assert.ok(await (await browser.$(less)).isFocused(), "focus stays on −");
    assert.equal(saved(), 0);
    await press(more, 11);
    await waitForRange(browser, "10 jumps");
    assert.equal(await (await browser.$(more)).getAttribute("aria-disabled"), "true");
    assert.deepEqual(await cutOff(browser), []);
    await app.shot("widest");
    await press(less, 3);
    await waitForRange(browser, "7 jumps");

    // Only Show and warn has it, and it is kept meanwhile.
    const group = await browser.$("[role=group][aria-label='Warning range']");
    await pickSetting(browser, SETTING, "Show");
    await openSettingsGroup(browser, "Kills");
    assert.equal(await group.isExisting(), false);
    browser = await app.restart();
    await openSettingsGroup(browser, "Kills");
    assert.equal(await options(browser), "Off, [Show], Show and warn");
    await pickSetting(browser, SETTING, "Show and warn");
    await openSettingsGroup(browser, "Kills");
    await waitForRange(browser, "7 jumps");
  },
  { kills: true },
);

appTest(
  "a kill warning's sound and desktop notification are switched off one by one, and stay off",
  "kill-warn-with",
  async (app, browser) => {
    const group = () => browser.$("[role=group][aria-label='Warn with']");
    const box = async (label) => (await group()).$(`//label[contains(., '${label}')]/input`);
    /** Each box: "on" or "off", and whether it is locked. */
    const boxes = () =>
      browser.execute(() =>
        [...document.querySelectorAll("[role=group][aria-label='Warn with'] input")].map(
          (input) => (input.checked ? "on" : "off") + (input.disabled ? ", locked" : ""),
        ),
      );
    /** Which of the two `installation.json` says are off. */
    const saved = () => {
      const { settings } = JSON.parse(readFileSync(join(app.dataDir, "installation.json"), "utf8"));
      return [settings.kill_sound_off, settings.kill_notification_off];
    };
    const waitForSaved = (expected) =>
      browser.waitUntil(() => String(saved()) === String(expected), {
        timeout: WRITE_TIMEOUT,
        timeoutMsg: `never saved ${expected}`,
      });

    await pressesLikeMacWebKit(browser);
    await openSettingsGroup(browser, "Kills");
    assert.deepEqual(await boxes(), ["on, locked", "on", "on"], "both by default");
    assert.deepEqual(await cutOff(browser), []);
    await app.shot("default");

    const sound = await box("Sound");
    await sound.click();
    await waitForSaved([true, false]);
    assert.deepEqual(await boxes(), ["on, locked", "off", "on"]);
    assert.ok(await sound.isFocused(), "focus stays on the checkbox");
    await sound.click();
    await (await box("Desktop notification")).click();
    await waitForSaved([false, true]);
    assert.deepEqual(await boxes(), ["on, locked", "on", "off"]);

    // Only Show and warn has them, and they are kept meanwhile.
    await pickSetting(browser, SETTING, "Show");
    await openSettingsGroup(browser, "Kills");
    assert.equal(await (await group()).isExisting(), false);
    browser = await app.restart();
    await pickSetting(browser, SETTING, "Show and warn");
    await openSettingsGroup(browser, "Kills");
    await (await group()).waitForExist();
    assert.deepEqual(await boxes(), ["on, locked", "on", "off"]);
  },
  { kills: true },
);
