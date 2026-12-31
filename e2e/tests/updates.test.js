// #474: the notice that a new version is out, and the setting that switches
// the check off.

import { readFileSync } from "node:fs";
import { appTest } from "../lib/harness.js";
import { assert, createMap, gear, openSettingsGroup, pressesLikeMacWebKit, waitForNotice } from "../lib/ui.js";

const VERSION = JSON.parse(
  readFileSync(new URL("../../crates/app/ui/package.json", import.meta.url), "utf8"),
).version;
const NOTICE = `Polarized 99.0.0 is out. You have ${VERSION}.`;

const noticeCount = (browser) => browser.execute(() => document.querySelectorAll(".notices li").length);
const focused = (browser) => browser.execute(() => document.activeElement?.tagName.toLowerCase());

/** Gives `element` focus, as Tab would, and presses `key` on it. */
async function press(browser, element, key) {
  await browser.execute((el) => el.focus(), element);
  assert.ok(await element.isFocused());
  await browser.keys(key);
}

async function waitForNoNotice(browser) {
  await browser.waitUntil(async () => (await noticeCount(browser)) === 0, {
    timeoutMsg: "the notice stayed",
  });
}

/** Restarts the app and waits until it has asked GitHub and had time to show
 * what it found. */
async function restartAndCheck(app) {
  const before = app.github.asked;
  const browser = await app.restart();
  await browser.waitUntil(() => app.github.asked > before, { timeoutMsg: "it never asked GitHub" });
  await browser.pause(1000);
  return browser;
}

appTest(
  "a new version is announced until it is dismissed, and the next one again",
  "update-notice",
  async (app, browser) => {
    let notice = await waitForNotice(browser, NOTICE);
    assert.equal(await focused(browser), "body", "the notice takes no focus");
    await app.shot("no-map");

    await createMap(browser, "Home chain");
    notice = await waitForNotice(browser, NOTICE);
    await app.shot("map");

    // View release opens its page, and leaves the notice.
    await press(browser, await notice.$("button=View release"), "Enter");
    await browser.waitUntil(() => app.openedInBrowser().length > 0, { timeoutMsg: "nothing opened" });
    assert.deepEqual(app.openedInBrowser(), [
      "https://github.com/arrglarks/polarized/releases/tag/v99.0.0",
    ]);
    assert.equal(await noticeCount(browser), 1);

    // Not dismissed: announced again, once, on the next launch.
    browser = await app.restart();
    notice = await waitForNotice(browser, NOTICE);
    assert.equal(await noticeCount(browser), 1);

    await press(browser, await notice.$("button[aria-label=Dismiss]"), "Enter");
    await waitForNoNotice(browser);
    assert.notEqual(await focused(browser), "body", "focus moved on");

    browser = await restartAndCheck(app);
    assert.equal(await noticeCount(browser), 0, "it stays dismissed");

    app.github.publish("v99.0.1");
    browser = await app.restart();
    await waitForNotice(browser, "Polarized 99.0.1 is out.");
  },
  { release: "v99.0.0" },
);

appTest(
  "a click that dismisses a new version moves focus on, also with no map",
  "update-dismiss",
  async (app, browser) => {
    const notice = await waitForNotice(browser, NOTICE);
    await pressesLikeMacWebKit(browser);
    await (await notice.$("button[aria-label=Dismiss]")).click();
    await waitForNoNotice(browser);
    assert.equal(await focused(browser), "main", "focus went to the main area");
  },
  { release: "v99.0.0" },
);

appTest(
  "the check for new versions can be switched off and on",
  "update-setting",
  async (app, browser) => {
    await waitForNotice(browser, NOTICE);
    const checkbox = async () =>
      (await openSettingsGroup(browser, "Polarized")).$("//label[contains(., 'Check for new versions')]/input");
    let box = await checkbox();
    assert.ok(await box.isSelected(), "on by default");
    await app.shot("on");

    await press(browser, box, "Space");
    await waitForNoNotice(browser);
    assert.equal(await box.isSelected(), false);
    assert.ok(await box.isFocused(), "focus stays on the checkbox");
    await browser.keys("Escape");
    assert.ok(await (await gear(browser)).isFocused(), "Esc closed Settings");

    // Off is kept, and asks nothing.
    const asked = app.github.asked;
    browser = await app.restart();
    await browser.pause(3000);
    box = await checkbox();
    assert.equal(await box.isSelected(), false);
    assert.equal(app.github.asked, asked, "it asked GitHub while off");
    assert.equal(await noticeCount(browser), 0);

    // On again checks right away.
    await box.click();
    await waitForNotice(browser, NOTICE);
    assert.ok(await box.isSelected());
  },
  { release: "v99.0.0" },
);
