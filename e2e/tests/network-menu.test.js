// #265: the Network menu holds Tor, the active map's peers, EVE-Scout's
// feed and zKillboard's (#500), and its button the status that matters most.
// #283: the link to eve-scout.com opens in the system's default browser, and
// the app's window stays where it is. So does zkillboard.com's.
// #713: an open menu stays put while that button gets wider or narrower,
// #716: unless the bar wraps or unwraps, when the menu would cover it.
// #796: it shows one group at a time, as Settings does.

import { push } from "../lib/corners.js";
import { createGatedMap, DWELLERS, setUpEve } from "../lib/gated.js";
import { appTest } from "../lib/harness.js";
import {
  assert,
  closeNetwork,
  createMap,
  cutOff,
  groupValues,
  invoke,
  networkButton,
  openCharacters,
  openMapMenu,
  openNetwork,
  openNetworkGroup,
  resize,
  restoringSettings,
  setTextSize,
  switchTo,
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

/** What the menu's list says of its groups. */
const values = (browser) => groupValues(browser, ".network-panel");

/** The name of the group that shows in the open menu. */
const shownGroup = (browser) =>
  browser.execute(() => document.querySelector(".network-panel .picked").getAttribute("aria-label"));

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
  assert.deepEqual(await values(browser), ["Integrations: Tor connected"], "only Integrations with no map");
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
  // It opens on Peers, and says in the list what is wrong in another group.
  menu = await openNetwork(browser);
  assert.match(await (await menu.$(".picked")).getText(), /Peers of Home chain\s+Nobody else is on this map yet/);
  assert.deepEqual(await values(browser), ["Peers: no peers yet", "Integrations: EVE-Scout not reached"]);
  await app.shot("with-map");
  await openNetworkGroup(browser, "Integrations");
  await waitForText(browser, await menu.$("section[aria-label=EVE-Scout]"), /not reached/);
  await app.shot("integrations");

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
  // It opens on the group picked last.
  menu = await openNetwork(browser);
  assert.equal(await shownGroup(browser), "Integrations");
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
  menu = await openNetworkGroup(browser, "Integrations");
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
  const kills = await section(await openNetworkGroup(browser, "Integrations"), "zKillboard");
  assert.match(await kills.getText(), /not reached\s+zKillboard not reached: couldn't connect\./);
  await app.shot("both");
});

appTest("a gated map's access is a group of its own, which keeps what is under way in it", "network-access", async (app, browser) => {
  await restoringSettings(app, async () => {
    await setUpEve(app);
    await waitForTor(browser);
    await createMap(browser, "Open chain");
    await waitForSwitcher(browser, ["Open chain"], "Open chain");
    await createGatedMap(browser, "Gated chain", [DWELLERS.name]);
    await waitForSwitcher(browser, ["Gated chain", "Open chain"], "Gated chain");

    // By keyboard, from the Network button: Enter shows a group, and focus stays.
    await openNetwork(browser);
    for (const [group, name] of [
      ["Peers", "Peers of Gated chain"],
      ["Access", "Access"],
    ]) {
      await browser.keys("Tab");
      await browser.keys("Enter");
      assert.equal(await shownGroup(browser), name);
      assert.equal(await browser.execute(() => document.activeElement.firstChild.textContent.trim()), group);
    }
    const access = await openNetworkGroup(browser, "Access");
    await waitForText(browser, access, /Gated: members must be in[\s\S]*ACL: Off/);
    assert.equal((await values(browser))[1], "Access: ACL off");

    // A refusal and a name half typed are there after a look at another group.
    await (await access.$("button=Turn the ACL on")).click();
    const refusal = await access.$(".refusal");
    await refusal.waitForDisplayed({ timeoutMsg: "an ACL that locks this member out wasn't refused" });
    const why = await refusal.getText();
    const box = () => browser.$('.network-panel input[aria-label="Exact character name"]');
    await (await box()).setValue("Bee Kee");
    await app.shot("access");
    await openNetworkGroup(browser, "Peers");
    assert.equal(await (await box()).isDisplayed(), false, "the ACL's controls show under Peers");
    await openNetworkGroup(browser, "Access");
    assert.equal(await (await box()).getValue(), "Bee Kee");
    assert.equal(await (await browser.$(".network-panel .refusal")).getText(), why);
    await closeNetwork(browser);

    // A map that isn't gated has no Access, so Peers shows instead.
    await switchTo(browser, "Open chain");
    await waitForSwitcher(browser, ["Gated chain", "Open chain"], "Open chain");
    await openNetwork(browser);
    assert.equal(await shownGroup(browser), "Peers of Open chain");
    assert.equal((await values(browser)).length, 2);
    await closeNetwork(browser);
    await switchTo(browser, "Gated chain");
    await waitForSwitcher(browser, ["Gated chain", "Open chain"], "Gated chain");
    await openNetwork(browser);
    assert.equal(await shownGroup(browser), "Access");
    await closeNetwork(browser);

    // Without the width for the list, a select has the groups, and what is
    // wrong in a closed one shows below it.
    await resize(browser, 640, 480);
    await setTextSize(browser, 200);
    await openNetworkGroup(browser, "Access");
    await waitForText(browser, await browser.$(".network-panel .groups"), /Integrations: .*EVE-Scout not reached/, 30000);
    assert.deepEqual(await cutOff(browser), []);
    await app.shot("select");
    await browser.keys("Escape");
    await (await browser.$(".network-panel")).waitForExist({ reverse: true });
    assert.ok(await (await networkButton(browser)).isFocused(), "Esc gave focus back to the button");
  });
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

/** What the Network button reads, the row of the open menu's button and of
 * the gear (0 is the top bar's first), how far the menu is below the lowest
 * button of its bar, and where it is, all at one moment. */
function rowsAndMenu(browser) {
  return browser.execute(() => {
    const box = (el) => el.getBoundingClientRect();
    const firstRow = box(document.querySelector("header .switcher"));
    const row = (el) => (box(el).top < firstRow.bottom ? 0 : 1);
    const open = document.querySelector("[data-menu-toggle][aria-expanded=true]");
    const bar = open.closest("header, .toolbar");
    const bottoms = [...bar.querySelectorAll("[data-menu-toggle]")].map((el) => box(el).bottom);
    const { left, top } = box(bar.querySelector(".menu-panel"));
    const network = document.querySelector("header button.network").textContent;
    return {
      button: network.replace("Network:", "").replace(/\s+/g, " ").trim(),
      rows: { open: row(open), gear: row(document.querySelector("header .settings [data-menu-toggle]")) },
      gap: top - Math.max(...bottoms),
      menu: { left, top },
    };
  });
}

/** Shows Tor as `tor` until the Network button reads `text`, the bar is laid
 * out as `rows`, and the open menu is right under its bar's buttons, so that
 * it covers none. Returns where the menu is. */
async function menuClearOfBar(browser, tor, text, rows) {
  let last;
  await waitUntil(
    browser,
    async () => {
      await pushTor(browser, tor);
      last = await rowsAndMenu(browser);
      const inRows = last.rows.open === rows.open && last.rows.gear === rows.gear;
      return last.button === text && inRows && last.gap > 0 && last.gap < 8;
    },
    () => `no menu right under the bar with "${text}" in rows ${JSON.stringify(rows)}; last: ${JSON.stringify(last)}`,
  );
  return last.menu;
}

const connecting = (percent) => ({ kind: "Bootstrapping", percent });

appTest("an open menu makes way when the bar wraps", "network-menus-wrap", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMapWithoutBadge(browser, "The home chain of Hole Dwellers");
    await resize(browser, 640, 480);

    // The longer status leaves no room for the gear beside Characters.
    await setTextSize(browser, 140);
    await pushTor(browser, connecting(5));
    await openCharacters(browser);
    const oneRow = await menuClearOfBar(browser, connecting(5), "Tor 5 %", { open: 0, gear: 0 });
    await app.shot("one-row");
    const wrapped = await menuClearOfBar(browser, connecting(100), "Tor 100 %", { open: 0, gear: 1 });
    await app.shot("gear-wrapped");
    const wider = await menuClearOfBar(browser, { kind: "Ready" }, "no peers yet", { open: 0, gear: 1 });
    assert.deepEqual(wider, wrapped, "it moved though the rows stayed");
    const unwrapped = await menuClearOfBar(browser, connecting(5), "Tor 5 %", { open: 0, gear: 0 });
    assert.deepEqual(unwrapped, oneRow, "it isn't back where it was");
    await app.shot("unwrapped");
    await (await browser.$("header [data-menu-toggle][aria-expanded=true]")).click();

    // Here Characters itself goes to the second row, where the gear is already.
    await setTextSize(browser, 150);
    await pushTor(browser, connecting(5));
    await openCharacters(browser);
    await menuClearOfBar(browser, connecting(5), "Tor 5 %", { open: 0, gear: 1 });
    await app.shot("characters-above");
    await menuClearOfBar(browser, { kind: "Ready" }, "no peers yet", { open: 1, gear: 1 });
    await app.shot("characters-wrapped");
  });
}, { kills: true });

appTest("a menu below the bar makes way too when the bar wraps", "network-counts-wrap", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMapWithoutBadge(browser, "The home chain of Hole Dwellers");
    await resize(browser, 640, 480);
    await setTextSize(browser, 140);
    await pushTor(browser, connecting(5));
    await (await browser.$("button.online-count")).click();
    const oneRow = await menuClearOfBar(browser, connecting(5), "Tor 5 %", { open: 1, gear: 0 });
    await app.shot("one-row");
    await menuClearOfBar(browser, connecting(100), "Tor 100 %", { open: 1, gear: 1 });
    await app.shot("wrapped");
    const unwrapped = await menuClearOfBar(browser, connecting(5), "Tor 5 %", { open: 1, gear: 0 });
    assert.deepEqual(unwrapped, oneRow, "it isn't back where it was");
    await app.shot("unwrapped");
  });
}, { kills: true });
