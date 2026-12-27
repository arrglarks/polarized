// #619: "+" in the Destinations box adds a private destination, found by
// name among all systems. The private icon on a line takes it off again and
// puts it back on, with an undo when the line goes with it, and so does the
// System panel's button, with none.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { appTest } from "../lib/harness.js";
import { BOX, privateIcon, waitForDestinations } from "../lib/destinations.js";
import {
  addHome,
  assert,
  card,
  createMap,
  cutOff,
  focused,
  focusOn,
  invoke,
  panel,
  pickSetting,
  pressesLikeMacWebKit,
  restoringSettings,
  searchAndPick,
  setTextSize,
  waitForFocus,
  waitForNotice,
  waitForPanel,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const DODIXIE = 30002659;
const HEK = 30002053;
const SELECT = "Select a system to see routes.";
const ADD = "Add a private destination";

/** The "+" in the box's heading. */
function plus(browser) {
  return browser.$(`${BOX} header button[aria-label="${ADD}"]`);
}

/** The search that "+" opens. */
function search(browser) {
  return browser.$(`${BOX} input[placeholder="${ADD}"]`);
}

/** Adds `name` with "+", which must be closed, and closes the search. */
async function addWithPlus(browser, name) {
  await (await plus(browser)).click();
  await searchAndPick(browser, ADD, name);
  await (await plus(browser)).click();
  await (await search(browser)).waitForExist({ reverse: true });
}

/** Types into the open search, and waits for its hits. */
async function typeAndWait(browser, text) {
  await browser.keys(text);
  const hits = await browser.$(`${BOX} [role=listbox]`);
  await hits.waitForDisplayed();
  return hits;
}

/** Presses `button` from the keyboard. */
async function press(browser, button) {
  await focusOn(browser, button);
  await browser.keys("Enter");
}

/** The systems that `installation.json` has as private destinations. */
function stored(app) {
  const record = JSON.parse(readFileSync(join(app.dataDir, "installation.json"), "utf8"));
  return record.settings.private_destinations;
}

appTest("+ adds a private destination, and taking it off can be undone", "destinations-private", async (app, browser) => {
  await createMap(browser, "Private");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  await waitForDestinations(browser, null, "Jita, you are here");

  // Amarr isn't on the map.
  await (await plus(browser)).click();
  await browser.waitUntil(async () => (await search(browser)).isFocused(), {
    timeoutMsg: "the search never had focus",
  });
  await searchAndPick(browser, ADD, "Amarr");
  await waitForDestinations(browser, null, "Jita, you are here", "Amarr, 11 jumps, 1 low-sec");
  assert.deepEqual(stored(app), [AMARR]);
  assert.ok(await (await search(browser)).isFocused(), "the search lost focus with the pick");

  // Esc: the hits, then the text, then the search itself.
  const hits = await typeAndWait(browser, "Dod");
  await browser.keys("Escape");
  await hits.waitForExist({ reverse: true });
  assert.equal(await (await search(browser)).getValue(), "Dod");
  await browser.keys("Escape");
  await browser.waitUntil(async () => (await (await search(browser)).getValue()) === "", {
    timeoutMsg: "Esc never cleared the text",
  });
  await browser.keys("Escape");
  await (await search(browser)).waitForExist({ reverse: true });
  await waitForFocus(browser, ADD);

  // A home can be private too. It has both icons, and its line stays.
  await press(browser, await privateIcon(browser, JITA));
  await waitForFocus(browser, "Remove private destination Jita");
  const home = await browser.$(`${BOX} li[data-system="${JITA}"] [aria-label="Home"]`);
  assert.ok(await home.isDisplayed(), "the home lost its icon");
  // Only for the picture, which is drawn some time after the page changes.
  await browser.pause(1000);
  await app.shot("both-icons");
  await browser.keys("Enter");
  await waitForFocus(browser, "Make Jita a private destination");

  // Amarr's line goes. Its toast is the first: Jita's removal had none.
  await press(browser, await privateIcon(browser, AMARR));
  await waitForDestinations(browser, null, "Jita, you are here");
  await waitForFocus(browser, "Make Jita a private destination");
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /^Removed private destination Amarr/);
  assert.deepEqual(stored(app), []);
  await app.shot("undo");
  await (await toast.$("button=Undo")).click();
  await waitForDestinations(browser, null, "Jita, you are here", "Amarr, 11 jumps, 1 low-sec");
  assert.deepEqual(stored(app), [AMARR]);
});

appTest("removing a line moves focus to the next, the previous, then the heading", "destinations-focus", async (app, browser) => {
  // With no home the list can become empty.
  await createMap(browser, "Focus");
  await pressesLikeMacWebKit(browser);
  for (const name of ["Amarr", "Dodixie", "Hek"]) await addWithPlus(browser, name);
  await waitForDestinations(browser, SELECT, "Amarr", "Dodixie", "Hek");

  await press(browser, await privateIcon(browser, DODIXIE));
  await waitForDestinations(browser, SELECT, "Amarr", "Hek");
  await waitForFocus(browser, "Remove private destination Hek");
  // By mouse, which on a Mac puts focus nowhere.
  await (await privateIcon(browser, HEK)).click();
  await waitForDestinations(browser, SELECT, "Amarr");
  await waitForFocus(browser, "Remove private destination Amarr");
  await browser.keys("Enter");
  await waitForDestinations(browser, SELECT);
  await waitForFocus(browser, "Destinations");
});

appTest("the System panel makes and removes a destination, without a toast", "destinations-panel", async (app, browser) => {
  await createMap(browser, "Panel");
  await addHome(browser, "Jita", JITA);
  await searchAndPick(browser, "Pin a system", "Amarr");
  await (await card(browser, AMARR)).click();
  await waitForPanel(browser, "System Amarr");

  await press(browser, await (await panel(browser)).$("button=Make destination"));
  await waitForDestinations(browser, null, "Amarr, you are here", "Jita, 11 jumps, 1 low-sec");
  await waitForFocus(browser, "Remove destination");
  // Only for the picture.
  await browser.pause(1000);
  await app.shot("made");
  await browser.keys("Enter");
  await waitForDestinations(browser, null, "Jita, 11 jumps, 1 low-sec");
  await waitForFocus(browser, "Make destination");
  // A toast would have come before the line went.
  assert.ok(!(await (await browser.$(".toast")).isExisting()), "the toggle showed an undo toast");
});

appTest("an add past the limit is refused with the reason", "destinations-limit", async (app, browser) => {
  await createMap(browser, "Full");
  // Tanoo and the 99 systems after it.
  for (let i = 1; i <= 100; i++) {
    await invoke(browser, "add_private_destination", { system: 30000000 + i });
  }
  await (await plus(browser)).click();
  await searchAndPick(browser, ADD, "Amarr");
  await waitForNotice(browser, "you can have at most 100 private destinations; remove one first");
  assert.equal(stored(app).length, 100);
  assert.equal(await focused(browser), ADD);
});

appTest("the search and the icons fit, at 200% in the smallest window too", "destinations-private-fit", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Small");
    await addHome(browser, "Jita", JITA);
    await addWithPlus(browser, "Amarr");
    await addWithPlus(browser, "Dodixie");
    await press(browser, await privateIcon(browser, JITA));
    await waitForFocus(browser, "Remove private destination Jita");
    await press(browser, await privateIcon(browser, JITA));
    await waitForFocus(browser, "Make Jita a private destination");
    await (await card(browser, JITA)).click();
    await waitForPanel(browser, "System Jita");

    const found = [];
    const look = async (step) => {
      // The picture is drawn some time after the page changes.
      await browser.pause(1000);
      await app.shot(step);
      for (const problem of await cutOff(browser)) found.push(`${step}: ${problem}`);
    };
    for (const theme of ["Light", "Dark"]) {
      await pickSetting(browser, "Theme", theme);
      await look(theme);
      await (await plus(browser)).click();
      await typeAndWait(browser, "Dod");
      await look(`${theme}-search`);
      await (await plus(browser)).click();
      await (await search(browser)).waitForExist({ reverse: true });
    }

    await setTextSize(browser, 200);
    await browser.setWindowSize(640, 480);
    await browser.waitUntil(async () => (await browser.execute(() => innerWidth)) === 640, {
      timeoutMsg: "the window never was 640 wide",
    });
    await look("200");
    await (await plus(browser)).click();
    await typeAndWait(browser, "Dod");
    await look("200-search");
    assert.deepEqual(found, []);
  });
});
