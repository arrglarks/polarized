// #265: the Settings panel and text size. The size applies at once, is kept
// across restarts and leaves the map's cards alone; at 200% in the smallest
// window nothing is cut off. #574: the theme, which follows the system until
// Light or Dark is picked.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste } from "../lib/scans.js";
import { closeCharacters } from "../lib/gated.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  createMap,
  cutOff,
  fitView,
  gear,
  ghost,
  networkButton,
  openCharacters,
  openMapMenu,
  openNetwork,
  openSettings,
  pickSetting,
  pressesLikeMacWebKit,
  pressMapButton,
  resetPanelWidth,
  restoringSettings,
  searchAndPick,
  setTextSize,
  waitForCard,
  waitForGhosts,
  waitForSwitcher,
  wormholeButton,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;

/** The font size in px of the first element `selector` matches. */
function fontSize(browser, selector) {
  return browser.execute((s) => Number.parseFloat(getComputedStyle(document.querySelector(s)).fontSize), selector);
}

appTest("text size steps from 50% to 200%, and is kept", "text-size", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Home chain");
    await addHome(browser, "Jita", JITA);
    const CARD = ".svelte-flow__node .card";
    assert.equal(await fontSize(browser, "header button"), 15, "100% is today's size");
    const cardSize = await fontSize(browser, CARD);

    // From the keyboard: opening keeps focus on the gear, and Tab goes in.
    const button = await gear(browser);
    await browser.execute((el) => el.focus(), button);
    await browser.keys("Enter");
    let panel = await browser.$(".settings-panel");
    await panel.waitForDisplayed();
    assert.ok(await button.isFocused(), "opening keeps focus on the gear");
    await browser.keys("Tab");
    const smaller = await panel.$("button[aria-label='Decrease text size']");
    const larger = await panel.$("button[aria-label='Increase text size']");
    const shown = await panel.$("output");
    assert.ok(await smaller.isFocused());
    assert.equal(await (await panel.$("button=Reset to 100%")).isExisting(), false, "Reset at 100%");

    // Down to 50%, where − is disabled, says so and keeps focus.
    for (let i = 0; i < 6; i++) await browser.keys("Enter");
    assert.equal(await shown.getText(), "50%");
    assert.equal(await smaller.getAttribute("aria-disabled"), "true");
    assert.ok(await smaller.isFocused(), "focus stays on −");
    assert.equal(await fontSize(browser, "header button"), 7.5);
    assert.equal(await fontSize(browser, CARD), cardSize, "the cards keep their size");
    await app.shot("50");

    // Reset goes back to 100%, and focus moves on as the button goes.
    await browser.keys(["Tab"]);
    await browser.keys(["Tab"]);
    const reset = await panel.$("button=Reset to 100%");
    assert.ok(await reset.isFocused());
    await browser.keys("Enter");
    await reset.waitForExist({ reverse: true });
    assert.equal(await shown.getText(), "100%");
    assert.ok(await larger.isFocused(), "focus goes to + from Reset");

    // Up to 200%, where + is disabled.
    for (let i = 0; i < 11; i++) await browser.keys("Enter");
    assert.equal(await shown.getText(), "200%");
    assert.equal(await larger.getAttribute("aria-disabled"), "true");
    assert.equal(await fontSize(browser, "header button"), 30);
    assert.equal(await fontSize(browser, CARD), cardSize, "the cards keep their size");
    await app.shot("200");

    // Esc closes it and gives focus back; so does opening another menu.
    await browser.keys("Escape");
    await panel.waitForExist({ reverse: true });
    assert.ok(await button.isFocused(), "Esc gave focus back to the gear");
    await button.click();
    await panel.waitForExist();
    await openNetwork(browser);
    assert.equal(await button.getAttribute("aria-expanded"), "false", "another menu closes it");

    // By mouse too, where a press doesn't focus a button (macOS).
    await pressesLikeMacWebKit(browser);
    await button.click();
    await panel.waitForExist();
    assert.ok(await button.isFocused(), "a click leaves focus on the gear");
    await smaller.click();
    assert.ok(await smaller.isFocused(), "a click leaves focus on −");
    await browser.keys("Escape");
    await panel.waitForExist({ reverse: true });
    assert.ok(await button.isFocused(), "Esc gave focus back to the gear after a click");

    // Kept across a restart. (The webview writes it down within a second.)
    await setTextSize(browser, 150);
    await browser.pause(1500);
    browser = await app.restart();
    assert.equal(await fontSize(browser, "header button"), 22.5);
    panel = await openSettings(browser);
    assert.equal(await (await panel.$("output")).getText(), "150%");

    // A saved value that isn't one of the steps falls back to 100%.
    await browser.execute(() => localStorage.setItem("polarized.textSize", "1234"));
    await browser.pause(1500);
    browser = await app.restart();
    assert.equal(await fontSize(browser, "header button"), 15);
  });
});

/** The page's background, and the one its native controls go by. */
function backgrounds(browser) {
  return browser.execute(() => {
    const probe = document.createElement("span");
    probe.style.color = "Canvas";
    document.body.append(probe);
    const native = getComputedStyle(probe).color;
    probe.remove();
    return { page: getComputedStyle(document.body).backgroundColor, native };
  });
}

/** Checks that the whole UI is in the light or the dark theme. */
async function assertTheme(browser, name, when) {
  const { page, native } = await backgrounds(browser);
  assert.equal(page, name === "light" ? "rgb(246, 247, 249)" : "rgb(17, 22, 31)", `the page is ${name} ${when}`);
  if (name === "light") assert.equal(native, "rgb(255, 255, 255)", `native controls are light ${when}`);
  else assert.notEqual(native, "rgb(255, 255, 255)", `native controls are dark ${when}`);
}

for (const system of ["light", "dark"]) {
  const other = system === "light" ? "dark" : "light";
  const [System, Other] = [system, other].map((t) => t[0].toUpperCase() + t.slice(1));
  appTest(
    `on a ${system} system, the theme follows it until one is picked, which is kept`,
    `theme-${system}-system`,
    async (app, browser) => {
      await restoringSettings(app, async () => {
        await assertTheme(browser, system, "at first");
        await pickSetting(browser, "Theme", Other);
        await assertTheme(browser, other, `once ${Other} is picked`);
        await openSettings(browser);

        // The webview writes it down within a second.
        await browser.pause(1500);
        await app.shot(other);
        browser = await app.restart();
        await assertTheme(browser, other, "after a restart");

        // From the keyboard: Tab goes from the text size to the options.
        const panel = await openSettings(browser);
        const larger = await panel.$("button[aria-label='Increase text size']");
        const chosen = () =>
          browser.execute(
            () => document.querySelector("[role=radiogroup][aria-label=Theme] [aria-checked=true]").textContent,
          );
        assert.equal(await chosen(), Other);
        await browser.execute((el) => el.focus(), larger);
        await browser.keys("Tab");
        await browser.keys("Enter");
        assert.equal(await chosen(), "System");
        await assertTheme(browser, system, "once System is picked");
        await browser.pause(150);
        await app.shot(system);
        await (await gear(browser)).click();

        await pickSetting(browser, "Theme", System);
        await assertTheme(browser, system, `once ${System} is picked`);
      });
    },
    { darkSystem: system === "dark" },
  );
}

appTest("at 200% in the smallest window, nothing is cut off", "text-size-200", async (app, browser) => {
  await restoringSettings(app, async () => {
    const found = [];
    const look = async (step) => {
      await browser.pause(150);
      for (const problem of await cutOff(browser)) found.push(`${step}: ${problem}`);
      await app.shot(step);
    };
    await browser.setWindowSize(640, 480);
    await browser.waitUntil(async () => (await browser.execute(() => `${innerWidth}x${innerHeight}`)) === "640x480", {
      timeoutMsg: "the window never was 640x480",
    });
    await setTextSize(browser, 200);
    await look("no-maps");
    const NAME = "A map with quite a long name, as an alliance might give it";
    await createMap(browser, NAME);
    await waitForSwitcher(browser, [NAME], NAME);
    await openMapMenu(browser);
    await look("map-menu");
    await (await browser.$("button=Leave map…")).click();
    await look("leave");
    // The bar's second row is under the open menu: Esc, in it, gets it back.
    await browser.keys("Escape");
    await browser.keys("Escape");
    await openNetwork(browser);
    await look("network");
    await (await networkButton(browser)).click();
    await app.eve.putCharacter(90000001, JITA);
    await app.eve.willLogIn(90000001, "Test Pilot");
    const characters = await openCharacters(browser);
    await (await characters.$("button=Log in a character")).click();
    await (await characters.$("button=Log out…")).waitForExist();
    await look("characters");
    await closeCharacters(browser);
    await openSettings(browser);
    await look("settings");
    await (await browser.$("button=About Polarized…")).click();
    const about = await browser.$("dialog[open]");
    await (await about.$("details")).waitForDisplayed();
    await look("about");
    for (const summary of await about.$$("summary")) await summary.click();
    await look("about-unfolded");
    await browser.keys("Escape");
    await about.waitForExist({ reverse: true });
    for (const [label, step] of [["Create a map…", "create"], ["Join a map…", "join"]]) {
      await pressMapButton(browser, label);
      await (await browser.$("dialog[open]")).waitForDisplayed();
      await look(step);
      await browser.keys("Escape");
    }

    // The side panels, as narrow as they go. Set up at 100%, where the map
    // has room to click in.
    await setTextSize(browser, 100);
    await browser.setWindowSize(1200, 800);
    await addHome(browser, "Jita", JITA);
    await (await card(browser, JITA)).click();
    const aside = await browser.$("aside[aria-label='System Jita']");
    await aside.waitForDisplayed();
    await searchAndPick(browser, "Connect to a system", "Amarr", aside);
    await waitForCard(browser, AMARR);
    await paste(browser, FULL_SCAN);
    await waitForGhosts(browser, [`${JITA}/ABC-123`]);
    const narrow = () =>
      browser.execute(() => {
        const edge = document.querySelector("[role=separator][aria-label='Resize panel']");
        for (let i = 0; i < 40; i++) edge.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
      });
    await narrow();
    for (const [step, open] of [
      ["system", async () => {}],
      ["connection", () => clickConnection(browser, JITA, AMARR)],
      ["unknown", async () => (await ghost(browser, JITA, "ABC-123")).click()],
    ]) {
      await browser.setWindowSize(1200, 800);
      await setTextSize(browser, 100);
      await fitView(browser);
      await open();
      await setTextSize(browser, 200);
      await browser.setWindowSize(640, 480);
      await browser.pause(300);
      const width = await browser.execute(() => document.querySelector("aside").getBoundingClientRect().width);
      assert.equal(Math.round(width), 240, "the panel is at its narrowest");
      const height = await browser.execute(() => document.querySelector("aside").scrollHeight);
      await look(step);
      // The rest of the panel, a screen at a time, for the screenshots.
      for (let y = 200, n = 2; y < height; y += 200, n++) {
        await browser.execute((top) => (document.querySelector("aside").scrollTop = top), y);
        await app.shot(`${step}-${n}`);
      }
      // What opens in it: a wormhole's row, the Add form and its kinds, and the
      // removal question.
      const pressed = async (label, as) => {
        await browser.execute((text) => {
          const button = [...document.querySelectorAll("aside button")].find(
            (b) => b.textContent.trim() === text || b.getAttribute("aria-label") === text,
          );
          button.scrollIntoView();
          button.click();
        }, label);
        await look(`${step}-${as}`);
      };
      if (step === "system") {
        const search = await aside.$('input[placeholder="Connect to a system"]');
        for (const typed of ["J1644", "Sak"]) {
          await search.setValue(typed);
          await (await aside.$("li[role=option]")).waitForExist();
          await look(`system-search-${typed}`);
          await search.clearValue();
        }
        for (const [sig, group, as] of [
          ["no sig", "Wormhole to Amarr", "connection"],
          ["ABC-123", "Wormhole ABC-123", "wormhole"],
        ]) {
          const line = await wormholeButton(browser, sig);
          await browser.execute((el) => el.click(), line);
          await (await aside.$(`[role=group][aria-label='${group}']`)).waitForDisplayed();
          await browser.execute((el) => el.scrollIntoView(), line);
          await look(`system-${as}`);
        }
        await pressed("Kind of ABC-123: Wormhole", "wormhole-kinds");
        await pressed("Add", "add");
        await pressed("Kind: Unknown", "kinds");
      } else if (step === "connection") {
        await pressed("Remove…", "removal");
        await pressed("Cancel", "removal-cancelled");
      }
    }
    await resetPanelWidth(browser);
    assert.deepEqual(found, []);
  });
});
