// #55: peers' characters on the map. Two apps on the local test network
// (never Tor) share a map; A's character, polled from A's fake EVE, shows on
// the system cards in B, moves, goes when switched off, goes stale when A's
// connection drops, and goes at once when A quits. Off the cards, it stays
// in B's offline count (#392): it is on the map's roster. The
// map's home is apart from the chain, which shows only for that character:
// once it has gone, the chain stays for a while, dimmed, with a countdown
// (#756). `chain_waits.rs` lets the five minutes pass.

import { sharedTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  card,
  copyInvite,
  createMap,
  fitView,
  invoke,
  joinMap,
  openCharacters,
  openPresence,
  pickSetting,
  restoringSettings,
  waitForCardGone,
  waitForPresenceCount,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
  waitUntil,
  WRITE_TIMEOUT,
} from "../lib/ui.js";
import { pickLayout } from "../lib/web.js";

const PILOT = 90000055;
const NAME = "Peer Pilot";
const JITA = 30000142;
const J214534 = 31000100;
const J120335 = 31000200;

/** A creates "Shared chain" with homes J214534 and Jita; B joins it by invite. */
async function share(a, b) {
  await createMap(a.browser, "Shared chain");
  await addHome(a.browser, "J214534", J214534);
  await addHome(a.browser, "Jita", JITA);
  const invite = await copyInvite(a);

  await joinMap(b.browser, invite);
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
    timeout: WRITE_TIMEOUT,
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

/** Waits until the chain is dimmed, but not Jita, below one line that says when
 * it hides, or until none of the map is dimmed and there is no such line. */
async function waitForDimmed(browser, dimmed) {
  let last;
  await waitUntil(
    browser,
    async () => {
      last = await browser.execute((home) => {
        const opacities = (selector) =>
          [...document.querySelectorAll(selector)].map((el) => Number(getComputedStyle(el).opacity));
        return {
          home: opacities(`.svelte-flow__node[data-id="${home}"]`),
          cards: opacities(`.svelte-flow__node:not([data-id="${home}"])`),
          lines: opacities(".svelte-flow__edge"),
          texts: [...document.querySelectorAll(".kept-chain")].map((el) => el.textContent),
        };
      }, JITA);
      const all = (opacity) => [...last.cards, ...last.lines].every((o) => o === opacity);
      if (last.cards.length !== 2 || last.lines.length !== 1 || last.home[0] !== 1) return false;
      if (!dimmed) return all(1) && last.texts.length === 0;
      // A slow machine may take a while to get here.
      return all(0.45) && last.texts.length === 1 && /^Nobody here, hides in [2-5] min$/.test(last.texts[0]);
    },
    () => `the chain never was ${dimmed ? "" : "un"}dimmed; last: ${JSON.stringify(last)}`,
  );
}

sharedTest("a peer's character shows on the map, moves, goes stale and goes", "peer-presence", async (a, b) => {
  const bb = b.browser;
  await share(a, b);

  // No home of its own any more, the chain is hidden.
  await invoke(a.browser, "remove_home", { systemId: J214534 });
  await waitForCardGone(bb, J214534, 30000);

  // A's character, in J214534, shows the chain in B, itself on that card.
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
  await waitForDimmed(bb, false);
  await b.shot("peer-moved");

  // Switched off in A, it goes from B; switched on again, it comes back.
  await toggleSwitch(a);
  await waitForPilotGone(bb, 10000, "the switched-off character stayed in B");
  await waitForDimmed(bb, true);
  await b.shot("peer-switched-off");
  await toggleSwitch(a);
  await waitForPilotOn(bb, J120335, 10000);
  await waitForDimmed(bb, false);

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

  // A quits cleanly: the character goes from B at once. Watched while A
  // quits, as that takes until WebKit's processes have ended too.
  await Promise.all([a.quit(), waitForPilotGone(bb, 15000, "A quit but its character stayed in B")]);
  await waitForDimmed(bb, true);

  // Who it was, when it joined and when B last saw it stay in the list.
  const offline = await openPresence(bb, "offline");
  await waitForText(bb, offline, new RegExp(`${NAME}\\s+joined .+, last seen`));
  await b.shot("peer-quit");
  await bb.keys("Escape");
  await offline.waitForExist({ reverse: true });

  await restoringSettings(b, async () => {
    for (const layout of ["Web", "Tree"]) {
      await pickLayout(bb, layout);
      await waitForDimmed(bb, true);
      for (const theme of ["Light", "Dark"]) {
        await pickSetting(bb, "Theme", theme);
        // The picture is drawn some time after the page changes.
        await bb.pause(500);
        await b.shot(`peer-quit-${layout}-${theme}`);
      }
    }
  });
});
