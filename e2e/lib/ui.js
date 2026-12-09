// What a user does in the app, in WebDriver terms. Selectors follow what is
// on screen (button labels, ARIA names) rather than implementation details
// where the UI offers them.

import assert from "node:assert/strict";

/** Creates a map through the empty state's or the header's button. */
export async function createMap(browser, name) {
  const empty = await browser.$("button=Create a map");
  const button = (await empty.isExisting()) ? empty : await browser.$("button=New map");
  await button.click();
  await submitName(browser, name, "Create");
}

/** Renames the active map through the header's button. */
export async function renameActiveMap(browser, name) {
  await (await browser.$("button=Rename")).click();
  await submitName(browser, name, "Rename");
}

async function submitName(browser, name, submit) {
  const dialog = await browser.$("dialog[open]");
  const input = await dialog.$("input");
  await input.waitForDisplayed();
  await input.clearValue();
  await input.setValue(name);
  await (await dialog.$(`button=${submit}`)).click();
  await dialog.waitForExist({ reverse: true });
}

/** The map switcher's options as `{ name, selected }`. */
export async function switcher(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll("header select option")].map((o) => ({
      name: o.textContent.trim(),
      selected: o.selected,
    })),
  );
}

/** Waits until the switcher lists `names` (in order) with `active` selected. */
export async function waitForSwitcher(browser, names, active) {
  await browser.waitUntil(
    async () => {
      const options = await switcher(browser);
      return (
        JSON.stringify(options.map((o) => o.name)) === JSON.stringify(names) &&
        options.find((o) => o.selected)?.name === active
      );
    },
    { timeoutMsg: `the switcher never showed ${names} with ${active} active` },
  );
}

/** Picks `name` in the map switcher. */
export async function switchTo(browser, name) {
  await (await browser.$("header select")).selectByVisibleText(name);
}

/** Types into a system search box and picks the first hit named `system`. */
export async function searchAndPick(browser, placeholder, system, scope = browser) {
  const input = await scope.$(`input[placeholder="${placeholder}"]`);
  await input.setValue(system);
  const hit = await input
    .parentElement()
    .$(`//li/button[contains(normalize-space(.), "${system}")]`);
  await hit.waitForDisplayed();
  await hit.click();
}

/**
 * Fits the map to the window with the zoom controls' button. Pan and zoom
 * are the user's: the view is fitted only when a map first shows, so
 * systems added since can be off screen until the user fits it.
 */
export async function fitView(browser) {
  await (await browser.$(".svelte-flow__controls-fitview")).click();
  await browser.pause(300);
}

/** A system's card on the map, by system ID. */
export function card(browser, systemId) {
  return browser.$(`.svelte-flow__node[data-id="${systemId}"]`);
}

/** Waits for a card to show, and returns it. */
export async function waitForCard(browser, systemId) {
  const found = await card(browser, systemId);
  await found.waitForDisplayed({ timeoutMsg: `system ${systemId} never showed on the map` });
  return found;
}

/** A connection's line on the map, by its `low:high` ID. */
export function connection(browser, a, b) {
  const [low, high] = a < b ? [a, b] : [b, a];
  return browser.$(`.svelte-flow__edge[data-id="${low}:${high}"]`);
}

/**
 * Clicks the middle of `element` with the pointer, as a user would: what
 * gets the click is whatever is on top there, not necessarily `element`.
 */
export async function clickMiddleOf(browser, element) {
  const { x, y } = await browser.execute((el) => {
    const r = el.getBoundingClientRect();
    return { x: Math.round(r.x + r.width / 2), y: Math.round(r.y + r.height / 2) };
  }, element);
  await browser.action("pointer").move({ x, y, origin: "viewport" }).down().up().perform();
}

/**
 * Clicks a connection's line a quarter of the way along, clear of its label.
 * WebKitWebDriver won't click SVG elements, so this clicks the spot with the
 * pointer. The line must be straight (both ends in one row).
 */
export async function clickConnection(browser, a, b) {
  const [low, high] = a < b ? [a, b] : [b, a];
  const { x, y } = await browser.execute((id) => {
    const path = document.querySelector(`.svelte-flow__edge[data-id="${id}"] path`);
    const r = path.getBoundingClientRect();
    return { x: Math.round(r.x + r.width / 4), y: Math.round(r.y + r.height / 2) };
  }, `${low}:${high}`);
  await browser
    .action("pointer")
    .move({ x, y, origin: "viewport" })
    .down()
    .up()
    .perform();
}

/** The open side panel (a system's or a connection's). */
export function panel(browser) {
  return browser.$("aside");
}

/** Waits for the notice that contains `text`. */
export async function waitForNotice(browser, text) {
  const notice = await browser.$(`//ul[contains(@class, "notices")]/li[contains(., "${text}")]`);
  await notice.waitForDisplayed({ timeoutMsg: `no notice saying "${text}"` });
  return notice;
}

/** Waits for `element`'s text to match `pattern`, and returns the text. */
export async function waitForText(browser, element, pattern, timeout = 10000) {
  let last = "";
  await browser.waitUntil(
    async () => {
      last = await element.getText();
      return pattern.test(last);
    },
    { timeout, timeoutMsg: `text never matched ${pattern}; last: "${last}"` },
  );
  return last;
}

/** Opens the characters menu if it is closed. */
export async function openCharacters(browser) {
  const button = await browser.$("//button[starts-with(normalize-space(.), 'Characters')]");
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  return browser.$(".menu .panel");
}

/** Opens the active map's peers menu if it is closed, and returns its panel. */
export async function openPeers(browser) {
  const button = await browser.$("//button[starts-with(normalize-space(.), 'Peers:')]");
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  const panel = await browser.$(".peers-panel");
  await panel.waitForDisplayed();
  return panel;
}

export async function closePeers(browser) {
  const button = await browser.$("//button[starts-with(normalize-space(.), 'Peers:')]");
  if ((await button.getAttribute("aria-expanded")) === "true") await button.click();
}

/** Opens the join dialog from the empty state or the header. */
export async function openJoin(browser) {
  const empty = await browser.$("button=Join a map");
  const button = (await empty.isExisting()) ? empty : await browser.$("button=Join map");
  await button.click();
  const dialog = await browser.$("dialog[open]");
  await dialog.waitForDisplayed();
  return dialog;
}

export async function addHome(browser, name, id) {
  await searchAndPick(browser, "Add a home", name);
  await fitView(browser);
  await waitForCard(browser, id);
}

/** Waits for a card that arrives by sync, fitting the view as it may land off screen. */
export async function waitForSyncedCard(browser, id) {
  await browser.waitUntil(
    async () => {
      await fitView(browser);
      return (await browser.$(`.svelte-flow__node[data-id="${id}"]`)).isDisplayed();
    },
    { timeout: 30000, timeoutMsg: `system ${id} never arrived by sync` },
  );
}

export { assert };
