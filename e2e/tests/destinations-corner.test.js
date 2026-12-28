// #618: the Destinations box folds to one line by its heading, comes back
// after a restart as it was left, and shares the map's corners: nothing there
// is over anything else, and all of it stays in reach. With notifications top
// left it is bottom left (#635).

import { appTest } from "../lib/harness.js";
import { raiseAll, unfoldDeadEnds } from "../lib/corners.js";
import {
  BOX,
  destinationsButton,
  FOLD,
  plus,
  preferenceLink,
  RIBBON,
  search,
  showMany,
  waitForFolded,
} from "../lib/destinations.js";
import { waitForWritten } from "../lib/storage.js";
import {
  addHome,
  assert,
  boxes,
  card,
  createMap,
  cutOff,
  focusOn,
  holdToast,
  invoke,
  outOfReach,
  panel,
  pickSetting,
  pressesLikeMacWebKit,
  resize,
  restoringSettings,
  searchAndPick,
  setTextSize,
  waitForCard,
  waitForFocus,
} from "../lib/ui.js";

const JITA = 30000142;
const J214534 = 31000100;
const CORNERS = ["Top left", "Top right", "Bottom left", "Bottom right"];

appTest("the box folds by its heading, and comes back as it was left", "destinations-fold", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Folding");
    await addHome(browser, "Jita", JITA);
    await waitForFolded(browser, false);
    const height = async () => {
      const [box] = await boxes(browser, BOX);
      return box.bottom - box.top;
    };
    const unfolded = await height();

    // A press on the Mac doesn't focus a button, and what had focus goes.
    await pressesLikeMacWebKit(browser);
    await focusOn(browser, await preferenceLink(browser));
    await (await browser.$(FOLD)).click();
    await waitForFolded(browser, true);
    await waitForFocus(browser, "Destinations");
    const folded = await height();
    assert.ok(folded < 40 && folded < unfolded, `folded it is ${folded} px high, and ${unfolded} unfolded`);
    await app.shot("folded");

    // By keyboard, with focus staying on the heading.
    await browser.keys("Enter");
    await waitForFolded(browser, false);
    await waitForWritten(browser, { destinationsFolded: "false" });
    await browser.keys(" ");
    await waitForFolded(browser, true);
    await waitForFocus(browser, "Destinations");

    await waitForWritten(browser, { destinationsFolded: "true" });
    browser = await app.restart();
    await waitForFolded(browser, true);

    await (await destinationsButton(browser)).click();
    await (await browser.$(BOX)).waitForExist({ reverse: true });
    await waitForWritten(browser, { destinationsOpen: "false", destinationsFolded: "true" });
    browser = await app.restart();
    await browser.waitUntil(async () => (await (await destinationsButton(browser)).getText()) === "Destinations", {
      timeoutMsg: "the box wasn't closed after a restart",
    });
    // The box would come with the destinations, which the panel shows too.
    await waitForCard(browser, JITA);
    await (await card(browser, JITA)).click();
    await invoke(browser, "add_private_destination", { system: JITA });
    await (await (await panel(browser)).$("button=Remove destination")).waitForExist();
    assert.ok(!(await (await browser.$(BOX)).isExisting()), "the box opened by itself");

    // Folded as it was, for it is kept apart from being closed.
    await (await destinationsButton(browser)).click();
    await waitForFolded(browser, true);
    await (await browser.$(FOLD)).click();
    await waitForFolded(browser, false);
  });
});

/**
 * What is wrong in the corners of the map area: two things over each other,
 * a control that a press in its middle doesn't reach once it is scrolled
 * to, and a list whose last line can't be scrolled to.
 */
async function clashes(browser) {
  const over = await browser.execute((box, ribbon) => {
    const problems = [];
    /** Where any of `el` shows, in px: what scrolls around it cuts it off. */
    const shown = (el) => {
      let { left, right, top, bottom } = el.getBoundingClientRect();
      for (let up = el.parentElement; up; up = up.parentElement) {
        if (getComputedStyle(up).overflowY === "visible") continue;
        const r = up.getBoundingClientRect();
        [left, right] = [Math.max(left, r.left), Math.min(right, r.right)];
        [top, bottom] = [Math.max(top, r.top), Math.min(bottom, r.bottom)];
      }
      return { left, right, top, bottom };
    };
    const things = {
      box,
      ribbon,
      prompt: "section.prompt",
      notice: ".notices li",
      toast: ".toast",
      folds: ".folds button",
      controls: ".svelte-flow__controls",
      panel: "aside",
      toolbar: ".toolbar",
    };
    const all = Object.entries(things).flatMap(([name, selector]) =>
      [...document.querySelectorAll(selector)].map((el) => ({ name, ...shown(el) })),
    );
    // Within half a px, for rounding.
    const over = (a, b) =>
      Math.min(a.right, b.right) - Math.max(a.left, b.left) > 0.5 &&
      Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 0.5;
    for (const [i, a] of all.entries()) {
      for (const b of all.slice(i + 1)) if (over(a, b)) problems.push(`the ${a.name} is over the ${b.name}`);
    }
    return problems;
  }, BOX, RIBBON);
  const controls = [".prompt", ".notices", ".toast", ".folds", BOX, RIBBON, ".svelte-flow__controls"];
  const covered = await outOfReach(browser, controls.map((within) => `${within} button`).join(", "));
  const last = await outOfReach(browser, `${BOX} li:last-child .name`);
  await browser.execute((scrolled) => {
    for (const el of document.querySelectorAll(scrolled)) el.scrollTop = 0;
  }, `.corners, .stack, ${BOX} .body, ${RIBBON}`);
  return [
    ...over,
    ...covered.map((label) => `“${label}” can't be pressed`),
    ...last.map(() => "the last line can't be scrolled to"),
  ];
}

/** Runs the check with the box open with a long list, then with a long route
 * too, folded and closed, in windows of `sizes`, for each side of the panel and corner in `corners`. */
async function checkCorners(app, browser, { sizes, corners = CORNERS, percent = 100 }) {
  await createMap(browser, "Corners");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
  await waitForCard(browser, J214534);
  await raiseAll(browser, JITA);
  await unfoldDeadEnds(browser, JITA, J214534);
  await setTextSize(browser, percent);

  const found = [];
  for (const side of ["Right", "Left"]) {
    for (const corner of corners) {
      await resize(browser, 1200, 860);
      await pickSetting(browser, "Side panel", side);
      await pickSetting(browser, "Notifications", corner);
      await holdToast(browser);
      for (const [width, height] of sizes) {
        await resize(browser, width, height);
        for (const box of ["open", "with route", "folded", "closed"]) {
          if (box === "open") await showMany(browser, 40);
          else if (box === "with route") await showMany(browser, 40, 45);
          else if (box === "folded") {
            // The route goes with the list, though it is still picked.
            await browser.execute((fold) => document.querySelector(fold).click(), FOLD);
            await waitForFolded(browser, true);
            await (await browser.$(RIBBON)).waitForExist({ reverse: true });
          } else if (box === "closed") {
            await (await destinationsButton(browser)).click();
            await (await browser.$(BOX)).waitForExist({ reverse: true });
          }
          await holdToast(browser);
          await browser.pause(150);
          const name = `${width}x${height}, ${corner}, panel ${side}, box ${box}`;
          await app.shot(name.replace(/[ ,]+/g, "-"));
          for (const problem of [...(await clashes(browser)), ...(await cutOff(browser))]) {
            found.push(`${name}: ${problem}`);
          }
        }
        await (await destinationsButton(browser)).click();
        await waitForFolded(browser, true);
        await browser.execute((fold) => document.querySelector(fold).click(), FOLD);
        await waitForFolded(browser, false);
        await (await browser.$(RIBBON)).waitForExist();
      }
    }
  }
  assert.deepEqual(found, []);
}

appTest("nothing in the map's corners is over the box", "destinations-corners", async (app, browser) => {
  await restoringSettings(app, async () => {
    await checkCorners(app, browser, { sizes: [[1200, 800], [640, 480]] });
  });
});

appTest("at 200% in the smallest window, nothing in the map's corners is out of reach", "destinations-200", async (app, browser) => {
  await restoringSettings(app, async () => {
    await checkCorners(app, browser, { sizes: [[640, 480]], percent: 200 });
  });
});

appTest("at the bottom of the map, the box's search has its hits in reach", "destinations-bottom-search", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Bottom");
    await addHome(browser, "Jita", JITA);
    const hits = `${BOX} [role="option"]`;
    for (const [width, height, lines] of [[1200, 800, 1], [1200, 800, 40], [640, 480, 1], [640, 480, 40]]) {
      const name = `${width}x${height}, ${lines} lines`;
      await resize(browser, 1200, 860);
      await pickSetting(browser, "Notifications", "Top left");
      await resize(browser, width, height);
      await showMany(browser, lines);
      await (await plus(browser)).click();
      await (await search(browser)).setValue("j");
      await (await browser.$(hits)).waitForDisplayed();
      await app.shot(name.replace(/[ ,]+/g, "-"));
      const [list, field, corners] = await boxes(browser, `${BOX} [role="listbox"]`, `${BOX} input`, ".corners");
      assert.ok(list.top >= corners.top && list.bottom <= corners.bottom, `the hits are past the map: ${name}`);
      assert.ok(list.bottom <= field.top || list.top >= field.bottom, `the hits are over the field: ${name}`);
      assert.deepEqual(await outOfReach(browser, hits), [], name);
      await browser.keys(["Escape"]);
      await browser.keys(["Escape"]);
      await (await plus(browser)).click();
      await (await search(browser)).waitForExist({ reverse: true });
    }
  });
});
