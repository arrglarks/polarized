// #499: a system's panel lists its newest recent kills under the
// signatures. Each leads to its page on zKillboard, and what the list
// leaves out to the system's, in the system's browser and only by a click.

import { appTest } from "../lib/harness.js";
import { addHome, assert, card, createMap, panel, searchAndPick, waitForCard, waitForPanel } from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const [ASTRAHUS, TRACTOR_UNIT, TRITANIUM] = [35832, 33475, 34];

/** The open panel's "Recent kills" section: its heading, rows and link to the rest, or null. */
function killList(browser) {
  return browser.execute(() => {
    const section = document.querySelector('aside section[aria-label="Recent kills"]');
    if (section === null) return null;
    const text = (el) => el?.textContent.replace(/\s+/g, " ").trim() ?? null;
    return {
      heading: text(section.querySelector("h3")),
      rows: [...section.querySelectorAll("li")].map((row) => ({
        type: text(row.querySelector("button")),
        npc: text(row.querySelector(".npc")),
        isk: text(row.querySelector(".isk")),
        age: text(row.querySelector(".age")),
      })),
      more: text(section.querySelector(".more")),
      before: section.previousElementSibling?.getAttribute("aria-label") ?? null,
    };
  });
}

/** Waits until the list is headed `heading`, and gives it. */
async function waitForList(browser, heading) {
  let last;
  await browser.waitUntil(async () => (last = await killList(browser))?.heading === heading, {
    timeout: 30000,
    timeoutMsg: `no list headed "${heading}"`,
  });
  return last;
}

/** Waits until the app has had `urls` opened in the browser, and no more. */
async function waitForOpened(app, urls) {
  await app.browser.waitUntil(() => app.openedInBrowser().length >= urls.length, {
    timeoutMsg: `${urls.at(-1)} wasn't opened`,
  });
  assert.deepEqual(app.openedInBrowser(), urls);
}

appTest(
  "a system's panel lists its newest kills, which open on zKillboard",
  "kill-list",
  async (app, browser) => {
    await createMap(browser, "Kill list");
    await addHome(browser, "Jita", JITA);
    await (await card(browser, JITA)).click();
    await searchAndPick(browser, "Connect to a system", "Amarr", await panel(browser));
    await waitForCard(browser, AMARR);
    await (await card(browser, JITA)).click();
    await waitForPanel(browser, "System Jita");
    assert.equal(await killList(browser), null, "no kills, no section");

    // The oldest kill arrives last, two hours late.
    const [astrahus] = [
      app.zkillboard.publish({ system: JITA, minutesAgo: 20, shipType: ASTRAHUS, value: 5_200_000_000 }),
      app.zkillboard.publish({ system: JITA, minutesAgo: 30, shipType: TRACTOR_UNIT, npc: true, value: null }),
      app.zkillboard.publish({ system: JITA, minutesAgo: 40, shipType: TRITANIUM, value: 640_000 }),
      app.zkillboard.publish({ system: JITA, minutesAgo: 125, value: 12_000_000 }),
    ];
    const few = await waitForList(browser, "Recent kills 4 in 3 h, from zKillboard");
    assert.equal(few.before, "Signatures", "it is under the signatures");
    assert.equal(few.more, null, "all are listed");
    assert.deepEqual(
      few.rows.map(({ type, npc, isk }) => [type, npc, isk]),
      [
        ["Astrahus", null, "5.2B"],
        ["Mobile Tractor Unit", "NPC", ""],
        ["Unknown type", null, "640K"],
        ["Rifter", null, "12M"],
      ],
    );
    assert.match(few.rows[0].age, /^2[01] min$/);
    assert.match(few.rows[3].age, /^2 h [56] min$/);
    await app.shot("few");

    for (let minutesAgo = 1; minutesAgo <= 8; minutesAgo++) app.zkillboard.publish({ system: JITA, minutesAgo });
    const many = await waitForList(browser, "Recent kills 12 in 3 h, from zKillboard");
    assert.equal(many.rows.length, 10);
    assert.equal(many.rows[8].type, "Astrahus");
    assert.equal(many.rows[9].type, "Mobile Tractor Unit");
    assert.equal(many.more, "2 more on zKillboard");
    await app.shot("many");

    // A focused link that a newer kill pushes off the list hands focus on.
    await browser.execute(() => document.querySelector('section[aria-label="Recent kills"] li:last-child button').focus());
    app.zkillboard.publish({ system: JITA });
    await waitForList(browser, "Recent kills 13 in 3 h, from zKillboard");
    const focused = () => browser.execute(() => document.activeElement?.textContent.trim().replace(/\s+/g, " "));
    await browser.waitUntil(async () => (await focused()) === "Recent kills 13 in 3 h, from zKillboard", {
      timeoutMsg: "the heading never got focus",
    });

    assert.deepEqual(app.openedInBrowser(), [], "nothing opens without a click");
    const list = await panel(browser).$('section[aria-label="Recent kills"]');
    await (await list.$("button=Astrahus")).click();
    const kill = `https://zkillboard.com/kill/${astrahus}/`;
    await waitForOpened(app, [kill]);
    await (await list.$("button=3 more on zKillboard")).click();
    await waitForOpened(app, [kill, `https://zkillboard.com/system/${JITA}/`]);

    // The panel covers part of Amarr's card.
    await (await (await panel(browser)).$('button[aria-label="Close"]')).click();
    await waitForPanel(browser, null);
    await (await card(browser, AMARR)).click();
    await waitForPanel(browser, "System Amarr");
    assert.equal(await killList(browser), null, "Amarr had none");
  },
  { kills: true },
);
