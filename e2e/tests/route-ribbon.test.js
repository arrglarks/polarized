// #624: a picked destination's route shows in a ribbon beside the
// Destinations box: a square per system, its legs in words (#625), a link to
// the doubtful route and back, and a click on a square to centre the map on
// its system. It follows the start, and works by keyboard alone. A route
// through a hidden chain shows the chain meanwhile (#762).

import { appTest } from "../lib/harness.js";
import {
  BOX,
  destinationLine,
  destinationsButton,
  FOLD,
  legs,
  plus,
  privateIcon,
  RIBBON,
  search,
  SELECT,
  square,
  waitForDestinations,
  waitForLegs,
  waitForLineFocus,
  waitForPointed,
  waitForRibbon,
  waitForRouteOnMap,
} from "../lib/destinations.js";
import {
  addHome,
  assert,
  boxes,
  card,
  clickConnection,
  connectionId,
  createMap,
  cutOff,
  fitView,
  focused,
  focusOn,
  invoke,
  offCentre,
  outOfReach,
  overlap,
  pickSetting,
  pressesLikeMacWebKit,
  resize,
  restoringSettings,
  setTextSize,
  waitForCard,
  waitForCardGone,
  waitForConnection,
  waitForFocus,
  waitForPanel,
  waitForRest,
  waitForSelected,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const PERIMETER = 30000144;
const AMARR = 30002187;
const DODIXIE = 30002659;
const HEK = 30002053;
const J214534 = 31000100;

const MAIN = {
  says: "Jita → Amarr: 11 jumps",
  link: "Show 2 jumps through a doubtful connection",
  systems: 12,
};
const DOUBTFUL = {
  says: "Jita → Amarr: ⚠ 2 jumps through a doubtful connection",
  link: "Show 11 jumps without a doubtful connection",
  systems: 3,
};
/** The same routes on the map (#626). */
const MAIN_ON_MAP = { rings: [JITA, AMARR], exits: { [JITA]: "11 gates → Amarr" } };
const DOUBTFUL_ON_MAP = {
  dashes: [connectionId(JITA, J214534), connectionId(J214534, AMARR)],
  back: [connectionId(J214534, AMARR)],
  rings: [JITA, AMARR, J214534],
};
const HOLE = "J214534 (C1), A-R00001, through a doubtful connection";

/** A map with Jita and Amarr as homes, Jita selected: 11 jumps by gate, or 2
 * through J214534 and a connection that is mass critical. */
async function setUp(browser) {
  await createMap(browser, "Routes");
  await addHome(browser, "Jita", JITA);
  await addHome(browser, "Amarr", AMARR);
  await invoke(browser, "connect", { a: JITA, b: J214534 });
  await invoke(browser, "connect", { a: J214534, b: AMARR });
  await invoke(browser, "report_mass", { connection: connectionId(JITA, J214534), mass: "Critical" });
  await waitForCard(browser, J214534);
  await waitForConnection(browser, J214534, AMARR);
  await fitView(browser);
  // Its card may be under the box.
  await invoke(browser, "select_system", { systemId: JITA });
  await waitForPanel(browser, "System Jita");
  await waitForDestinations(
    browser,
    null,
    "Jita, you are here",
    "Amarr, 11 jumps, or 2 jumps through a doubtful connection, 1 low-sec",
  );
}

/** Gives the critical connection its signature in Jita, and reports it at
 * EOL 1h. */
async function scanTheWayIn(browser) {
  const connection = connectionId(JITA, J214534);
  await invoke(browser, "add_signature", {
    systemId: JITA,
    sigId: "ABC-123",
    scanGroup: "Signature",
    group: "Wormhole",
    name: null,
  });
  await invoke(browser, "claim_signature", { connection, systemId: JITA, sigId: "ABC-123" });
  await invoke(browser, "report_eol", { connection, stage: "Eol1h" });
  // Once the map shows them, so that nothing on it moves later.
  await browser.waitUntil(
    () =>
      browser.execute(() =>
        [...document.querySelectorAll(".connection-label")].some((l) => l.textContent.includes("EOL")),
      ),
    { timeoutMsg: "the map never showed the connection at EOL" },
  );
  await waitForRest(browser);
}

/** Where the cards are and how the map is panned and zoomed. */
function placed(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll(".svelte-flow__viewport, .svelte-flow__node")].map(
      (el) => `${el.dataset.id}: ${el.style.transform}`,
    ),
  );
}

/** Which squares are circles with a mark, and which marks are in the warning
 * colour, by place on the route. */
function holes(browser) {
  return browser.execute((ribbon) => {
    const warning = document.createElement("i");
    warning.style.color = "var(--eol-4h)";
    document.body.append(warning);
    const colour = getComputedStyle(warning).color;
    warning.remove();
    const found = { round: [], warned: [] };
    [...document.querySelectorAll(`${ribbon} ol:not(.legs) li`)].forEach((li, i) => {
      const mark = getComputedStyle(li, "::before");
      if (getComputedStyle(li.querySelector("button")).borderRadius === "50%") found.round.push(i);
      if (mark.content !== "none" && mark.backgroundColor === colour) found.warned.push(i);
    });
    return found;
  }, RIBBON);
}

appTest("a picked route shows in a ribbon, with its doubtful second route", "route-ribbon", async (app, browser) => {
  await restoringSettings(app, async () => {
    await setUp(browser);
    await scanTheWayIn(browser);
    const before = await placed(browser);

    await (await destinationLine(browser, AMARR)).click();
    await waitForRibbon(browser, MAIN);
    await waitForLegs(browser, /^11 gates → Amarr$/);
    assert.deepEqual(await holes(browser), { round: [], warned: [] });
    await waitForRouteOnMap(browser, MAIN_ON_MAP);
    await (await square(browser, 1)).moveTo();
    await waitForPointed(browser, "Ikuchi (0.9), The Forge");
    // Only for the pictures, which are drawn some time after the page changes.
    await browser.pause(1000);
    await app.shot("main");

    await (await browser.$(`${RIBBON} header .link`)).click();
    await waitForRibbon(browser, DOUBTFUL);
    await waitForLegs(
      browser,
      /^ABC-123 · M · EOL · (1h 00m|5\dm \d\ds) · crit → J214534$/,
      /^No sig · M → Amarr$/,
    );
    const [counting] = await legs(browser);
    await browser.waitUntil(async () => (await legs(browser))[0] !== counting, {
      timeoutMsg: "the time left never counted down",
    });
    assert.deepEqual(await holes(browser), { round: [1, 2], warned: [1] });
    await (await square(browser, 1)).moveTo();
    await waitForPointed(browser, HOLE);
    await waitForRouteOnMap(browser, { ...DOUBTFUL_ON_MAP, rings: [JITA, AMARR], pointed: [J214534] });
    // The map marks the route the ribbon shows.
    await (await destinationsButton(browser)).click();
    await waitForRouteOnMap(browser, {});
    await (await destinationsButton(browser)).click();
    await waitForRouteOnMap(browser, DOUBTFUL_ON_MAP);
    // Folding the box hides the ribbon too, and the pick stays.
    await (await browser.$(FOLD)).click();
    await waitForRibbon(browser, null);
    await waitForRouteOnMap(browser, {});
    await (await browser.$(FOLD)).click();
    await waitForRibbon(browser, DOUBTFUL);
    await waitForRouteOnMap(browser, DOUBTFUL_ON_MAP);
    assert.deepEqual(await placed(browser), before, "showing a route moved the map");
    for (const theme of ["Light", "Dark"]) {
      await pickSetting(browser, "Theme", theme);
      await (await square(browser, 1)).moveTo();
      await browser.pause(1000);
      await app.shot(`doubtful-${theme}`);
    }

    assert.ok((await offCentre(browser, J214534)) > 20, "the fitted view isn't already centred on it");
    await (await square(browser, 1)).click();
    await browser.waitUntil(async () => (await offCentre(browser, J214534)) < 2, {
      timeoutMsg: "the map never centred on the system",
    });
    await waitForSelected(browser, JITA);

    await focusOn(browser, await square(browser, 1));
    await browser.keys("Escape");
    await waitForRibbon(browser, null);
    await waitForLineFocus(browser, AMARR);
    await waitForRouteOnMap(browser, {});
  });
});

appTest("a picked route through a hidden chain shows it until it is closed", "route-ribbon-hidden", async (app, browser) => {
  await createMap(browser, "Hidden");
  await addHome(browser, "Perimeter", PERIMETER);
  await invoke(browser, "connect", { a: JITA, b: J214534 });
  await invoke(browser, "connect", { a: J214534, b: AMARR });
  await invoke(browser, "add_private_destination", { system: AMARR });
  await invoke(browser, "select_system", { systemId: PERIMETER });
  // Nothing says that the way is hidden.
  await waitForDestinations(browser, null, "Perimeter, you are here", "Amarr, 3 jumps, 1 J-space");
  const chain = [JITA, J214534, AMARR];
  const hidden = async () => {
    for (const system of chain) await waitForCardGone(browser, system);
  };
  await hidden();

  await (await destinationLine(browser, AMARR)).click();
  await waitForRibbon(browser, { says: "Perimeter → Amarr: 3 jumps", link: null, systems: 4 });
  for (const system of chain) {
    await waitForCard(browser, system);
    const dimmed = await browser.$(`.svelte-flow__node.kept[data-id="${system}"]`);
    await dimmed.waitForExist({ timeoutMsg: `${system} isn't dimmed` });
  }
  await waitForText(browser, await browser.$(".kept-chain"), /^Nobody here, shown for the route$/);
  await waitForRouteOnMap(browser, {
    dashes: [connectionId(JITA, J214534), connectionId(J214534, AMARR)],
    rings: [JITA, PERIMETER, AMARR, J214534],
    exits: { [PERIMETER]: "1 gate → Jita" },
  });
  await fitView(browser);
  await app.shot("shown");

  // Its connections open, and the panel then keeps the chain first.
  await clickConnection(browser, JITA, J214534);
  await waitForPanel(browser, "Connection Jita to J214534");
  await waitForText(browser, await browser.$(".kept-chain"), /hides once you close the panel$/);
  await (await browser.$("aside button[aria-label='Close']")).click();
  await waitForPanel(browser, "System Perimeter");
  await waitForText(browser, await browser.$(".kept-chain"), /shown for the route$/);

  await (await browser.$(FOLD)).click();
  await hidden();
  await (await browser.$(FOLD)).click();
  await waitForCard(browser, J214534);
  await (await browser.$(`${RIBBON} button[aria-label="Close"]`)).click();
  await waitForRibbon(browser, null);
  await hidden();
  await waitForCard(browser, PERIMETER);
});

appTest("the ribbon works by keyboard alone, and says when there is no route", "route-ribbon-keys", async (app, browser) => {
  await setUp(browser);
  await addHome(browser, "Perimeter", PERIMETER);
  await waitForCard(browser, PERIMETER);

  // Picks, points, switches and closes without a mouse.
  await focusOn(browser, await destinationLine(browser, AMARR));
  await browser.keys("Enter");
  await waitForRibbon(browser, MAIN);
  // Past the line's own icon.
  await browser.keys("Tab");
  await waitForFocus(browser, "Make Amarr a private destination");
  await browser.keys("Tab");
  await waitForFocus(browser, MAIN.link);
  await browser.keys("Enter");
  await waitForRibbon(browser, DOUBTFUL);
  assert.equal(await focused(browser), DOUBTFUL.link);
  await browser.keys("Tab");
  await waitForFocus(browser, "Close");
  await browser.keys(["Tab"]);
  await browser.keys(["Tab"]);
  await waitForFocus(browser, HOLE);
  await waitForPointed(browser, HOLE);
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await offCentre(browser, J214534)) < 2, {
    timeoutMsg: "Enter never centred the map on the system",
  });
  await browser.keys(["Shift", "Tab"]);
  await browser.keys(["Shift", "Tab"]);
  await waitForFocus(browser, "Close");
  await browser.keys("Enter");
  await waitForRibbon(browser, null);
  await waitForLineFocus(browser, AMARR);

  // The main route shows first again. In the box Esc ends the pick, and
  // focus stays.
  await browser.keys(" ");
  await waitForRibbon(browser, MAIN);
  await browser.keys("Escape");
  await waitForRibbon(browser, null);
  await waitForLineFocus(browser, AMARR);
  // So does pressing the line again.
  await browser.keys("Enter");
  await waitForRibbon(browser, MAIN);
  await browser.keys("Enter");
  await waitForRibbon(browser, null);
  // With nothing picked, Esc leaves the box and the side panel alone, and
  // focus on the line, which the next key then picks again.
  await browser.keys("Escape");
  await browser.keys("Enter");
  await waitForRibbon(browser, MAIN);
  assert.ok(await (await browser.$(BOX)).isDisplayed(), "Esc closed the box");
  await waitForPanel(browser, "System Jita");

  // It follows the start. A focused square stays focused while its system is
  // on the route, and then hands focus to the ribbon's ×.
  await focusOn(browser, await square(browser, 0));
  await invoke(browser, "select_system", { systemId: PERIMETER });
  await waitForRibbon(browser, {
    says: "Perimeter → Amarr: 12 jumps",
    link: "Show 3 jumps through a doubtful connection",
    systems: 13,
  });
  assert.equal(await focused(browser), "Jita (0.9), The Forge");
  await waitForRouteOnMap(browser, {
    rings: [PERIMETER, AMARR],
    pointed: [JITA],
    exits: { [PERIMETER]: "1 gate → Jita", [JITA]: "11 gates → Amarr" },
  });
  await invoke(browser, "select_system", { systemId: AMARR });
  await waitForRibbon(browser, { says: "Amarr: you are here", link: null, systems: 0 });
  await waitForFocus(browser, "Close");
  await app.shot("here");
  await invoke(browser, "select_system", { systemId: null });
  await waitForRibbon(browser, { says: `Amarr: ${SELECT}`, link: null, systems: 0 });

  // Once its destination is off the list the ribbon goes, and focus with it
  // to the box.
  await focusOn(browser, await browser.$(`${RIBBON} button.icon`));
  await invoke(browser, "remove_home", { systemId: AMARR });
  await waitForRibbon(browser, null);
  await waitForFocus(browser, "Destinations");

  // Nothing leads into J-space any more.
  await invoke(browser, "add_home", { systemId: J214534 });
  await invoke(browser, "mark_collapsed", { connection: connectionId(JITA, J214534) });
  await invoke(browser, "mark_collapsed", { connection: connectionId(J214534, AMARR) });
  await invoke(browser, "select_system", { systemId: JITA });
  await waitForDestinations(browser, null, "Jita, you are here", "Perimeter, 1 jump", "J214534, no route");
  await (await destinationLine(browser, J214534)).click();
  await waitForRibbon(browser, { says: "Jita → J214534: no route", link: null, systems: 0 });
  await app.shot("no-route");
});

appTest("a picked line that goes takes the ribbon with it, and focus to the next line", "route-ribbon-focus", async (app, browser) => {
  // With no home the list can become empty.
  await createMap(browser, "Focus");
  await pressesLikeMacWebKit(browser);
  for (const system of [AMARR, DODIXIE, HEK]) {
    await invoke(browser, "add_private_destination", { system });
  }
  await waitForDestinations(browser, SELECT, "Amarr", "Dodixie", "Hek");
  const pick = async (system, name) => {
    await (await destinationLine(browser, system)).click();
    await waitForRibbon(browser, { says: `${name}: ${SELECT}`, link: null, systems: 0 });
    await waitForLineFocus(browser, system);
  };

  // Esc in the search closes that, not the ribbon.
  await pick(DODIXIE, "Dodixie");
  await (await plus(browser)).click();
  const input = await search(browser);
  await input.waitForExist();
  await browser.waitUntil(() => input.isFocused(), { timeoutMsg: "the search never had focus" });
  await browser.keys("Escape");
  await input.waitForExist({ reverse: true });
  await waitForRibbon(browser, { says: `Dodixie: ${SELECT}`, link: null, systems: 0 });

  // By itself, while its line has focus.
  await (await destinationLine(browser, DODIXIE)).click();
  await waitForRibbon(browser, null);
  await pick(DODIXIE, "Dodixie");
  await invoke(browser, "remove_private_destination", { system: DODIXIE, offerUndo: false });
  await waitForDestinations(browser, SELECT, "Amarr", "Hek");
  await waitForRibbon(browser, null);
  await waitForLineFocus(browser, HEK);

  // With its icon, by mouse, which on a Mac puts focus nowhere.
  await pick(HEK, "Hek");
  await (await privateIcon(browser, HEK)).click();
  await waitForDestinations(browser, SELECT, "Amarr");
  await waitForRibbon(browser, null);
  await waitForFocus(browser, "Remove private destination Amarr");
  await pick(AMARR, "Amarr");
  await (await privateIcon(browser, AMARR)).click();
  await waitForDestinations(browser, SELECT);
  await waitForRibbon(browser, null);
  await waitForFocus(browser, "Destinations");
});

appTest("the ribbon has room beside the box or below it", "route-ribbon-room", async (app, browser) => {
  await restoringSettings(app, async () => {
    await setUp(browser);
    await (await destinationLine(browser, AMARR)).click();
    await waitForRibbon(browser, MAIN);
    // The undo toast would cover both in the smallest window. It runs out.
    await (await browser.$(".toast")).waitForExist({ reverse: true, timeout: 30000 });

    const found = [];
    for (const [percent, width, height] of [[100, 1200, 800], [100, 640, 480], [200, 1200, 800], [200, 640, 480]]) {
      for (const side of ["Left", "Right"]) {
        // Settings moves as the window does, and a press on it would miss.
        await resize(browser, 1200, 800);
        await setTextSize(browser, percent);
        await pickSetting(browser, "Side panel", side);
        await resize(browser, width, height);
        await browser.pause(1000);
        const name = `${percent}% ${width}x${height}, panel ${side}`;
        await app.shot(name.replace(/[ ,%]+/g, "-"));
        const all = [BOX, "aside", ".svelte-flow__controls", ".toolbar"];
        const [whole, scrolled, map, ...others] = await boxes(browser, RIBBON, ".corners", ".canvas", ...all);
        // Below the box it scrolls with it: what of it shows.
        const ribbon = { ...whole, bottom: Math.min(whole.bottom, scrolled.bottom) };
        if (ribbon.right > map.right || ribbon.bottom > map.bottom) found.push(`past the map: ${name}`);
        for (const [i, other] of others.entries()) {
          if (overlap(ribbon, other)) found.push(`over ${all[i]}: ${name}`);
        }
        for (const problem of await cutOff(browser)) found.push(`${name}: ${problem}`);
        for (const label of await outOfReach(browser, `${BOX} button, ${RIBBON} button`)) found.push(`${name}: “${label}” can't be pressed`);
        await browser.execute((box, ribbon) => {
          for (const s of [".corners", `${box} .body`, ribbon]) document.querySelector(s).scrollTop = 0;
        }, BOX, RIBBON);
      }
    }
    assert.deepEqual(found, []);
  });
});
