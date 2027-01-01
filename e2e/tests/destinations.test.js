// #616: the Destinations box over the map lists the map's homes, with how
// far each is from the selected system over stargates and connections. It
// follows the selection and the followed character, opens and closes with
// the toolbar's button, and lies over neither the side panel nor the zoom
// controls.

import { appTest } from "../lib/harness.js";
import { BOX, destinationsButton, FOLD, SELECT, showMany, waitForDestinations } from "../lib/destinations.js";
import { paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  boxes,
  card,
  clickGhost,
  connectionId,
  createMap,
  fitView,
  focusOn,
  invoke,
  openCharacters,
  overlap,
  pickSetting,
  restoringSettings,
  searchAndPick,
  switchTo,
  waitForCard,
  waitForGhosts,
  waitForPanel,
  waitForSelected,
  waitForSwitcher,
  waitForText,
} from "../lib/ui.js";

const PILOT = 90000002;
const JITA = 30000142;
const MAURASI = 30000140;
const J214534 = 31000100;

appTest("the box says how far each home is from the selected system", "destinations", async (app, browser) => {
  await createMap(browser, "Homes");
  await waitForDestinations(browser, SELECT);
  await browser.waitUntil(async () => !overlap(...(await boxes(browser, BOX, "p.hint"))), {
    timeoutMsg: "the box is over the hint of an empty map",
  });
  await app.shot("empty-map");

  await addHome(browser, "Jita", JITA);
  await searchAndPick(browser, "Add a home", "J214534");
  await waitForCard(browser, J214534);
  await waitForDestinations(browser, SELECT, "J214534", "Jita");
  await fitView(browser);
  await (await card(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  await waitForDestinations(browser, null, "Jita, you are here", "J214534, no route");

  // Through Maurasi, which is next to Jita.
  await searchAndPick(browser, "Pin a system", "Maurasi");
  await waitForCard(browser, MAURASI);
  await invoke(browser, "connect", { a: MAURASI, b: J214534 });
  await waitForDestinations(browser, null, "Jita, you are here", "J214534, 2 jumps, 1 J-space");
  await app.shot("a-route");
  await invoke(browser, "report_mass", { connection: connectionId(MAURASI, J214534), mass: "Critical" });
  await waitForDestinations(
    browser,
    null,
    "Jita, you are here",
    "J214534, 2 jumps, only through a doubtful connection, 1 J-space",
  );
  const shown = await browser.execute(
    (line) => document.querySelector(line).textContent.replace(/\s+/g, " ").trim(),
    `${BOX} li[data-system="${J214534}"] .shown`,
  );
  assert.equal(shown, "– ⚠ 2 J214534 J1");
  // Only for the picture, which is drawn some time after the page changes.
  await browser.pause(1000);
  await app.shot("a-doubtful-route");

  // An unknown system is no start: a click on one starts from the system it
  // leads out of.
  await paste(browser, wormholeScan("ABC-123"));
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  await fitView(browser);
  await (await card(browser, MAURASI)).click();
  await waitForSelected(browser, MAURASI);
  await clickGhost(browser, "Jita", JITA, "ABC-123");
  await waitForDestinations(
    browser,
    null,
    "Jita, you are here",
    "J214534, 2 jumps, only through a doubtful connection, 1 J-space",
  );
});

appTest("the box follows a character off the map", "destinations-character", async (app, browser) => {
  await createMap(browser, "Travels");
  await addHome(browser, "Jita", JITA);
  await waitForDestinations(browser, SELECT, "Jita");
  await app.eve.putCharacter(PILOT, MAURASI);
  await app.eve.willLogIn(PILOT, "Jump Pilot");
  const characters = await openCharacters(browser);
  await (await characters.$("button=Log in a character")).click();
  await waitForText(browser, characters, /Jump Pilot\s+Logged in/);
  await waitForDestinations(browser, "From Maurasi, where Jump Pilot is.", "Jita, 1 jump");
  await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();
  await app.shot("off-the-map");

  await app.eve.putCharacter(PILOT, JITA);
  await waitForDestinations(browser, null, "Jita, you are here");
  await waitForSelected(browser, JITA);

  // With nothing selected, routes still start where the character is.
  await invoke(browser, "select_system", { systemId: null });
  await waitForDestinations(browser, "From Jita, where Jump Pilot is.", "Jita, you are here");
  await app.shot("nothing-selected");
});

appTest("the toolbar opens and closes the box, and Esc doesn't", "destinations-toggle", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "First");
    await addHome(browser, "Jita", JITA);
    await waitForDestinations(browser, SELECT, "Jita");
    const box = await browser.$(BOX);
    const button = await destinationsButton(browser);
    assert.equal(await button.getText(), "Hide destinations");

    // Esc after a press in the box, and with focus on its buttons.
    await (await box.$("p")).click();
    await browser.keys("Escape");
    for (const focus of [await browser.$(FOLD), button]) {
      await focusOn(browser, focus);
      await browser.keys("Escape");
    }

    // Had Esc closed the box, this would open it.
    await button.click();
    await box.waitForExist({ reverse: true });
    assert.equal(await button.getText(), "Destinations");

    // It stays closed on another map, and opens with what is there now.
    await createMap(browser, "Second");
    await waitForSwitcher(browser, ["First", "Second"], "Second");
    await addHome(browser, "Maurasi", MAURASI);
    assert.ok(!(await (await browser.$(BOX)).isExisting()), "the box opened with the other map");
    await (await destinationsButton(browser)).click();
    await waitForDestinations(browser, SELECT, "Maurasi");
    await switchTo(browser, "First");
    await waitForDestinations(browser, SELECT, "Jita");
  });
});

appTest("a long list scrolls inside the box, beside either side panel", "destinations-long", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Long");
    await addHome(browser, "Jita", JITA);
    await (await card(browser, JITA)).click();
    await waitForPanel(browser, "System Jita");
    await waitForDestinations(browser, null, "Jita, you are here");
    await showMany(browser, 60);

    const found = [];
    for (const [width, height] of [[1200, 800], [640, 480]]) {
      for (const side of ["Left", "Right"]) {
        await browser.setWindowSize(1200, 800);
        await pickSetting(browser, "Side panel", side);
        await browser.setWindowSize(width, height);
        await browser.waitUntil(async () => (await browser.execute(() => innerWidth)) === width, {
          timeoutMsg: `the window never was ${width} wide`,
        });
        await browser.pause(150);
        const name = `${width}x${height}, panel ${side}`;
        await app.shot(name.replace(/[ ,]+/g, "-"));
        const all = ["aside", ".svelte-flow__controls", ".toolbar"];
        const [box, map, ...others] = await boxes(browser, BOX, ".canvas", ...all);
        if (box.left - map.left > 60 || box.top - map.top > 20) found.push(`not in the corner: ${name}`);
        if (box.right > map.right || box.bottom > map.bottom) found.push(`past the map: ${name}`);
        for (const [i, other] of others.entries()) {
          if (overlap(box, other)) found.push(`over ${all[i]}: ${name}`);
        }
        const scrolls = await browser.execute((box) => {
          const list = document.querySelector(`${box} .body`);
          const last = list.querySelector("li:last-child");
          last.scrollIntoView({ block: "nearest" });
          const [l, r] = [list.getBoundingClientRect(), last.getBoundingClientRect()];
          const inView = r.bottom <= l.bottom + 1 && document.querySelector(".canvas").scrollTop === 0;
          list.scrollTop = 0;
          return list.scrollHeight > list.clientHeight && list.scrollWidth <= list.clientWidth && inView;
        }, BOX);
        if (!scrolls) found.push(`the list doesn't scroll: ${name}`);
      }
    }
    assert.deepEqual(found, []);
  });
});
