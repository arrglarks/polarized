// #46 and #47: a logged-in character's jumps, polled from (fake) ESI, map
// themselves; the selection follows the character, and the character shows
// on its system's card.

import { appTest } from "../lib/harness.js";
import {
  assert,
  card,
  connection,
  createMap,
  fitView,
  openCharacters,
  openPresence,
  presenceCount,
  waitForCard,
  waitForPresenceCount,
  waitForText,
} from "../lib/ui.js";

const PILOT = 90000002;
const NAME = "Jump Pilot";
const JITA = 30000142;
const J214534 = 31000100;
const J120335 = 31000200;

/** Waits until the character is shown on `systemId`'s card, selected. */
async function waitForPilotOn(browser, systemId, systemName, name) {
  const found = await waitForCard(browser, systemId);
  await waitForText(browser, await found.$(".characters"), new RegExp(`^${name}`), 20000);
  await browser.waitUntil(
    async () => (await (await found.$(".card")).getAttribute("class")).includes("selected"),
    { timeoutMsg: `${systemId} never became the selected system` },
  );
  await (await browser.$(`aside[aria-label="System ${systemName}"]`))
    .waitForDisplayed();
}

appTest("a character's jumps are mapped and the selection follows", "auto-mapping", async (app, browser) => {
  await createMap(browser, "Auto");
  await app.eve.putCharacter(PILOT, JITA);
  await app.eve.willLogIn(PILOT, NAME);
  const panel = await openCharacters(browser);
  await (await panel.$("button=Log in a character")).click();
  await waitForText(browser, panel, /Jump Pilot\s+Logged in/);
  await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();

  // Jita isn't on the map, so the character shows only in the online list.
  await waitForPresenceCount(browser, "online", 1);
  await waitForPresenceCount(browser, "offline", 0);
  let list = await openPresence(browser, "online");
  await waitForText(browser, list, /Jump Pilot\s+Jita/);
  await app.shot("in-jita");

  // Esc closes the list and gives focus back to its count, also after a
  // click in the list.
  await (await list.$(".name")).click();
  await browser.keys("Escape");
  await list.waitForExist({ reverse: true });
  const count = await presenceCount(browser, "online");
  assert.equal(await count.isFocused(), true, "Esc returns focus to the count");

  // Opening the other list closes it too, as does a click outside.
  await openPresence(browser, "online");
  list = await openPresence(browser, "offline");
  await waitForText(browser, list, /Nobody is offline/);
  assert.equal(await (await browser.$(".online-panel")).isExisting(), false);
  await (await browser.$("header")).click();
  await list.waitForExist({ reverse: true });

  // A jump into J-space maps the hole.
  await app.eve.putCharacter(PILOT, J214534);
  await (await connection(browser, JITA, J214534)).waitForExist({
    timeout: 20000,
    timeoutMsg: "the jump was never mapped",
  });
  await waitForCard(browser, JITA);
  await waitForPilotOn(browser, J214534, "J214534", NAME);
  // On a card now, it still counts as online.
  await waitForPresenceCount(browser, "online", 1);
  await fitView(browser);
  await app.shot("jumped-into-j214534");

  // And on along the chain.
  await app.eve.putCharacter(PILOT, J120335);
  await (await connection(browser, J214534, J120335)).waitForExist({
    timeout: 20000,
    timeoutMsg: "the second jump was never mapped",
  });
  await waitForPilotOn(browser, J120335, "J120335", NAME);
  assert.equal(
    await (await card(browser, J214534)).$(".characters").isExisting(),
    false,
    "the character left J214534's card",
  );
  await fitView(browser);
  await app.shot("jumped-into-j120335");
});
