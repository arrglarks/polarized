// #265: the Network menu holds Tor, the active map's peers and EVE-Scout's
// feed, and its button the status that matters most. #283: the link to
// eve-scout.com opens in the system's default browser, and the app's window
// stays where it is.

import { appTest } from "../lib/harness.js";
import {
  assert,
  closeNetwork,
  createMap,
  networkButton,
  openMapMenu,
  openNetwork,
  waitForSwitcher,
  waitForText,
  waitForTor,
} from "../lib/ui.js";

/** The header's controls, in order, as their kind or text. */
function headerControls(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll("header select, header button")].map((el) =>
      el.matches("select") ? "switcher" : (el.getAttribute("aria-label") ?? el.textContent.trim().split(/[\s(:]/)[0]),
    ),
  );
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
  const map = await openMapMenu(browser);
  await (await map.$("input[type=checkbox]")).click();
  await (await map.$("button=Switch off for everyone")).click();
  await badge.waitForExist({ reverse: true });
  menu = await openNetwork(browser);
  const eveScout = await menu.$("section[aria-label=EVE-Scout]");
  assert.match(await eveScout.getText(), /off\s+The EVE-Scout import is off for this map\. Turn it on in the Map menu\./);
  await app.shot("import-off");
});

appTest("with no maps, a character logs in from the bar", "no-maps-login", async (app, browser) => {
  await app.eve.putCharacter(90000001, 30000142);
  await app.eve.willLogIn(90000001, "Test Pilot");
  await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();
  await (await browser.$("button=Log in a character")).click();
  await waitForText(browser, await browser.$("[role=region][aria-label=Characters]"), /Test Pilot\s+Logged in/);
  assert.ok(await (await browser.$("h1=No maps yet")).isDisplayed());
});
