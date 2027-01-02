// #511: only a gated map's owner and managers rename it (ADR 0018). A member
// who is neither sees the name in the Map menu as text. The field comes and
// goes live, in the open menu, as the owner makes it a manager and removes
// it. What it was typing then is dropped, and focus moves to the menu's
// toggle.
//
// A is the map's owner, with ARR; B joins with BEE.

import { sharedTest } from "../lib/harness.js";
import { BEE, gatedMapWithArr, joinWith, logIn, setUpEve, switchOnGated } from "../lib/gated.js";
import {
  assert,
  closeCharacters,
  mapMenuToggle,
  openMapMenu,
  openMapName,
  openNetworkGroup,
  renameActiveMap,
  searchAndPick,
  switcher,
  waitForSwitcher,
  waitForSyncedCard,
  waitUntil,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;

/** What the open Map menu shows as the map's name: `{ field }` if it can be
 * edited, `{ text }` if not. Read in one go, as the menu redraws. */
function shownName(browser) {
  return browser.execute(() => {
    const panel = document.querySelector(".map-panel");
    const label = [...panel.querySelectorAll("label")].find((l) => l.textContent.trim() === "Map name");
    if (label) return { field: label.querySelector("input").value };
    const term = [...panel.querySelectorAll("dt")].find((t) => t.textContent.trim() === "Map name");
    return { text: term?.nextElementSibling.textContent };
  });
}

async function waitForName(browser, want) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await shownName(browser);
      return JSON.stringify(last) === JSON.stringify(want);
    },
    () => `the Map menu never showed ${JSON.stringify(want)}; last: ${JSON.stringify(last)}`,
    { timeout: 30000 },
  );
}

sharedTest("only the owner and managers rename a gated map, live", "gated-rename", async (a, b) => {
  const [ba, bb] = [a.browser, b.browser];
  await setUpEve(a);
  await joinWith(b, await gatedMapWithArr(a, "Night Ops"), "Night Ops");
  await logIn(b, BEE);
  await switchOnGated(b, BEE, "Night Ops");
  await closeCharacters(bb);
  await waitForSyncedCard(bb, JITA);

  // B, a plain member, sees the name as text; the owner's rename reaches it.
  await openMapMenu(bb);
  await waitForName(bb, { text: "Night Ops" });
  await b.shot("member");
  await renameActiveMap(ba, "Day Ops");
  await waitForName(bb, { text: "Day Ops" });

  // A makes B a manager: the open menu gets the field, and B renames.
  // Looked up afresh each time, as the menu redraws.
  const managers = async () => (await openNetworkGroup(ba, "Access")).$('section[aria-label="Managers"]');
  const make = await (await managers()).$(`button[aria-label="Make ${BEE.name} a manager"]`);
  await make.waitForDisplayed({ timeout: 30000, timeoutMsg: "B was never offered as a manager" });
  await make.click();
  await waitForName(bb, { field: "Day Ops" });
  await b.shot("manager");
  await renameActiveMap(bb, "Dusk Ops");
  await waitForSwitcher(ba, ["Dusk Ops"], "Dusk Ops");

  // A removes B as manager while B types a name: the text is back with the
  // name as it was, and focus is on the menu's toggle.
  await (await openMapName(bb)).click();
  await bb.keys(["End", " draft"]);
  await waitForName(bb, { field: "Dusk Ops draft" });
  const manager = await (await managers()).$("li.manager");
  await (await manager.$("button=Remove")).click();
  await waitForName(bb, { text: "Dusk Ops" });
  await waitUntil(
    bb,
    async () => bb.execute((el) => el === document.activeElement, await mapMenuToggle(bb)),
    () => "focus never moved to the Map menu's toggle",
  );
  await b.shot("removed");

  // The draft went nowhere: once a later edit of B's has reached A, the map
  // still has its name.
  await searchAndPick(bb, "Pin a system", "Amarr");
  await waitForSyncedCard(ba, AMARR);
  assert.deepEqual(await switcher(ba), { names: ["Dusk Ops"], picked: "Dusk Ops", active: "Dusk Ops" });
});
