// #730: with auto-centre on, the map centres on the followed character at each
// jump, and when a map opens. In between the view is the user's.
// `centring.test.ts` has every case of when it centres; here is the real page.

import { push } from "../lib/corners.js";
import { appTest } from "../lib/harness.js";
import { waitForWritten } from "../lib/storage.js";
import {
  assert,
  createMap,
  dragMap,
  fitView,
  offCentre,
  pickSetting,
  openCharacters,
  releaseMap,
  restoringSettings,
  searchAndPick,
  switchTo,
  viewport,
  waitForCard,
  waitForCentred,
  waitForPresenceCount,
  waitForRest,
  waitForSwitcher,
  waitForSwitchSaved,
  waitForText,
  waitForSelected,
  waitUntil,
  WRITE_TIMEOUT,
  zoomOut,
} from "../lib/ui.js";
import { createParts, partsOf, pickLayout, showMap, showWeb, standIn, waitForLayout } from "../lib/web.js";

const PILOT = 90000002;
const NAME = "Jump Pilot";
const JITA = 30000142;
const AMARR = 30002187;
const HEK = 30002053;
const J214534 = 31000100;
const J120335 = 31000200;

const WAITING = "Stop auto-centre, which is on and waiting for a character on this map";

const button = (browser) => browser.$(".svelte-flow__controls .centre-on-character");

/** Waits until the button says `title`, and whether it looks pressed. */
async function waitForButton(browser, title, pressed) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute(() => {
        const b = document.querySelector(".svelte-flow__controls .centre-on-character");
        return b && { title: b.title, label: b.ariaLabel, pressed: b.ariaPressed, off: b.ariaDisabled };
      });
      return last?.title === title && last.label === title && last.pressed === String(pressed) && last.off === "false";
    },
    () => `the button never said "${title}"; last: ${JSON.stringify(last)}`,
    { timeout: WRITE_TIMEOUT },
  );
}

appTest("auto-centre keeps the map centred on the followed character", "auto-centre", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Follow");
    await searchAndPick(browser, "Add a home", "Amarr");
    await waitForCard(browser, AMARR);
    // It keeps the chain on the view while the character is offline.
    await searchAndPick(browser, "Pin a system", "Jita");
    await waitForCard(browser, JITA);
    await app.eve.putCharacter(PILOT, JITA);
    await app.eve.willLogIn(PILOT, NAME);
    const characters = await openCharacters(browser);
    await (await characters.$("button=Log in a character")).click();
    await waitForText(browser, characters, /Jump Pilot\s+Logged in/);
    await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();
    await waitForPresenceCount(browser, "online", 1);
    await app.eve.putCharacter(PILOT, J214534);
    await waitForCard(browser, J214534);
    await fitView(browser);
    await waitForButton(browser, `Centre on ${NAME}`, false);
    assert.ok((await offCentre(browser, J214534)) > 20, "the fitted view isn't already centred on it");
    const { zoom } = await viewport(browser);

    // The second click comes while the first one's pan still runs, or just after.
    await (await button(browser)).doubleClick();
    await waitForButton(browser, `Stop keeping centred on ${NAME}`, true);
    await waitForCentred(browser, J214534, zoom);
    await app.shot("on");

    await app.eve.putCharacter(PILOT, J120335);
    await waitForCard(browser, J120335);
    await waitForCentred(browser, J120335, zoom);

    // The view is the user's until the next jump, here to a system that is on
    // the map already.
    await dragMap(browser, 150, 90);
    assert.ok((await offCentre(browser, J120335)) > 100, "the map was dragged");
    await waitForButton(browser, `Stop keeping centred on ${NAME}`, true);
    await app.eve.putCharacter(PILOT, J214534);
    await waitForCentred(browser, J214534, zoom);

    // It is on for every map, and a map that opens is centred, wherever its
    // view was.
    await dragMap(browser, 150, 90);
    await createMap(browser, "Other");
    await waitForSwitcher(browser, ["Follow", "Other"], "Other");
    await searchAndPick(browser, "Add a home", "Hek");
    await waitForCard(browser, HEK);
    await waitForButton(browser, WAITING, true);
    await switchTo(browser, "Follow");
    await waitForCard(browser, J214534);
    await waitForCentred(browser, J214534, zoom);

    // The character has to log in again after a restart, as the keychain is in
    // memory here: auto-centre waits for it, and can be switched off.
    await waitForSwitchSaved(app);
    await waitForWritten(browser, { autoCentre: "on" });
    browser = await app.restart();
    await waitForCard(browser, J214534);
    await waitForButton(browser, WAITING, true);
    const map = await partsOf(browser);
    await push(browser, "active-map-view", { map: { ...map, followed: { system: J214534, name: NAME } } });
    await waitForCentred(browser, J214534, (await viewport(browser)).zoom);
    await waitForButton(browser, `Stop keeping centred on ${NAME}`, true);

    const before = await viewport(browser);
    await (await button(browser)).click();
    await waitForButton(browser, `Keep centred on ${NAME}`, false);
    assert.deepEqual(await viewport(browser), before, "switching it off leaves the view");

    // A double click switches it on with the card in the middle already, too.
    // The pause keeps it from counting on from the click before.
    await browser.pause(1000);
    await (await button(browser)).doubleClick();
    await browser.pause(300);
    await waitForButton(browser, `Stop keeping centred on ${NAME}`, true);
  });
});

for (const layout of ["Tree", "Web"]) {
  appTest(`auto-centre follows jumps, not edits (${layout})`, `auto-centre-${layout}`, async (app, browser) => {
    await restoringSettings(app, async () => {
      await createParts(browser, "Parts");
      const parts = await partsOf(browser);
      if (layout === "Web") browser = await showWeb(app);
      await waitForCard(browser, JITA);
      /** The map of `systems`, with the character in `at`. */
      const mapOf = (lines, at) =>
        standIn(parts, {
          systems: [...new Set([1, ...lines.flat()])],
          connections: lines.map(([a, b]) => ({ id: `${a}:${b}`, a, b })),
          selected: at,
          followed: at === null ? null : { system: at, name: "Bee" },
        });
      const small = [[1, 2]];
      const larger = [[1, 2], [2, 3]];
      const large = [[1, 2], [2, 3], [1, 4], [1, 5], [1, 6]];

      await showMap(browser, mapOf(small, 1), [1, 2]);
      await fitView(browser);
      const { zoom } = await viewport(browser);
      await (await button(browser)).doubleClick();
      await waitForButton(browser, "Stop keeping centred on Bee", true);
      await waitForCentred(browser, 1, zoom);

      // A jump that adds a system.
      await showMap(browser, mapOf(larger, 3), [1, 2, 3]);
      await waitForCentred(browser, 3, zoom);

      // An edit that shifts the cards: the view only holds the selected one still.
      await dragMap(browser, 120, 60);
      const off = await offCentre(browser, 3);
      assert.ok(off > 100, "the map was dragged");
      await showMap(browser, mapOf(large, 3), [1, 2, 3, 4, 5, 6]);
      await waitForRest(browser);
      await browser.pause(500);
      assert.ok(Math.abs((await offCentre(browser, 3)) - off) < 1, "an edit doesn't centre the map");

      // A jump during a drag waits until the user lets go.
      await dragMap(browser, 40, 30, { hold: true });
      const dragged = await viewport(browser);
      await push(browser, "active-map-view", { map: mapOf(large, 1) });
      await waitForSelected(browser, 1);
      await browser.pause(500);
      assert.deepEqual(await viewport(browser), dragged, "the drag isn't cut short");
      await releaseMap(browser);
      await waitForCentred(browser, 1, zoom);

      // With nobody to follow it waits.
      await push(browser, "active-map-view", { map: mapOf(large, null) });
      await waitForButton(browser, WAITING, true);
      await dragMap(browser, 120, 60);
      await push(browser, "active-map-view", { map: mapOf(large, 5) });
      await waitForCentred(browser, 5, zoom);
      await app.shot("centred");

      // A change of layout or direction has the map fitted, and then centred.
      const out = await zoomOut(browser);
      if (layout === "Web") await pickLayout(browser, "Tree");
      else await pickSetting(browser, "Tree direction", "Top to bottom");
      await waitForLayout(browser, "Tree");
      let fitted;
      await waitUntil(
        browser,
        async () => {
          fitted = (await viewport(browser)).zoom;
          return fitted !== out.zoom && (await offCentre(browser, 5)) < 2;
        },
        () => `5 wasn't in the middle of the fitted map, at zoom ${fitted}; before: ${out.zoom}`,
      );
      await fitView(browser);
      assert.ok(Math.abs((await viewport(browser)).zoom - fitted) < 0.01, "it kept the zoom the map was fitted at");
      assert.ok((await offCentre(browser, 5)) > 20, "and the fitted map isn't centred on it by itself");
    });
  });
}
