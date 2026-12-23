// #447: how the main view is arranged. The Settings panel offers the side
// panel's side, the notifications' corner and the tree's direction. Each
// applies at once, is kept across restarts and never changes another.

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, paste, SMALLER_SCAN } from "../lib/scans.js";
import {
  addHome,
  assert,
  boxes,
  card,
  createMap,
  cutOff,
  fitView,
  gear,
  openSettings,
  overlap,
  panel,
  pickSetting,
  resetPanelWidth,
  restoringSettings,
  searchAndPick,
  setTextSize,
  signatureRow,
  switchTo,
  viewport,
  waitForCard,
  waitForGhosts,
  waitForNotice,
  waitForPanel,
  waitForSwitcher,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const DODIXIE = 30002659;
const J214534 = 31000100;

const EDGE = "[role='separator'][aria-label='Resize panel']";
const CORNERS = ["Top left", "Top right", "Bottom left", "Bottom right"];

/** What each setting reads in the open Settings panel. */
function picked(browser) {
  return browser.execute(() =>
    Object.fromEntries(
      [...document.querySelectorAll(".settings-panel [role=radiogroup]")].map((group) => [
        group.getAttribute("aria-label"),
        group.querySelector("[aria-checked=true]").textContent.trim(),
      ]),
    ),
  );
}

/** Where a card is on screen, in px. */
async function onScreen(browser, systemId) {
  const [box] = await boxes(browser, `.svelte-flow__node[data-id="${systemId}"]`);
  return box;
}

function assertStayed(now, before, when) {
  const off = Math.hypot(now.left - before.left, now.top - before.top);
  assert.ok(off < 0.6, `the card moved ${off.toFixed(1)} px ${when}`);
}

/** Pushes an event to the UI as Rust does. */
function push(browser, event, payload) {
  return browser.execute(
    (event, payload) => window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event, payload }),
    event,
    payload,
  );
}

appTest("each setting is picked by keyboard, and kept", "arrangement", async (app, browser) => {
  await restoringSettings(app, async () => {
    let settings = await openSettings(browser);
    const defaults = {
      "Side panel": "Right",
      Notifications: "Bottom right",
      "Tree direction": "Left to right",
    };
    assert.deepEqual(await picked(browser), defaults);
    await app.shot("defaults");

    // Tab goes through the options, and Enter or Space picks one.
    const larger = await settings.$("button[aria-label='Increase text size']");
    await browser.execute((el) => el.focus(), larger);
    await browser.keys("Tab");
    await browser.keys("Enter");
    assert.deepEqual(await picked(browser), { ...defaults, "Side panel": "Left" });
    for (let i = 0; i < 2; i++) await browser.keys("Tab");
    await browser.keys(" ");
    assert.deepEqual(await picked(browser), {
      ...defaults,
      "Side panel": "Left",
      Notifications: "Top left",
    });
    for (let i = 0; i < 5; i++) await browser.keys("Tab");
    await browser.keys("Enter");
    const all = {
      "Side panel": "Left",
      Notifications: "Top left",
      "Tree direction": "Top to bottom",
    };
    assert.deepEqual(await picked(browser), all);
    await browser.keys("Escape");
    await settings.waitForExist({ reverse: true });
    assert.ok(await (await gear(browser)).isFocused(), "Esc gave focus back to the gear");

    // The webview writes it down within a second.
    await browser.pause(1500);
    browser = await app.restart();
    settings = await openSettings(browser);
    assert.deepEqual(await picked(browser), all, "kept across a restart");

    await browser.execute(() => {
      localStorage.setItem("polarized.panelSide", "middle");
      localStorage.setItem("polarized.notificationCorner", "");
      localStorage.removeItem("polarized.treeDirection");
    });
    await browser.pause(1500);
    browser = await app.restart();
    await openSettings(browser);
    assert.deepEqual(await picked(browser), defaults, "what isn't an option gives the default");
  });
});

appTest("cards stay put as a panel on either side comes, goes and resizes", "panel-side", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "First");
    await addHome(browser, "Jita", JITA);
    await searchAndPick(browser, "Pin a system", "Amarr");
    await waitForCard(browser, AMARR);
    await fitView(browser);
    const home = await onScreen(browser, JITA);
    const stays = async (when) => assertStayed(await onScreen(browser, JITA), home, when);

    for (const side of ["Left", "Right"]) {
      await pickSetting(browser, "Side panel", side);
      await stays(`with the panel set to ${side}`);
      await (await card(browser, JITA)).click();
      await waitForPanel(browser, "System Jita");
      await stays(`opening it on the ${side}`);
      const [aside, map] = await boxes(browser, "aside", ".map-view");
      if (side === "Left") assert.equal(aside.left, map.left);
      else assert.equal(aside.right, map.right);
      await app.shot(`open-${side}`);

      // By pointer: the inner edge follows it.
      const width = async () => {
        const [a] = await boxes(browser, "aside");
        return a.right - a.left;
      };
      const before = await width();
      const outwards = side === "Left" ? 1 : -1;
      await (await browser.$(EDGE)).dragAndDrop({ x: 60 * outwards, y: 0 });
      assert.ok(Math.abs((await width()) - before - 60) <= 8, `dragged ${before} -> ${await width()}`);
      await stays(`dragging its edge on the ${side}`);

      // By keyboard: the arrow towards the map widens it.
      const dragged = await width();
      await browser.execute((edge) => document.querySelector(edge).focus(), EDGE);
      const [towards, away] = side === "Left" ? ["ArrowRight", "ArrowLeft"] : ["ArrowLeft", "ArrowRight"];
      await browser.keys(towards);
      assert.equal(await width(), dragged + 16);
      await stays(`widening it by keyboard on the ${side}`);
      await browser.keys(away);
      await browser.keys(away);
      assert.equal(await width(), dragged - 16);
      await stays(`narrowing it by keyboard on the ${side}`);

      // The other side, and back, with the panel open.
      await pickSetting(browser, "Side panel", side === "Left" ? "Right" : "Left");
      await stays("changing side");
      assert.equal(await width(), dragged - 16, "one width for both sides");
      await pickSetting(browser, "Side panel", side);
      await stays("changing side back");

      await (await browser.$("aside button[aria-label=Close]")).click();
      await waitForPanel(browser, null);
      await stays(`closing it on the ${side}`);
      await (await card(browser, JITA)).click();
      await waitForPanel(browser, "System Jita");
      await resetPanelWidth(browser);
      await (await browser.$("aside button[aria-label=Close]")).click();
      await waitForPanel(browser, null);
    }

    // Switching maps with a panel on the left, and back, several times.
    await pickSetting(browser, "Side panel", "Left");
    await (await card(browser, JITA)).click();
    await waitForPanel(browser, "System Jita");
    const pan = await viewport(browser);
    await createMap(browser, "Second");
    await waitForSwitcher(browser, ["First", "Second"], "Second");
    // Not on "First": waiting for its card must not find one on its way out,
    // which goes stale (#469).
    await addHome(browser, "Dodixie", DODIXIE);
    for (let i = 0; i < 2; i++) {
      await switchTo(browser, "First");
      await waitForCard(browser, JITA);
      await browser.pause(300);
      await waitForPanel(browser, "System Jita");
      await stays("switching maps and back, with the panel open");
      assert.deepEqual(await viewport(browser), pan);
      await switchTo(browser, "Second");
      await waitForCard(browser, DODIXIE);
    }
  });
});

// A jump or a peer's edit can open or close the panel at any moment.
appTest("a left panel that opens or closes during a pan doesn't move the cards", "panel-pan", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Panning");
    await addHome(browser, "Jita", JITA);
    await pickSetting(browser, "Side panel", "Left");
    const { map } = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
    const drag = async (...actions) => {
      for (const action of actions) await action.perform(true);
      await browser.pause(300);
    };
    const move = (x, y) => browser.action("pointer").move({ x, y, origin: "viewport", duration: 0 });

    await drag(move(900, 650).down(), move(880, 650), move(870, 650));
    let at = await onScreen(browser, JITA);
    // The selection follows a jump, and then what it selected goes.
    for (const [selected, label] of [[JITA, "System Jita"], [null, null]]) {
      await push(browser, "active-map-view", { map: { ...map, selected } });
      await waitForPanel(browser, label);
      assertStayed(await onScreen(browser, JITA), at, `as the panel ${label ? "opened" : "closed"}`);
      await drag(move(label ? 860 : 850, 650));
      const next = await onScreen(browser, JITA);
      assertStayed(next, { left: at.left - 10, top: at.top }, "but 10 px left, with the pointer");
      at = next;
    }
    await browser.action("pointer").up().perform();
  });
});

appTest("a left panel narrowed by a smaller window doesn't move the cards", "panel-clamped", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Clamped");
    await addHome(browser, "Jita", JITA);
    await pickSetting(browser, "Side panel", "Left");
    await (await card(browser, JITA)).click();
    await waitForPanel(browser, "System Jita");
    await (await browser.$(EDGE)).dragAndDrop({ x: 250, y: 0 });
    await browser.pause(300);
    const before = await onScreen(browser, JITA);
    await browser.setWindowSize(700, 800);
    await browser.waitUntil(async () => (await boxes(browser, "aside"))[0].right === 460, {
      timeoutMsg: "the panel never left the map its 240 px",
    });
    assertStayed(await onScreen(browser, JITA), before, "as the window narrowed the panel");
    await browser.setWindowSize(1200, 800);
    await browser.pause(300);
    await resetPanelWidth(browser);
  });
});

/** Raises a prompt, a notice and the undo toast in a map with Jita open. */
async function raiseAll(browser) {
  await paste(browser, FULL_SCAN);
  await (await browser.$("section.prompt")).waitForDisplayed();
  await waitForGhosts(browser, [`${JITA}/ABC-123`]);
  await (await (await signatureRow(browser, "DEF-456")).$("button[aria-label='Remove DEF-456']")).click();
  await waitForText(browser, await browser.$(".toast"), /Deleted signature DEF-456/);
  await push(browser, "notice", { kind: "BackgroundFailure", message: "A stand-in problem" });
  await waitForNotice(browser, "A stand-in problem");
}

/** The active map's view, with Amarr as an EVE-Scout hub whose dead end is
 * J214534: the feed can't be reached in e2e. */
async function withDeadEnds(browser, hub, deadEnd) {
  const { map } = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
  return { map: { ...map, dead_ends: [{ hub, systems: [deadEnd], hs: 0, ls: 0, ns: 0, wh: 1 }] } };
}

appTest("prompts, notices and the toast stack in each corner, clear of the rest", "corners", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Corners");
    await addHome(browser, "Jita", JITA);
    await (await card(browser, JITA)).click();
    await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
    await waitForCard(browser, J214534);
    await raiseAll(browser);
    // Held, so it doesn't run out.
    await browser.execute(() => document.querySelector(".toast button").focus());

    await push(browser, "active-map-view", await withDeadEnds(browser, JITA, J214534));
    const group = await browser.$(".svelte-flow__node-deadEnds");
    await group.waitForDisplayed();
    await browser.execute((el) => el.dispatchEvent(new MouseEvent("click", { bubbles: true })), group);
    await (await browser.$(".folds button")).waitForDisplayed();
    await browser.execute(() => document.querySelector(".toast button").focus());

    for (const side of ["Right", "Left"]) {
      for (const corner of CORNERS) {
        await pickSetting(browser, "Side panel", side);
        await pickSetting(browser, "Notifications", corner);
        await browser.execute(() => document.querySelector(".toast button").focus());
        await browser.pause(150);
        const name = `${corner} with the panel ${side}`;
        const [prompt, notice, toast, aside, controls, folds, map] = await boxes(
          browser,
          "section.prompt",
          ".notices li:last-child",
          ".toast",
          "aside",
          ".svelte-flow__controls",
          ".folds button",
          ".canvas",
        );
        await app.shot(`${corner}-${side}`.replace(" ", "-"));
        const order = corner.startsWith("Top") ? [toast, notice, prompt] : [prompt, notice, toast];
        assert.ok(order[0].bottom <= order[1].top && order[1].bottom <= order[2].top, `order: ${name}`);
        const all = { prompt, notice, toast, panel: aside, controls, folds };
        const names = Object.keys(all);
        for (const [i, a] of names.entries()) {
          for (const b of names.slice(i + 1)) {
            assert.ok(!overlap(all[a], all[b]), `the ${a} is over the ${b}: ${name}`);
          }
        }
        // All against the corner's side, the toast nearest the corner.
        for (const box of [prompt, notice, toast]) {
          if (corner.endsWith("left")) assert.ok(box.left - map.left < 20, `left: ${name}`);
          else assert.ok(map.right - box.right < 20, `right: ${name}`);
        }
        if (corner.startsWith("Top")) assert.ok(toast.top - map.top < 20, `top: ${name}`);
        else assert.ok(map.bottom - toast.bottom < 20, `bottom: ${name}`);
        assert.equal(controls.left > (map.left + map.right) / 2, corner === "Bottom left", `controls: ${name}`);
        assert.equal(folds.left < (map.left + map.right) / 2, corner === "Top right", `fold buttons: ${name}`);
      }
    }

    // With the width for a toast beside the fold button, but not for a
    // whole notice, the toast alone still has the corner.
    await pickSetting(browser, "Side panel", "Right");
    await pickSetting(browser, "Notifications", "Top right");
    for (const dismiss of [".notices button", ".prompt .dismiss"]) {
      while (await (await browser.$(dismiss)).isExisting()) {
        await browser.execute((s) => document.querySelector(s)?.click(), dismiss);
        await browser.pause(200);
      }
    }
    // Rust's push after that has no dead ends.
    await push(browser, "active-map-view", await withDeadEnds(browser, JITA, J214534));
    await (await browser.$(".folds button")).waitForDisplayed();
    await browser.execute(() => document.querySelector(".toast button").focus());
    await browser.setWindowSize(960, 800);
    await browser.waitUntil(async () => (await browser.execute(() => innerWidth)) === 960);
    await browser.pause(150);
    await app.shot("toast-alone");
    const [toast, folds, map] = await boxes(browser, ".toast", ".folds button", ".canvas");
    assert.ok(!overlap(toast, folds), "the toast is over the fold button");
    assert.ok(toast.top - map.top < 20 && map.right - toast.right < 20, "the toast left its corner");
  });
});

appTest("with no map, notices are in the chosen corner of the window", "corners-no-map", async (app, browser) => {
  await restoringSettings(app, async () => {
    await push(browser, "notice", { kind: "BackgroundFailure", message: "A stand-in problem" });
    await waitForNotice(browser, "A stand-in problem");
    for (const corner of CORNERS) {
      await pickSetting(browser, "Notifications", corner);
      const [notice, bar, page] = await boxes(browser, ".notices li", "header", "html");
      await app.shot(corner.replace(" ", "-"));
      if (corner.startsWith("Top")) {
        assert.ok(notice.top >= bar.bottom && notice.top - bar.bottom < 20, `${corner}: below the bar`);
      } else assert.ok(page.bottom - notice.bottom < 20, corner);
      if (corner.endsWith("left")) assert.ok(notice.left < 20, corner);
      else assert.ok(page.right - notice.right < 20, corner);
    }
  });
});

appTest("changing the tree direction fits each map once", "tree-direction", async (app, browser) => {
  await restoringSettings(app, async () => {
    const zoomOut = async () => {
      await (await browser.$(".svelte-flow__controls-zoomout")).click();
      await browser.pause(300);
    };
    /** Whether the whole map is fitted: fitting it changes nothing. */
    const assertFitted = async (when) => {
      await browser.pause(300);
      const before = await viewport(browser);
      await fitView(browser);
      assert.deepEqual(await viewport(browser), before, `not fitted ${when}`);
    };
    await createMap(browser, "First");
    await addHome(browser, "Jita", JITA);
    await (await card(browser, JITA)).click();
    await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
    await waitForCard(browser, J214534);
    await zoomOut();
    await createMap(browser, "Second");
    await waitForSwitcher(browser, ["First", "Second"], "Second");
    await addHome(browser, "Amarr", AMARR);
    await searchAndPick(browser, "Pin a system", "Jita");
    await waitForCard(browser, JITA);
    await zoomOut();

    await pickSetting(browser, "Tree direction", "Top to bottom");
    await assertFitted("after the change");
    const [amarr, pinned] = [await onScreen(browser, AMARR), await onScreen(browser, JITA)];
    assert.ok(pinned.left > amarr.right, "the pinned system is right of the chain");
    await app.shot("second");
    await zoomOut();
    const mine = await viewport(browser);
    await pickSetting(browser, "Side panel", "Left");
    await pickSetting(browser, "Notifications", "Top left");
    assert.deepEqual(await viewport(browser), mine, "the other settings don't refit");

    await switchTo(browser, "First");
    await waitForCard(browser, J214534);
    await assertFitted("when next opened");
    const [home, next] = [await onScreen(browser, JITA), await onScreen(browser, J214534)];
    assert.ok(next.top > home.bottom && Math.abs(next.left - home.left) < 1, "the chain runs down");
    const [line] = await boxes(browser, ".svelte-flow__edge path");
    assert.ok(line.top >= home.bottom - 2 && line.bottom <= next.top + 2, "the line joins bottom and top");
    await app.shot("first");
    await zoomOut();
    const kept = await viewport(browser);

    // Once: after that each map keeps the user's view.
    await switchTo(browser, "Second");
    await waitForCard(browser, AMARR);
    await browser.pause(300);
    assert.deepEqual(await viewport(browser), mine);
    await switchTo(browser, "First");
    await waitForCard(browser, J214534);
    await browser.pause(300);
    assert.deepEqual(await viewport(browser), kept);

    await pickSetting(browser, "Tree direction", "Left to right");
    await assertFitted("after changing back");
    assert.ok((await onScreen(browser, J214534)).left > (await onScreen(browser, JITA)).right);
  });
});

appTest("top to bottom, no card overlaps another and no label a card", "tree-labels", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Everything");
    await addHome(browser, "Jita", JITA);
    await (await card(browser, JITA)).click();
    await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
    await waitForCard(browser, J214534);
    await paste(browser, SMALLER_SCAN);
    await waitForGhosts(browser, [`${JITA}/ABC-123`]);
    await (await browser.$("aside button[aria-label=Close]")).click();
    await pickSetting(browser, "Tree direction", "Top to bottom");

    // A map with everything in it, made from this one's parts. Every line
    // has the longest label there is.
    const { map } = await browser.execute(() => window.__TAURI_INTERNALS__.invoke("get_active_map_view"));
    const longest = {
      size: "XL",
      warning: true,
      estimate: { eol4h_at: 0, eol1h_at: 0, expires_at: Date.now() + 59 * 60 * 1000 },
      reported: { ...map.connections[0].reported, mass: { mass: "Reduced", at: 0 } },
    };
    const system = (id, extra = {}) => ({
      ...map.systems[0], id, name: `S${id}`, home: false, pinned: false, hub: false, signatures: [], ...extra,
    });
    const link = (a, b) => ({ ...map.connections[0], ...longest, id: `${a}:${b}`, a, b });
    const unknown = (system, sig_id) => ({
      ...map.unknowns[0], ...longest, system, sig_id, expires_at: longest.estimate.expires_at,
    });
    const range = (from, n) => [...Array(n).keys()].map((i) => from + i);
    const fan = range(100, 8);
    const pins = range(300, 8);
    const everything = {
      ...map,
      homes: [1, 2],
      selected: null,
      systems: [
        system(1, { home: true }),
        system(2, { home: true }),
        ...[10, 11, 12, 13, 20, 21].map((id) => system(id)),
        system(15, { hub: true }),
        ...fan.map((id) => system(id)),
        ...[200, 201, 202].map((id) => system(id, { pinned: true })),
        ...pins.map((id) => system(id, { pinned: true })),
        ...[400, 401].map((id) => system(id)),
      ],
      connections: [
        ...[[1, 10], [1, 11], [1, 15], [10, 12], [11, 13], [2, 20], [2, 21]],
        // Loops, a line past a row, and lines between the chains.
        ...[[10, 11], [1, 13], [12, 13], [11, 20], [1, 2]],
        ...fan.map((id) => [15, id]),
        ...[[15, 400], [15, 401]],
        ...[[200, 201], [200, 202]],
      ].map(([a, b]) => link(a, b)),
      unknowns: [unknown(2, "AAA-111"), unknown(12, "BBB-222"), unknown(12, "CCC-333")],
      dead_ends: [{ hub: 15, systems: [400, 401], hs: 0, ls: 0, ns: 0, wh: 2 }],
    };
    await push(browser, "active-map-view", { map: everything });
    await waitForCard(browser, 200);
    await fitView(browser);
    const { cards, labels } = await browser.execute(() => {
      const zoom = new DOMMatrix(getComputedStyle(document.querySelector(".svelte-flow__viewport")).transform).a;
      const all = (selector) =>
        [...document.querySelectorAll(selector)].map((el) => {
          const r = el.getBoundingClientRect();
          const what = el.dataset.id ?? el.textContent.trim();
          return { what, left: r.left, right: r.right, top: r.top, bottom: r.bottom, wide: r.width / zoom, high: r.height / zoom };
        });
      return { cards: all(".svelte-flow__node"), labels: all(".svelte-flow__edge-label") };
    });
    await app.shot("everything");
    assert.equal(cards.length, everything.systems.length - 2 + 1 + 3);
    assert.equal(labels.length, everything.connections.length - 2 + 3);
    const found = [];
    for (const [i, a] of [...labels, ...cards].entries()) {
      for (const b of [...labels, ...cards].slice(i + 1)) {
        if (overlap(a, b)) found.push(`${a.what} over ${b.what}`);
      }
    }
    assert.deepEqual(found, []);
    // The room the layout gives a label (`LABEL_BOX`).
    const [wide, high] = [Math.max(...labels.map((l) => l.wide)), Math.max(...labels.map((l) => l.high))];
    assert.ok(wide <= 180 && high <= 16, `a label is ${wide} × ${high}`);
  });
});

appTest("at 200% in the smallest window, every arrangement is in reach", "arrangement-200", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "Small");
    await addHome(browser, "Jita", JITA);
    await (await card(browser, JITA)).click();
    await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
    await waitForCard(browser, J214534);
    await raiseAll(browser);
    await push(browser, "active-map-view", await withDeadEnds(browser, JITA, J214534));
    const group = await browser.$(".svelte-flow__node-deadEnds");
    await group.waitForDisplayed();
    await browser.execute((el) => el.dispatchEvent(new MouseEvent("click", { bubbles: true })), group);
    await (await browser.$(".folds button")).waitForDisplayed();
    await browser.execute(() => document.querySelector(".toast button").focus());
    await setTextSize(browser, 200);
    const resize = async (width, height) => {
      await browser.setWindowSize(width, height);
      await browser.waitUntil(
        async () => (await browser.execute(() => `${innerWidth}x${innerHeight}`)) === `${width}x${height}`,
        { timeoutMsg: `the window never was ${width}x${height}` },
      );
    };

    const found = [];
    for (const direction of ["Top to bottom", "Left to right"]) {
      for (const side of ["Left", "Right"]) {
        for (const corner of CORNERS) {
          await resize(1200, 860);
          await pickSetting(browser, "Tree direction", direction);
          await pickSetting(browser, "Side panel", side);
          await pickSetting(browser, "Notifications", corner);
          await resize(640, 480);
          await browser.execute(() => document.querySelector(".toast button").focus());
          await browser.pause(150);
          const name = `${direction}, ${side}, ${corner}`;
          await app.shot(name.replace(/[ ,]+/g, "-"));
          for (const problem of await cutOff(browser)) found.push(`${name}: ${problem}`);
          // What a press in the middle of each control gets, once it is
          // scrolled to.
          const covered = await browser.execute(() =>
            [...document.querySelectorAll(
              ".canvas .prompt button, .canvas .notices button, .toast button, .folds button, .svelte-flow__controls button",
            )]
              .filter((button) => {
                button.scrollIntoView({ block: "nearest" });
                const r = button.getBoundingClientRect();
                const hit = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
                return !button.contains(hit);
              })
              .map((button) => button.getAttribute("aria-label") ?? button.textContent.trim()),
          );
          for (const label of covered) found.push(`${name}: “${label}” can't be pressed`);
        }
      }
    }
    await openSettings(browser);
    await app.shot("settings");
    for (const problem of await cutOff(browser)) found.push(`settings: ${problem}`);
    assert.deepEqual(found, []);
  });
});
