// #622: the map-wide icon on a line of the Destinations box puts the system
// on every member's list and takes it off, with an undo when the line goes
// with it. Only whoever may edit the map's homes has it: the other members
// of a gated map see a mark, which becomes the button live.

import { appTest, sharedTest } from "../lib/harness.js";
import {
  addWithPlus,
  mapWideIcon,
  mapWideIconSelector,
  mapWideMark,
  press,
  privateIcon,
  SELECT,
  waitForDestinations,
} from "../lib/destinations.js";
import {
  ARR,
  BEE,
  DWELLERS,
  closeCharacters,
  createGatedMap,
  joinWith,
  logIn,
  setUpEve,
  switchOnGated,
} from "../lib/gated.js";
import {
  addHome,
  assert,
  copyInvite,
  createMap,
  focusOn,
  invoke,
  openNetworkGroup,
  waitForFocus,
  waitForGone,
  waitForNotice,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
  waitForTor,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const DODIXIE = 30002659;
const MAP = "Kept destinations";

// 52, its map-wide part.
appTest("the map-wide icon makes a destination everyone's, and taking it off can be undone", "destinations-map-wide", async (app, browser) => {
  await createMap(browser, "Everyone's");
  await addHome(browser, "Jita", JITA);
  await addWithPlus(browser, "Amarr");
  await waitForDestinations(browser, SELECT, "Amarr", "Jita");
  assert.ok(!(await (await mapWideIcon(browser, JITA)).isExisting()), "a home can be made map-wide");

  await press(browser, await mapWideIcon(browser, AMARR));
  await waitForFocus(browser, "Remove map-wide destination Amarr");
  // Only for the picture, which is drawn some time after the page changes.
  await browser.pause(1000);
  await app.shot("both");

  // Off the private list, its line stays. A toast would have come before.
  await press(browser, await privateIcon(browser, AMARR));
  await waitForFocus(browser, "Make Amarr a private destination");
  assert.ok(!(await (await browser.$(".toast")).isExisting()), "an undo though the line stayed");

  await press(browser, await mapWideIcon(browser, AMARR));
  await waitForDestinations(browser, SELECT, "Jita");
  await waitForFocus(browser, "Make Jita a private destination");
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /^Removed map-wide destination Amarr/);
  await (await toast.$("button=Undo")).click();
  await waitForDestinations(browser, SELECT, "Amarr", "Jita");
  assert.equal(
    await (await mapWideIcon(browser, AMARR)).getAttribute("aria-label"),
    "Remove map-wide destination Amarr",
  );
});

appTest("a map-wide destination past the limit is refused with the reason", "destinations-map-wide-limit", async (app, browser) => {
  await createMap(browser, "Full");
  await addWithPlus(browser, "Amarr");
  // Tanoo and the 99 systems after it.
  for (let i = 1; i <= 100; i++) {
    await invoke(browser, "add_map_destination", { system: 30000000 + i });
  }
  await press(browser, await mapWideIcon(browser, AMARR));
  await waitForNotice(browser, "a map can have at most 100 map-wide destinations; remove one first");
});

// 54. A is the map's owner, with ARR; B joins with BEE.
sharedTest("a member's map-wide mark becomes a button as it is made a manager", "destinations-gated", async (a, b) => {
  const [ba, bb] = [a.browser, b.browser];
  await setUpEve(a);
  await createGatedMap(ba, MAP, [DWELLERS.name]);
  await waitForSwitcher(ba, [MAP], MAP);
  await logIn(a, ARR);
  await switchOnGated(a, ARR, MAP);
  await closeCharacters(ba);
  await waitForTor(ba);
  await addHome(ba, "Jita", JITA);
  await joinWith(b, await copyInvite(a), MAP);
  await logIn(b, BEE);
  await switchOnGated(b, BEE, MAP);
  await closeCharacters(bb);
  await waitForSyncedCard(bb, JITA);

  // One of A's and one of B's own: only A's has a mark, and neither a button.
  await invoke(ba, "add_map_destination", { system: AMARR });
  const mark = await mapWideMark(bb, AMARR);
  await mark.waitForDisplayed({ timeout: 30000, timeoutMsg: "B never got A's destination" });
  await addWithPlus(bb, "Dodixie");
  await (await privateIcon(bb, DODIXIE)).waitForDisplayed();
  assert.ok(!(await (await mapWideMark(bb, DODIXIE)).isExisting()), "B's own has a mark");
  for (const system of [AMARR, DODIXIE]) {
    assert.ok(!(await (await mapWideIcon(bb, system)).isExisting()), `a button for ${system}`);
  }
  await b.shot("member");

  // A makes B a manager, and B takes A's off and makes its own map-wide.
  // Looked up afresh each time, as the menu redraws.
  const managers = async () => (await openNetworkGroup(ba, "Access")).$('section[aria-label="Managers"]');
  const make = await (await managers()).$(`button[aria-label="Make ${BEE.name} a manager"]`);
  await make.waitForDisplayed({ timeout: 30000, timeoutMsg: "B was never offered as a manager" });
  await make.click();
  await (await mapWideIcon(bb, AMARR)).waitForDisplayed({
    timeout: 30000,
    timeoutMsg: "B's mark never became a button",
  });
  assert.ok(!(await (await mapWideMark(bb, AMARR)).isExisting()), "the mark stayed");
  await press(bb, await mapWideIcon(bb, DODIXIE));
  await waitForFocus(bb, "Remove map-wide destination Dodixie");
  await press(bb, await mapWideIcon(bb, AMARR));
  await (await mapWideIcon(ba, DODIXIE)).waitForDisplayed({
    timeout: 30000,
    timeoutMsg: "A never got B's destination",
  });
  await waitForGone(ba, mapWideIconSelector(AMARR), {
    timeout: 30000,
    timeoutMsg: "Amarr's map-wide icon stayed on A",
  });
  await b.shot("manager");

  // A removes B as manager while B's focus is on the button.
  await focusOn(bb, await mapWideIcon(bb, DODIXIE));
  const manager = await (await managers()).$("li.manager");
  await (await manager.$("button=Remove")).click();
  await (await mapWideMark(bb, DODIXIE)).waitForDisplayed({
    timeout: 30000,
    timeoutMsg: "B's button never became a mark",
  });
  await waitForFocus(bb, "Remove private destination Dodixie");
});
