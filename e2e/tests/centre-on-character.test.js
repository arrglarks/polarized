// #271: the map controls' "centre on my character" button pans to the
// followed character's card at the current zoom, and changes nothing
// else. With auto-centre off (#730) the view doesn't go to a character by
// itself: after a jump the selected system is still where it was on screen
// (#688 D42).

import { appTest } from "../lib/harness.js";
import {
  assert,
  boxes,
  card,
  createMap,
  fitView,
  hasClass,
  offCentre,
  openCharacters,
  searchAndPick,
  switchTo,
  viewport,
  waitForCard,
  waitForPresenceCount,
  waitForSwitcher,
  waitForText,
} from "../lib/ui.js";

const PILOT = 90000002;
const NAME = "Jump Pilot";
const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;
const J120335 = 31000200;

appTest("the centre button pans to the followed character", "centre-on-character", async (app, browser) => {
  await createMap(browser, "Follow");
  await searchAndPick(browser, "Add a home", "Amarr");
  await waitForCard(browser, AMARR);
  await app.eve.putCharacter(PILOT, JITA);
  await app.eve.willLogIn(PILOT, NAME);
  const characters = await openCharacters(browser);
  await (await characters.$("button=Log in a character")).click();
  await waitForText(browser, characters, /Jump Pilot\s+Logged in/);
  await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();

  // In Jita, which isn't shown: nothing to centre on.
  const button = await browser.$(".svelte-flow__controls .centre-on-character");
  await waitForPresenceCount(browser, "online", 1);
  assert.equal(await button.getAttribute("aria-disabled"), "true");
  assert.equal(await button.getAttribute("title"), "No character to follow on this map");
  const before = await viewport(browser);
  await button.click();
  await browser.pause(500);
  assert.deepEqual(await viewport(browser), before, "a button that's off doesn't pan");
  await app.shot("off");

  // A jump onto the map: the button is on, and nothing has panned yet.
  await app.eve.putCharacter(PILOT, J214534);
  await waitForCard(browser, J214534);
  await browser.waitUntil(async () => (await button.getAttribute("aria-disabled")) === "false", {
    timeout: 20000,
    timeoutMsg: "the button never came on",
  });
  assert.equal(await button.getAttribute("title"), `Centre on ${NAME}`);

  // Pick Amarr by hand and leave the character off-centre.
  await (await card(browser, AMARR)).click();
  await browser.waitUntil(async () => hasClass(await (await card(browser, AMARR)).$(".card"), "selected"));
  await fitView(browser);
  const fitted = await viewport(browser);
  assert.ok((await offCentre(browser, J214534)) > 20, "the fitted view isn't already centred on it");

  await button.click();
  await browser.pause(800);
  const centred = await viewport(browser);
  assert.equal(centred.zoom, fitted.zoom, "the zoom is kept");
  assert.ok((await offCentre(browser, J214534)) < 2, "J214534's card is in the middle");
  assert.ok(
    await hasClass(await (await card(browser, AMARR)).$(".card"), "selected"),
    "the hand-picked system stays selected",
  );
  assert.ok(!(await hasClass(await (await card(browser, J214534)).$(".card"), "selected")));
  await app.shot("centred");

  // The pan is kept as the map's view, like any other.
  await createMap(browser, "Other");
  await waitForSwitcher(browser, ["Follow", "Other"], "Other");
  await switchTo(browser, "Follow");
  await waitForCard(browser, J214534);
  await browser.pause(300);
  assert.deepEqual(await viewport(browser), centred, "Follow comes back centred");

  // A jump moves the character, not what the user is looking at.
  const amarr = () => boxes(browser, `.svelte-flow__node[data-id="${AMARR}"]`);
  const [held] = await amarr();
  await app.eve.putCharacter(PILOT, J120335);
  await waitForCard(browser, J120335);
  await browser.pause(500);
  const [now] = await amarr();
  assert.ok(Math.hypot(now.left - held.left, now.top - held.top) < 0.6, "a jump doesn't pan");
  assert.equal((await viewport(browser)).zoom, centred.zoom, "a jump doesn't zoom");
});
