// #265: the Network menu holds Tor, the active map's peers, EVE-Scout's
// feed and zKillboard's (#500), and its button the status that matters most.
// #283: the link to eve-scout.com opens in the system's default browser, and
// the app's window stays where it is. So does zkillboard.com's.
// #713: an open menu stays put while that button gets wider or narrower.

import { push } from "../lib/corners.js";
import { appTest } from "../lib/harness.js";
import {
  assert,
  closeNetwork,
  createMap,
  invoke,
  networkButton,
  openCharacters,
  openMapMenu,
  openNetwork,
  resize,
  waitForSwitcher,
  waitForText,
  waitForTor,
  waitUntil,
} from "../lib/ui.js";

/** The app header's controls, in order, as their kind or text. */
function headerControls(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll(".shell > header :is(select, button)")].map((el) =>
      el.matches("select") ? "switcher" : (el.getAttribute("aria-label") ?? el.textContent.trim().split(/[\s(:]/)[0]),
    ),
  );
}

/** The menu's section named `name`, such as "zKillboard". */
const section = (menu, name) => menu.$(`section[aria-label="${name}"]`);

/** Switches the active map's EVE-Scout import off, whose feed the tests can't
 * reach. */
async function switchEveScoutOff(browser) {
  const map = await openMapMenu(browser);
  await (await map.$("input[type=checkbox]")).click();
  await (await map.$("button=Switch off for everyone")).click();
}

appTest("the Network menu shows Tor, peers and EVE-Scout", "network-menu", async (app, browser) => {
  // With no maps: Tor and EVE-Scout, no peers, and no badge.
  assert.deepEqual(await headerControls(browser), ["Network", "Characters", "Open settings"]);
  await waitForTor(browser);
  const button = await networkButton(browser);
  assert.match(await button.getText(), /Tor connected$/);
  let menu = await openNetwork(browser);
  assert.match(await (await menu.$("section[aria-label=EVE-Scout]")).getText(), /not checked without a map/);
  assert.match(await (await menu.$("section[aria-label=Tor]")).getText(), /Tor connected\s+Maps sync with their members over Tor\./);
  assert.equal(await (await menu.$(".peers")).isExisting(), false, "peers with no map");
  assert.equal(await (await button.$(".badge")).isExisting(), false, "a badge with no map");
  await app.shot("no-maps");
  await closeNetwork(browser);

  // With a map: its peers, and a badge, as it imports a feed not reached.
  await createMap(browser, "Home chain");
  await waitForSwitcher(browser, ["Home chain"], "Home chain");
  assert.deepEqual(await headerControls(browser), ["switcher", "Map", "Network", "Characters", "Open settings"]);
  await waitForText(browser, button, /no peers yet/);
  // The fake feed's port is closed, so it is never reached.
  const badge = await button.$(".badge");
  await badge.waitForExist({ timeout: 30000 });
  assert.equal(await badge.getAttribute("aria-label"), "EVE-Scout not reached");
  menu = await openNetwork(browser);
  await waitForText(browser, await menu.$("section[aria-label=EVE-Scout]"), /not reached/);
  assert.match(await (await menu.$(".peers")).getText(), /Peers of Home chain\s+Nobody else is on this map yet/);
  await app.shot("with-map");

  // The link opens the default browser.
  const before = await browser.getUrl();
  await (await menu.$("a")).click();
  await browser
    .waitUntil(() => app.openedInBrowser().length > 0, { timeout: 5000 })
    .catch(() => {});
  assert.deepEqual(app.openedInBrowser(), ["https://eve-scout.com/#/"]);
  assert.equal(await browser.getUrl(), before, "the window navigated away");
  assert.equal((await browser.getWindowHandles()).length, 1, "a new window opened");

  // Esc closes it, and focus goes back to its button.
  await browser.execute((el) => el.focus(), await menu.$("a"));
  await browser.keys("Escape");
  await menu.waitForExist({ reverse: true });
  assert.ok(await button.isFocused(), "Esc gave focus back to the button");

  // With the import off, EVE-Scout is "off" and the badge goes.
  await switchEveScoutOff(browser);
  await badge.waitForExist({ reverse: true });
  menu = await openNetwork(browser);
  const eveScout = await menu.$("section[aria-label=EVE-Scout]");
  assert.match(await eveScout.getText(), /off\s+The EVE-Scout import is off for this map\. Turn it on in the Map menu\./);
  await app.shot("import-off");
}, { kills: true });

appTest("the Network menu shows how zKillboard's feed is read", "network-zkillboard", async (app, browser) => {
  await waitForTor(browser);
  let menu = await openNetwork(browser);
  await waitForText(browser, await section(menu, "zKillboard"), /not read without a map/);
  await closeNetwork(browser);

  app.zkillboard.publish({ system: 30000142, minutesAgo: 3 });
  await createMap(browser, "Home chain");
  await switchEveScoutOff(browser);
  menu = await openNetwork(browser);
  const kills = await section(menu, "zKillboard");
  await waitForText(browser, kills, /reading, latest kill [34] min ago/, 30000);
  assert.match(await kills.getText(), /This computer reads zKillboard's feed for the map's other members\./);
  const button = await networkButton(browser);
  const badge = await button.$(".badge");
  await badge.waitForExist({ reverse: true });
  await app.shot("reading");

  // Only a click opens zKillboard, in the default browser.
  const before = await browser.getUrl();
  assert.deepEqual(app.openedInBrowser(), []);
  await (await kills.$("a")).click();
  await browser
    .waitUntil(() => app.openedInBrowser().length > 0, { timeout: 5000 })
    .catch(() => {});
  assert.deepEqual(app.openedInBrowser(), ["https://zkillboard.com/"]);
  assert.equal(await browser.getUrl(), before, "the window navigated away");

  // Blocked, with a wait zKillboard asks for.
  app.zkillboard.refuse(429, 12);
  await waitForText(browser, kills, /blocked, latest kill [34] min ago/, 30000);
  assert.match(
    await kills.getText(),
    /zKillboard asked this computer to wait\. Trying again (in \d+ s|now)\. No other member is sending kills either\./,
  );
  assert.equal(await badge.getAttribute("aria-label"), "zKillboard blocks this computer");
  await app.shot("blocked");

  // It goes back by itself, first through a failure that isn't a block.
  app.zkillboard.refuse(503);
  await waitForText(browser, kills, /not reached, latest kill [345] min ago/, 30000);
  assert.match(await kills.getText(), /zKillboard not reached: returned HTTP 503\./);
  assert.equal(await badge.getAttribute("aria-label"), "zKillboard not reached");
  await app.shot("not-reached");
  app.zkillboard.recover();
  await waitForText(browser, kills, /reading, latest kill [345] min ago/, 30000);
  await badge.waitForExist({ reverse: true });
}, { kills: true });

appTest("the badge names every feed that isn't reached", "network-badge", async (app, browser) => {
  await waitForTor(browser);
  await createMap(browser, "Home chain");
  // Both feeds' ports are closed.
  const both = "EVE-Scout not reached, zKillboard not reached";
  const badge = await (await networkButton(browser)).$(".badge");
  await browser.waitUntil(
    async () => (await badge.isExisting()) && (await badge.getAttribute("aria-label")) === both,
    { timeout: 30000, timeoutMsg: `the badge never read "${both}"` },
  );
  const kills = await section(await openNetwork(browser), "zKillboard");
  assert.match(await kills.getText(), /not reached\s+zKillboard not reached: couldn't connect\./);
  await app.shot("both");
});

appTest("with no maps, a character logs in from the bar", "no-maps-login", async (app, browser) => {
  await app.eve.putCharacter(90000001, 30000142);
  await app.eve.willLogIn(90000001, "Test Pilot");
  await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();
  await (await browser.$("button=Log in a character")).click();
  await waitForText(browser, await browser.$("[role=region][aria-label=Characters]"), /Test Pilot\s+Logged in/);
  assert.ok(await (await browser.$("h1=No maps yet")).isDisplayed());
});

/** What the Network button reads, with the "!" of its badge, and where the
 * open menu is, both at one moment. */
function buttonAndMenu(browser) {
  return browser.execute(() => {
    const { left, top } = document.querySelector("header .menu-panel").getBoundingClientRect();
    const text = document.querySelector("header button.network").textContent;
    return { button: text.replace("Network:", "").replace(/\s+/g, " ").trim(), menu: { left, top } };
  });
}

/** Waits until the Network button reads `text`, running `cause` before each
 * look, and returns where the open menu is then. */
async function menuOnceButtonReads(browser, text, cause = () => {}) {
  let last;
  await waitUntil(
    browser,
    async () => {
      await cause();
      last = await buttonAndMenu(browser);
      return last.button === text;
    },
    () => `the Network button never read "${text}"; last: "${last?.button}"`,
    { timeout: 30000 },
  );
  return last.menu;
}

/** Creates the map `name`, whose Network button reads "no peers yet" and has
 * no badge: with the EVE-Scout import off, every feed it takes is reached. */
async function createMapWithoutBadge(browser, name) {
  await waitForTor(browser);
  await createMap(browser, name);
  await invoke(browser, "set_eve_scout_import", { on: false });
  await waitForText(browser, await networkButton(browser), /no peers yet$/);
}

/** Shows Tor as `tor` until Rust's next push of the installation. */
async function pushTor(browser, tor) {
  const installation = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_installation"));
  await push(browser, "installation", { ...installation, tor });
}

appTest("an open menu stays put while the Network button changes", "network-menus-stay", async (app, browser) => {
  await createMapWithoutBadge(browser, "Home chain");
  await openCharacters(browser);
  const menu = await menuOnceButtonReads(browser, "no peers yet");
  await app.shot("before");

  // Another member switches EVE-Scout's import, whose feed isn't reached.
  await invoke(browser, "set_eve_scout_import", { on: true });
  assert.deepEqual(await menuOnceButtonReads(browser, "no peers yet!"), menu, "the badge came");
  await app.shot("badge");
  await invoke(browser, "set_eve_scout_import", { on: false });
  assert.deepEqual(await menuOnceButtonReads(browser, "no peers yet"), menu, "the badge went");

  const connecting = () => pushTor(browser, { kind: "Bootstrapping", percent: 5 });
  assert.deepEqual(await menuOnceButtonReads(browser, "Tor 5 %", connecting), menu, "a shorter status");
  await app.shot("shorter-status");
}, { kills: true });

appTest("in a small window, the Map menu stays put too", "network-menus-stay-small", async (app, browser) => {
  // The switcher before the Map menu cuts this name short, by as much as the
  // Network button needs.
  await createMapWithoutBadge(browser, "The home chain of Hole Dwellers");
  await resize(browser, 640, 480);
  await openMapMenu(browser);
  const menu = await menuOnceButtonReads(browser, "no peers yet");
  await app.shot("before");

  const connecting = () => pushTor(browser, { kind: "Bootstrapping", percent: 5 });
  assert.deepEqual(await menuOnceButtonReads(browser, "Tor 5 %", connecting), menu);
  await app.shot("shorter-status");
}, { kills: true });
