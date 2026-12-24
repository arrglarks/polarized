// #465: only a gated map's owner and managers add and remove its homes
// (ADR 0018). A member who is neither sees no home controls, and an empty
// map tells it who has to add a home. The controls come and go live as the
// owner makes it a manager and removes it, and focus on one that goes moves
// to the control beside it.
//
// A is the map's owner, with ARR; B joins with BEE.

import { sharedTest } from "../lib/harness.js";
import {
  ARR,
  BEE,
  DWELLERS,
  closeCharacters,
  copyInvite,
  createGatedMap,
  joinWith,
  logIn,
  setUpEve,
  switchOnWithGateLogin,
} from "../lib/gated.js";
import {
  addHome,
  assert,
  card,
  openNetwork,
  waitForCard,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
  waitForTor,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const MAP = "Kept homes";

sharedTest("only the owner and managers get the home controls, live", "gated-homes", async (a, b) => {
  const [ba, bb] = [a.browser, b.browser];
  await setUpEve(a);
  await createGatedMap(ba, MAP, [DWELLERS.name]);
  await waitForSwitcher(ba, [MAP], MAP);
  await logIn(a, ARR);
  await switchOnWithGateLogin(a, ARR, MAP);
  await closeCharacters(ba);
  await waitForTor(ba);

  // The map has no home yet: A is told to add one, B who has to.
  await waitForText(ba, await ba.$("p.hint"), /^Add a home to start the map/);
  await joinWith(b, await copyInvite(a), MAP);
  await logIn(b, BEE);
  await switchOnWithGateLogin(b, BEE, MAP);
  await closeCharacters(bb);
  const hint = await bb.$("p.hint");
  await hint.waitForDisplayed({ timeout: 60000, timeoutMsg: "the map never arrived" });
  await waitForText(bb, hint, /^This map has no home yet\. Its owner or a manager has to add one\.$/);
  const homeField = () => bb.$('input[placeholder="Add a home"]');
  assert.equal(await (await homeField()).isExisting(), false, "no field to add a home");
  await b.shot("empty");

  // A's home reaches B, whose panel has no home toggle, but still pins.
  await addHome(ba, "Jita", JITA);
  await waitForSyncedCard(bb, JITA);
  await (await card(bb, JITA)).click();
  const aside = await bb.$("aside[aria-label='System Jita']");
  await (await aside.$("button=Pin")).waitForDisplayed();
  const toggle = () => aside.$("button=Remove home");
  assert.equal(await (await toggle()).isExisting(), false, "no toggle for a member");
  await b.shot("member");

  // A makes B a manager: the controls appear, and B adds a home.
  // Looked up afresh each time, as the menu redraws.
  const managers = async () => (await openNetwork(ba)).$('section[aria-label="Managers"]');
  const make = await (await managers()).$(`button[aria-label="Make ${BEE.name} a manager"]`);
  await make.waitForDisplayed({ timeout: 30000, timeoutMsg: "B was never offered as a manager" });
  await make.click();
  await (await toggle()).waitForDisplayed({ timeout: 30000, timeoutMsg: "B never got the home toggle" });
  await addHome(bb, "Amarr", AMARR);
  await waitForCard(ba, AMARR);
  await b.shot("manager");

  // A removes B as manager while B's focus is on the toggle.
  await bb.execute((el) => el.focus(), await toggle());
  const manager = await (await managers()).$("li.manager");
  await (await manager.$("button=Remove")).click();
  await (await toggle()).waitForExist({
    reverse: true,
    timeout: 30000,
    timeoutMsg: "B kept the home toggle",
  });
  assert.equal(await (await homeField()).isExisting(), false, "the field went too");
  assert.equal(
    await bb.execute(() => document.activeElement?.textContent?.trim()),
    "Pin",
    "focus moved to the control beside it",
  );
  assert.ok(await (await card(bb, AMARR)).isExisting(), "B's home stays");
  await b.shot("removed");
});
