// #620: whether routes are shorter, safer or less secure is chosen with the
// link in the Destinations box's heading or in Settings. Both show the same
// choice, and the counts follow it.
// #621: which connections routes may use is chosen in Settings.

import { appTest } from "../lib/harness.js";
import { preferenceLink, waitForDestinations } from "../lib/destinations.js";
import {
  addHome,
  assert,
  card,
  createMap,
  fitView,
  gear,
  groupValues,
  invoke,
  openSettings,
  openSettingsGroup,
  pickSetting,
  pressesLikeMacWebKit,
  searchAndPick,
  settingSelect,
  shownSelects,
  waitForCard,
  waitForPanel,
  waitForText,
} from "../lib/ui.js";
import { waitUntil } from "../lib/waitUntil.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;

/** Waits until the heading and then Settings say `preference`. */
async function waitForPreference(browser, preference) {
  await waitForText(browser, await preferenceLink(browser), new RegExp(`^${preference}$`));
  const settings = await openSettings(browser);
  let last;
  await waitUntil(
    browser,
    async () => (last = await groupValues(browser)).includes(`Routes: ${preference}`),
    () => `the list never said ${preference}: ${last}`,
  );
  const select = await settingSelect(browser, "Prefer routes that are");
  assert.equal(await browser.execute((el) => el.selectedOptions[0].textContent, select), preference);
  await (await gear(browser)).click();
  await settings.waitForExist({ reverse: true });
}

appTest("which routes are preferred is chosen in the box and in Settings", "destinations-settings", async (app, browser) => {
  await createMap(browser, "Ways");
  await addHome(browser, "Jita", JITA);
  await searchAndPick(browser, "Add a home", "Amarr");
  await waitForCard(browser, AMARR);
  await searchAndPick(browser, "Pin a system", "J214534");
  await waitForCard(browser, J214534);
  // Two jumps through J-space, where the way through high-sec takes 34.
  await invoke(browser, "connect", { a: JITA, b: J214534 });
  await invoke(browser, "connect", { a: J214534, b: AMARR });
  await fitView(browser);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  const shows = (line) => waitForDestinations(browser, null, "Jita, you are here", `Amarr, ${line}`);
  const [shorter, safer, lessSecure] = ["2 jumps, 1 J-space", "34 jumps", "2 jumps, 1 high-sec, 1 J-space"];
  await shows(shorter);
  await waitForPreference(browser, "Shorter");

  await pressesLikeMacWebKit(browser);
  const link = await preferenceLink(browser);
  await link.click();
  await shows(safer);
  assert.ok(await link.isFocused(), "the link keeps focus");
  assert.equal(await link.getAttribute("aria-label"), "Routes: Safer");
  await waitForPreference(browser, "Safer");

  await pickSetting(browser, "Prefer routes that are", "Less secure");
  await shows(lessSecure);
  await waitForPreference(browser, "Less secure");
  // Only for the picture, which is drawn some time after the page changes.
  await openSettingsGroup(browser, "Routes");
  await browser.pause(1000);
  await app.shot("less-secure");
  await (await gear(browser)).click();

  // Both presses count, though no push comes between them.
  await browser.execute((el) => {
    el.click();
    el.click();
  }, link);
  await shows(safer);
  await waitForPreference(browser, "Safer");

  browser = await app.restart();
  await waitForCard(browser, JITA);
  await (await card(browser, JITA)).click();
  await shows(safer);
  await waitForPreference(browser, "Safer");
});

appTest("which connections routes may use is chosen in Settings", "route-connections", async (app, browser) => {
  await createMap(browser, "Holes");
  await addHome(browser, "Jita", JITA);
  await searchAndPick(browser, "Add a home", "Amarr");
  await waitForCard(browser, AMARR);
  await searchAndPick(browser, "Pin a system", "J214534");
  await waitForCard(browser, J214534);
  // Both of size M, as every hole from high-sec to a C1 is.
  await invoke(browser, "connect", { a: JITA, b: J214534 });
  await invoke(browser, "connect", { a: J214534, b: AMARR });
  await fitView(browser);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  const shows = (line) => waitForDestinations(browser, null, "Jita, you are here", `Amarr, ${line}`);
  const [throughHoles, byGate] = ["2 jumps, 1 J-space", "11 jumps, 1 low-sec"];
  await shows(throughHoles);

  await openSettingsGroup(browser, "Routes");
  assert.deepEqual(await shownSelects(browser), {
    "Prefer routes that are": "[Shorter], Safer, Less secure",
    "End-of-life connections that routes use": "None, [EOL 4h], EOL 4h and 1h",
    "Low-mass connections that routes use": "None, [Reduced], Reduced and critical",
    "Smallest hole for routes": "[Any], M, L, XL",
  });
  await (await gear(browser)).click();

  await pickSetting(browser, "Smallest hole for routes", "L");
  await shows(byGate);
  await pickSetting(browser, "Smallest hole for routes", "M");
  await shows(throughHoles);

  await pickSetting(browser, "Smallest hole for routes", "XL");
  await pickSetting(browser, "End-of-life connections that routes use", "EOL 4h and 1h");
  await pickSetting(browser, "Low-mass connections that routes use", "None");
  await shows(byGate);

  browser = await app.restart();
  await waitForCard(browser, JITA);
  await (await card(browser, JITA)).click();
  await shows(byGate);
  await openSettingsGroup(browser, "Routes");
  assert.deepEqual(await shownSelects(browser), {
    "Prefer routes that are": "[Shorter], Safer, Less secure",
    "End-of-life connections that routes use": "None, EOL 4h, [EOL 4h and 1h]",
    "Low-mass connections that routes use": "[None], Reduced, Reduced and critical",
    "Smallest hole for routes": "Any, M, L, [XL]",
  });
});
