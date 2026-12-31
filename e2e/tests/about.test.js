// #367: the About dialog, opened from Settings: what it shows, its links,
// and Close and Esc giving focus back to the gear.

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { appTest } from "../lib/harness.js";
import { assert, openSettings, openSettingsGroup, waitForText } from "../lib/ui.js";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const repoFile = (path) => readFileSync(ROOT + path, "utf8");
const VERSION = JSON.parse(repoFile("crates/app/ui/package.json")).version;
const REPO = "https://github.com/arrglarks/polarized";

const gear = (browser) => browser.$("button[aria-label='Open settings']");

async function openAbout(browser) {
  const group = await openSettingsGroup(browser, "Polarized");
  await (await group.$("button=About Polarized…")).click();
  const dialog = await browser.$("dialog[open]");
  await (await dialog.$("=Issue tracker")).waitForDisplayed();
  return dialog;
}

async function assertClosedToGear(browser, dialog, how) {
  await dialog.waitForExist({ reverse: true });
  assert.ok(await (await gear(browser)).isFocused(), `${how} gave focus back to the gear`);
}

/** Presses Tab until `element` has focus. */
async function tabTo(browser, element, what) {
  for (let i = 0; i < 10; i++) {
    if (await element.isFocused()) return;
    await browser.keys("Tab");
  }
  assert.fail(`Tab never reached ${what}`);
}

appTest("About shows the version, license and notices, and closes to the gear", "about", async (app, browser) => {
  // Settings has the version too, without the commit (#766).
  const settings = await openSettings(browser);
  await waitForText(browser, await settings.$(".version"), new RegExp(`^Version ${VERSION}$`));
  let dialog = await openAbout(browser);
  assert.equal(await (await browser.$(".settings-panel")).isExisting(), false, "Settings closed");
  const close = await dialog.$("button=Close");
  assert.ok(await close.isFocused(), "focus starts on Close");
  assert.equal(await browser.execute(() => document.querySelectorAll("dialog[open] button").length), 1);

  // CI builds from a git checkout, scripts/e2e-linux.sh from a copy without
  // one, which shows the version alone.
  const commit = existsSync(`${ROOT}.git`)
    ? ` (${execFileSync("git", ["rev-parse", "--short", "HEAD"], { cwd: ROOT, encoding: "utf8" }).trim()})`
    : "";
  const version = await (await dialog.$(".version")).getText();
  assert.equal(version, VERSION + commit);
  const text = await dialog.getText();
  assert.match(text, /MIT License/);
  assert.match(text, /Polarized's own code only/);
  assert.match(text, /© 2014 CCP hf\. All rights reserved\./);
  await browser.pause(150);
  await app.shot("open");

  // The links open the default browser.
  for (const [label, url] of [
    ["Source code", REPO],
    ["Issue tracker", `${REPO}/issues`],
  ]) {
    await tabTo(browser, await dialog.$(`=${label}`), label);
    await browser.keys("Enter");
    await browser.waitUntil(() => app.openedInBrowser().at(-1) === url, {
      timeoutMsg: `${label} didn't open ${url}`,
    });
  }
  assert.equal(app.openedInBrowser().length, 2);

  // The long texts start folded; each opens on its own, from the keyboard.
  const texts = [repoFile("LICENSE"), repoFile("THIRD_PARTY_NOTICES")];
  const unfolded = () =>
    browser.execute(() => [...document.querySelectorAll("dialog[open] details")].map((d) => d.open));
  assert.deepEqual(await unfolded(), [false, false]);
  const summaries = await dialog.$$("summary");
  for (const i of [0, 1]) {
    await tabTo(browser, summaries[i], `summary ${i}`);
    await browser.keys("Enter");
    assert.deepEqual(await unfolded(), [true, i === 1]);
    const shown = await browser.execute(
      (n) => document.querySelectorAll("dialog[open] pre")[n].textContent,
      i,
    );
    assert.equal(shown, texts[i]);
  }
  await app.shot("unfolded");

  // The keyboard scrolls to the end of them, with Close still in view.
  await browser.waitUntil(
    async () => {
      await browser.keys("PageDown");
      return browser.execute(() => {
        const box = document.querySelector("dialog[open] .about-text");
        return box.scrollTop > 0 && box.scrollTop + box.clientHeight >= box.scrollHeight - 2;
      });
    },
    { timeoutMsg: "PageDown never reached the end" },
  );
  assert.ok(await close.isDisplayed({ withinViewport: true }), "Close stays in view");
  await app.shot("scrolled");

  await browser.keys("Escape");
  await assertClosedToGear(browser, dialog, "Esc");

  dialog = await openAbout(browser);
  await (await dialog.$("button=Close")).click();
  await assertClosedToGear(browser, dialog, "Close");
});
