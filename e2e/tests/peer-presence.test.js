// #55: peers' characters on the map. Two apps on the local test network
// (never Tor) share a map; A's character, polled from A's fake EVE, shows on
// the system cards in B, moves, goes when switched off, goes stale when A's
// connection drops, and goes at once when A quits. Off the cards, it stays
// in B's offline count (#392): it is on the map's roster.

import { sharedTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  closeMapMenu,
  createMap,
  fitView,
  openCharacters,
  openJoin,
  openMapMenu,
  openPresence,
  waitForNotice,
  waitForPresenceCount,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
} from "../lib/ui.js";

const PILOT = 90000055;
const NAME = "Peer Pilot";
const J214534 = 31000100;
const J120335 = 31000200;

/** A creates "Shared chain" with home J214534; B joins it by invite. */
async function share(a, b) {
  await createMap(a.browser, "Shared chain");
  await addHome(a.browser, "J214534", J214534);
  const menu = await openMapMenu(a.browser);
  await (await menu.$("button=Copy invite")).click();
  await waitForNotice(a.browser, "Invite copied");
  const invite = await a.clipboardText();
  await closeMapMenu(a.browser);

  const dialog = await openJoin(b.browser);
  await (await dialog.$("textarea")).setValue(invite);
  await (await dialog.$("button=Join")).click();
  await dialog.waitForExist({ reverse: true });
  await waitForSwitcher(b.browser, ["Shared chain"], "Shared chain");
  await waitForSyncedCard(b.browser, J214534);
}

/** Logs the pilot in to A, which switches it on in A's only map. */
async function logIn(a) {
  await a.eve.willLogIn(PILOT, NAME);
  const panel = await openCharacters(a.browser);
  await (await panel.$("button=Log in a character")).click();
  await waitForText(a.browser, panel, new RegExp(`${NAME}\\s+Logged in`));
  await closeCharacters(a.browser);
}

async function closeCharacters(browser) {
  const button = await browser.$("//button[starts-with(normalize-space(.), 'Characters')]");
  if ((await button.getAttribute("aria-expanded")) === "true") await button.click();
}

/** Flips the pilot's switch for "Shared chain" in A. */
async function toggleSwitch(a) {
  const panel = await openCharacters(a.browser);
  const input = await panel.$(
    `.//li[span[contains(@class, "name") and normalize-space(.)="${NAME}"]]//label[normalize-space(.)="Shared chain"]/input`,
  );
  const was = await input.isSelected();
  await input.click();
  await a.browser.waitUntil(async () => (await input.isSelected()) !== was, {
    timeoutMsg: "the switch never flipped",
  });
  await closeCharacters(a.browser);
}

/** The characters line of `systemId`'s card in B. */
async function onCard(browser, systemId) {
  return (await card(browser, systemId)).$(".characters");
}

/** Waits until the pilot shows on `systemId`'s card in B, and returns the line. */
async function waitForPilotOn(browser, systemId, timeout = 30000) {
  let line;
  await browser.waitUntil(
    async () => {
      line = await onCard(browser, systemId);
      return (await line.isExisting()) && (await line.getText()).startsWith(NAME);
    },
    { timeout, timeoutMsg: `${NAME} never showed on ${systemId}'s card` },
  );
  return line;
}

/** Waits until the pilot is on no card in B, and offline in its toolbar:
 * on the map's roster, but not online. */
async function waitForPilotGone(browser, timeout, what) {
  await browser.waitUntil(
    async () =>
      browser.execute(
        (name) =>
          ![...document.querySelectorAll(".characters .character")].some(
            (el) => el.textContent.trim() === name,
          ),
        NAME,
      ),
    { timeout, timeoutMsg: what },
  );
  await waitForPresenceCount(browser, "online", 0, timeout);
  await waitForPresenceCount(browser, "offline", 1, timeout);
}

sharedTest("a peer's character shows on the map, moves, goes stale and goes", "peer-presence", async (a, b) => {
  const bb = b.browser;
  await share(a, b);

  // A's character, in J214534, shows on that card in B.
  await a.eve.putCharacter(PILOT, J214534);
  await logIn(a);
  let line = await waitForPilotOn(bb, J214534);
  assert.equal(await line.getAttribute("class").then((c) => c.includes("stale")), false);
  await waitForPresenceCount(bb, "online", 1);
  await waitForPresenceCount(bb, "offline", 0);
  await b.shot("peer-on-card");

  // It jumps on; A maps the hole, which syncs to B, and the character moves.
  await a.eve.putCharacter(PILOT, J120335);
  await waitForSyncedCard(bb, J120335);
  await waitForPilotOn(bb, J120335);
  assert.equal(await (await onCard(bb, J214534)).isExisting(), false, "it left J214534's card");
  await fitView(bb);
  await b.shot("peer-moved");

  // Switched off in A, it goes from B; switched on again, it comes back.
  await toggleSwitch(a);
  await waitForPilotGone(bb, 10000, "the switched-off character stayed in B");
  await b.shot("peer-switched-off");
  await toggleSwitch(a);
  await waitForPilotOn(bb, J120335, 10000);

  // A's connection drops without a goodbye: the character goes stale at once,
  // greyed out with its age.
  await a.kill();
  line = await waitForPilotOn(bb, J120335);
  await bb.waitUntil(async () => (await line.getAttribute("class")).includes("stale"), {
    timeout: 10000,
    timeoutMsg: "the character never went stale when A dropped",
  });
  const age = await bb.execute((el) => el.querySelector(".age")?.textContent.trim(), line);
  assert.match(age ?? "", /^(just now|\d+ min ago)$/);
  // Stale, it still counts as online, greyed out in the list too.
  await waitForPresenceCount(bb, "online", 1);
  const online = await openPresence(bb, "online");
  await waitForText(bb, online, new RegExp(`${NAME}\\s+J120335.*last heard`, "s"));
  assert.equal(await (await online.$("li.stale")).isExisting(), true, "greyed out");
  await b.shot("peer-stale");
  await bb.keys("Escape");
  await online.waitForExist({ reverse: true });

  // A comes back and logs the character in again (its login was in memory):
  // fresh again in B.
  await a.open();
  await logIn(a);
  await bb.waitUntil(
    async () => {
      const now = await onCard(bb, J120335);
      return (await now.isExisting()) && !(await now.getAttribute("class")).includes("stale");
    },
    { timeout: 90000, timeoutMsg: "the character never came back fresh after A restarted" },
  );

  // A quits cleanly: the character goes from B at once.
  const quitting = Date.now();
  await a.quit();
  await waitForPilotGone(bb, 5000, "A quit but its character stayed in B");
  assert.ok(Date.now() - quitting < 15000);

  // Who it was, when it joined and when B last saw it stay in the list.
  const offline = await openPresence(bb, "offline");
  await waitForText(bb, offline, new RegExp(`${NAME}\\s+joined .+, last seen`));
  await b.shot("peer-quit");
});
