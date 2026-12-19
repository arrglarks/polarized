// #265: the Settings panel and text size. The size applies at once, is kept
// across restarts and leaves the map's cards alone; at 200% in the smallest
// window nothing is cut off.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste } from "../lib/scans.js";
import { closeCharacters } from "../lib/gated.js";
import {
  addHome,
  assert,
  card,
  clickConnection,
  createMap,
  fitView,
  ghost,
  networkButton,
  openCharacters,
  openMapMenu,
  openNetwork,
  pressesLikeMacWebKit,
  pressMapButton,
  resetPanelWidth,
  searchAndPick,
  waitForCard,
  waitForGhosts,
  waitForSwitcher,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;

function gear(browser) {
  return browser.$("button[aria-label='Open settings']");
}

async function openSettings(browser) {
  const button = await gear(browser);
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  const panel = await browser.$(".settings-panel");
  await panel.waitForDisplayed();
  return panel;
}

/** Presses − or + until text size reads `percent`, and closes Settings. */
async function setTextSize(browser, percent) {
  const panel = await openSettings(browser);
  const shown = async () => Number.parseInt(await (await panel.$("output")).getText(), 10);
  while ((await shown()) !== percent) {
    const label = (await shown()) < percent ? "Increase text size" : "Decrease text size";
    await (await panel.$(`button[aria-label='${label}']`)).click();
  }
  await (await gear(browser)).click();
}

/** The font size in px of the first element `selector` matches. */
function fontSize(browser, selector) {
  return browser.execute((s) => Number.parseFloat(getComputedStyle(document.querySelector(s)).fontSize), selector);
}

/** Runs `body`, then puts text size back: tests share what is saved. */
async function restoringTextSize(app, body) {
  try {
    await body();
  } finally {
    await app.browser?.execute(() => localStorage.removeItem("polarized.textSize")).catch(() => {});
    await app.browser?.pause(1000);
  }
}

appTest("text size steps from 50% to 200%, and is kept", "text-size", async (app, browser) => {
  await restoringTextSize(app, async () => {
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

/**
 * What can't be seen or reached: anything outside the map canvas that runs
 * past the window, or past a box that cuts it off without scrolling to it.
 * Nothing should need scrolling sideways. The map switcher may shorten its
 * name, and a field its text.
 */
function cutOff(browser) {
  return browser.execute(() => {
    const problems = [];
    const page = document.documentElement;
    if (page.scrollHeight > innerHeight) problems.push(`the page is ${page.scrollHeight} high in ${innerHeight}`);
    if (page.scrollWidth > innerWidth) problems.push(`the page is ${page.scrollWidth} wide in ${innerWidth}`);
    const name = (el) => {
      const label = el.getAttribute("aria-label") ?? el.textContent.trim().replace(/\s+/g, " ").slice(0, 40);
      return `<${el.tagName.toLowerCase()} class="${el.getAttribute("class") ?? ""}"> ${label}`;
    };
    const modal = document.querySelector("dialog[open]");
    for (const el of (modal ?? document.querySelector(".shell")).querySelectorAll("*")) {
      if (el.closest(".svelte-flow, .visually-hidden, .resize, .switcher, option, svg *")) continue;
      const r = el.getBoundingClientRect();
      const style = getComputedStyle(el);
      if (/auto|scroll/.test(style.overflowX) && !el.matches("input, textarea") && el.scrollWidth > el.clientWidth) {
        problems.push(`${name(el)}: scrolls sideways, ${el.scrollWidth} wide in ${el.clientWidth}`);
      }
      if (r.width === 0 || r.height === 0 || style.visibility === "hidden") continue;
      let [left, right, top, bottom] = [0, innerWidth, 0, innerHeight];
      let scrolls = false;
      for (let box = el.parentElement; box; box = box.parentElement) {
        const { overflowX, overflowY } = getComputedStyle(box);
        if (overflowX === "visible" && overflowY === "visible") continue;
        const b = box.getBoundingClientRect();
        left = Math.max(left, b.left);
        right = Math.min(right, b.right);
        if (overflowY === "auto" || overflowY === "scroll") scrolls = true;
      }
      if (r.left < left - 1 || r.right > right + 1) {
        problems.push(`${name(el)}: ${Math.round(r.left)}–${Math.round(r.right)} in ${Math.round(left)}–${Math.round(right)}`);
      } else if (!scrolls && (r.top < top - 1 || r.bottom > bottom + 1)) {
        problems.push(`${name(el)}: down to ${Math.round(r.bottom)} of ${bottom}`);
      } else if (el.matches("button, p, h1, h2, h3, h4, label, li") && el.scrollWidth > el.clientWidth + 1 && style.display !== "inline" && style.display !== "contents") {
        problems.push(`${name(el)}: its content is ${el.scrollWidth} wide in ${el.clientWidth}`);
      }
      // A select can't wrap: what it shows must fit beside its arrow.
      if (el.matches("select")) {
        const ruler = document.createElement("canvas").getContext("2d");
        ruler.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
        const wide = ruler.measureText(el.selectedOptions[0]?.textContent.trim() ?? "").width;
        const room = el.clientWidth - Number.parseFloat(style.paddingLeft) - Number.parseFloat(style.paddingRight);
        if (wide > room + 1) problems.push(`${name(el).slice(0, 60)}: “${el.selectedOptions[0].textContent.trim()}” is ${Math.round(wide)} wide in ${Math.round(room)}`);
      }
    }
    return problems;
  });
}

appTest("at 200% in the smallest window, nothing is cut off", "text-size-200", async (app, browser) => {
  await restoringTextSize(app, async () => {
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
      // What opens in it: the Add form and its kinds, Leads to, and the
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
        await pressed("Leads to", "leads-to");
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
