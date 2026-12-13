// #201: gated maps (ADR 0014). Creating one with the policy picker,
// joining from a gated invite, switching characters on through their gate
// login, two members syncing through the gate, an outsider refused, and a
// character dropped at the re-check once it leaves the allowed corp.
//
// What ESI says about who is where is set on every app's fake at once
// (`setUpEve`, `setAffiliation`), so the members agree.

import { appTest, sharedTest } from "../lib/harness.js";
import {
  ARR,
  BEE,
  DWELLERS,
  OUTSIDERS,
  SCOUT,
  characterRow,
  clickSwitch,
  closeCharacters,
  copyInvite,
  createGatedMap,
  gateCharacters,
  logIn,
  lookUpName,
  mapSwitch,
  openGatedCreate,
  peerItem,
  setUpEve,
  switchOnWithGateLogin,
  waitForCheckMark,
  waitForChips,
} from "../lib/gated.js";
import {
  addHome,
  assert,
  closePeers,
  createMap,
  openCharacters,
  openJoin,
  openPeers,
  waitForNotice,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const MAP = "Gated chain";

/** The words shown wherever a gated map is created or joined. */
const ANONYMITY =
  /Every character you switch on for a gated map is shown to all its members and checked against these corps and alliances\./;

/**
 * A creates gated map `MAP` for Hole Dwellers with Jita on it, logs ARR in
 * and switches it on with its gate login, and returns an invite.
 */
async function gatedMapWithArr(a) {
  const browser = a.browser;
  await createGatedMap(browser, MAP, [DWELLERS.name]);
  await waitForSwitcher(browser, [MAP], MAP);
  await addHome(browser, "Jita", JITA);
  await logIn(a, ARR);
  await switchOnWithGateLogin(a, ARR, MAP);
  await closeCharacters(browser);
  await waitForText(browser, await browser.$("header .tor"), /Tor connected/);
  return copyInvite(a);
}

/** B pastes `invite` into the join dialog and joins; the map waits to arrive. */
async function joinWith(b, invite) {
  const browser = b.browser;
  await waitForText(browser, await browser.$(".tor"), /Tor connected/);
  const dialog = await openJoin(browser);
  await (await dialog.$("textarea")).setValue(invite);
  await (await dialog.$("button=Join")).click();
  await dialog.waitForExist({ reverse: true });
  await (await browser.$(`h1=Waiting for “${MAP}” to arrive`)).waitForDisplayed();
}

appTest(
  "a gated map is created with the policy picker, choosing between a corp and an alliance of one name",
  "gated-create",
  async (app, browser) => {
    await setUpEve(app);
    const dialog = await openGatedCreate(browser, MAP);
    assert.match(await dialog.getText(), ANONYMITY);

    // An exact name, in any case, that matches one corp is added at once.
    await lookUpName(dialog, "hole dwellers");
    await waitForChips(browser, dialog, ["Corp Hole Dwellers"]);

    // One that matches a corp and an alliance is offered as a choice.
    await lookUpName(dialog, "Holes");
    const which = await dialog.$('[role=group][aria-label="Which one?"]');
    await which.waitForDisplayed({ timeoutMsg: "a name matching two was never offered as a choice" });
    const offered = [];
    for (const button of await which.$$("button")) offered.push((await button.getText()).trim());
    assert.deepEqual(offered, ["+ corp Holes", "+ alliance Holes"]);
    await app.shot("which-one");
    await (await which.$("button*=alliance Holes")).click();
    await waitForChips(browser, dialog, ["Corp Hole Dwellers", "Alliance Holes"]);
    assert.equal(await which.isExisting(), false, "the choice is gone once made");
    assert.match(
      await (await dialog.$(".count")).getText(),
      /^2 of \d+\. A character passes if its corp, or its corp's alliance, is listed\.$/,
    );
    await app.shot("policy");

    await (await dialog.$("button=Create")).click();
    await dialog.waitForExist({ reverse: true });
    await waitForSwitcher(browser, [MAP], MAP);
    await waitForNotice(browser, `Switch on a character for ${MAP} in Characters to start syncing.`);

    // The Peers menu shows the policy; nobody is shown yet.
    const peers = await openPeers(browser);
    const policy = await peers.$('section[aria-label="Access policy"]');
    await waitForText(browser, policy, /Gated: members must be in/);
    await waitForText(browser, policy, /corp hole dwellers[\s\S]*alliance holes/i);
    assert.match(await policy.getText(), /You're shown as nobody yet: switch a character on in Characters/);
    await app.shot("peers-policy");
    await closePeers(browser);

    // The Characters menu says the map can't sync.
    const characters = await openCharacters(browser);
    await waitForText(
      browser,
      characters,
      new RegExp(`${MAP} is gated and none of your characters is switched on for it, so it can't sync\\.`),
    );
  },
);

sharedTest(
  "a gated invite is joined, a character switched on through its gate login, and the map synced through the gate",
  "gated-sync",
  async (a, b) => {
    const [ba, bb] = [a.browser, b.browser];
    await setUpEve(a);
    const invite = await gatedMapWithArr(a);

    // Characters are logged in from the Characters menu, which shows once
    // there is a map: B has an ungated one of its own, which they go on in.
    await createMap(bb, "Home");
    await waitForSwitcher(bb, ["Home"], "Home");
    await logIn(b, BEE);
    await logIn(b, SCOUT);
    await closeCharacters(bb);

    // The invite's preview: who can join, and how B's characters fare.
    await waitForText(bb, await bb.$(".tor"), /Tor connected/);
    const dialog = await openJoin(bb);
    await (await dialog.$("textarea")).setValue(invite);
    const gated = await dialog.$('section[aria-label="Who can join"]');
    await gated.waitForDisplayed({ timeoutMsg: "the invite's gated section never showed" });
    await waitForText(bb, gated, /Scout Outside/);
    const preview = await gated.getText();
    assert.match(preview, new RegExp(`${MAP} is gated\\. Only characters in these can join:`));
    assert.match(preview, /corp hole dwellers/i);
    assert.match(preview, ANONYMITY);
    const checks = [];
    for (const li of await gated.$$("ul.characters > li")) {
      checks.push((await li.getText()).replace(/\s+/g, " ").trim());
    }
    assert.deepEqual(checks.sort(), [
      `${BEE.name} ✓ ${DWELLERS.name}`,
      `${SCOUT.name} ✗ ${OUTSIDERS.name} · not in an allowed corp or alliance`,
    ]);
    await b.shot("gated-invite");
    await (await dialog.$("button=Join")).click();
    await dialog.waitForExist({ reverse: true });
    await (await bb.$(`h1=Waiting for “${MAP}” to arrive`)).waitForDisplayed();
    await waitForNotice(bb, `Switch on a character for ${MAP} in Characters: the map can't arrive until one passes.`);

    // SCOUT fails its check: a red line, and it stays off. (Being on in
    // Home too, switching it on asks once about sharing it.)
    const panel = await openCharacters(bb);
    const scout = await characterRow(panel, SCOUT.name);
    await waitForCheckMark(bb, scout, MAP, "✗");
    const scoutSwitch = await mapSwitch(scout, MAP);
    const failure = await scout.$("[role=alert]");
    await clickSwitch(bb, panel, SCOUT, MAP, failure);
    await failure.waitForDisplayed({ timeoutMsg: "no red line for a character that fails" });
    assert.equal(await failure.getText(), `${SCOUT.name} isn't in an allowed corp or alliance of ${MAP}.`);
    assert.equal(await scoutSwitch.isSelected(), false, "SCOUT stays off");
    await b.shot("not-allowed");

    // BEE passes, and is switched on through its gate login.
    await waitForCheckMark(bb, await characterRow(panel, BEE.name), MAP, "✓");
    const bee = await switchOnWithGateLogin(b, BEE, MAP);
    assert.match(await (await bee.$(".status")).getText(), /^Logged in.*· gate login ✓$/);
    await b.shot("gate-login");
    await closeCharacters(bb);

    // The map arrives through the gate.
    await waitForSyncedCard(bb, JITA);
    await b.shot("arrived");

    // Each Peers menu: the policy, who this member is shown as, and the
    // other's gate character, passing.
    for (const [browser, self, other] of [
      [ba, ARR, BEE],
      [bb, BEE, ARR],
    ]) {
      const peers = await openPeers(browser);
      const policy = await peers.$('section[aria-label="Access policy"]');
      await waitForText(browser, policy, /Gated: members must be in[\s\S]*corp hole dwellers/i);
      await waitForText(browser, policy, new RegExp(`You're shown as ${self.name}`));
      const item = await peerItem(peers);
      await waitForText(browser, await item.$(".state"), /^connected$/, 30000);
      await browser.waitUntil(
        async () => {
          const lines = await gateCharacters(item);
          return lines.length === 1 && lines[0].startsWith(`${other.name} ${DWELLERS.name} passes · checked`);
        },
        { timeoutMsg: `${other.name} was never shown passing` },
      );
      await closePeers(browser);
    }
    await a.shot("peers");
    await b.shot("peers");
  },
);

sharedTest(
  "an outsider with no character allowed is refused, and its waiting screen says why",
  "gated-outsider",
  async (a, b) => {
    const bb = b.browser;
    await setUpEve(a);
    const invite = await gatedMapWithArr(a);

    // B joins, then logs in SCOUT, which can't be switched on.
    await joinWith(b, invite);
    await logIn(b, SCOUT);
    await closeCharacters(bb);

    const refusal = await bb.$(".waiting .refusal");
    await refusal.waitForDisplayed({ timeout: 30000, timeoutMsg: "the waiting screen never showed a refusal" });
    assert.equal(await refusal.getText(), "A peer refused: it couldn't verify your characters' gate logins.");
    await b.shot("refused");
  },
);

sharedTest(
  "a character that leaves the allowed corp is dropped at the re-check",
  "gated-recheck",
  async (a, b) => {
    const [ba, bb] = [a.browser, b.browser];
    await setUpEve(a);
    const invite = await gatedMapWithArr(a);
    await joinWith(b, invite);
    await logIn(b, BEE);
    await switchOnWithGateLogin(b, BEE, MAP);
    await closeCharacters(bb);
    await waitForSyncedCard(bb, JITA);

    // B can't reach ESI for now, so A's re-check is the first to see BEE
    // move: B stays connected until A drops it.
    await b.eve.setPublicDown(true);
    await a.eve.setAffiliation(BEE.id, OUTSIDERS.id);
    await waitForNotice(
      ba,
      `from ${MAP}: none of its characters is in an allowed corp or alliance any more.`,
      30000,
    );
    await a.shot("dropped-notice");

    // A's Peers menu: B dropped, its character not allowed.
    const peers = await openPeers(ba);
    const item = await peerItem(peers);
    await waitForText(ba, await item.$(".state"), /^dropped: no character allowed, tried again in \d+ min$/);
    assert.deepEqual(await gateCharacters(item), [`${BEE.name} ${OUTSIDERS.name} not allowed`]);
    await a.shot("dropped-peer");
    await closePeers(ba);

    // B's own re-check sees it once ESI is back, and switches BEE off.
    await b.eve.setPublicDown(false);
    await waitForNotice(
      bb,
      `${BEE.name} left the allowed corps. With no character in them, you're disconnected from ${MAP}`,
      30000,
    );
    const panel = await openCharacters(bb);
    const beeSwitch = await mapSwitch(await characterRow(panel, BEE.name), MAP);
    await bb.waitUntil(async () => !(await beeSwitch.isSelected()), {
      timeoutMsg: "BEE was never switched off",
    });
    await b.shot("switched-off");
  },
  { recheckAfter: 5 },
);
