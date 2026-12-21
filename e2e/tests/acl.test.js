// #407: a gated map's ACL of characters (ADR 0018), edited in the Network
// menu. A listed in-corp character syncs; an unlisted one is refused and
// its member told why; a listed one outside the allowed corps is refused;
// one a manager removes mid-session is dropped by its peer and switched
// off on its own side; an ACL a removed manager signs is ignored; and with
// the ACL off a gated map syncs as it does without one.
//
// A is the map's owner, with ARR; B joins with BEE. Every ACL here keeps
// ARR on it: the owner can't sign one that locks it out.

import { sharedTest } from "../lib/harness.js";
import {
  ARR,
  BEE,
  OUTSIDERS,
  SCOUT,
  characterRow,
  clickSwitch,
  closeCharacters,
  gatedMapWithArr,
  joinWith,
  logIn,
  mapSwitch,
  peerItem,
  rowQuestion,
  setUpEve,
  switchOnWithGateLogin,
  waitForCheckMark,
} from "../lib/gated.js";
import {
  assert,
  closeNetwork,
  openCharacters,
  openNetwork,
  waitForNotice,
  waitForSyncedCard,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const MAP = "Listed chain";

/** Opens the Network menu and returns its ACL section. */
async function openAcl(browser) {
  const panel = await openNetwork(browser);
  const section = await panel.$("section[aria-label=ACL]");
  await section.waitForDisplayed({ timeoutMsg: "the Network menu never showed the ACL" });
  return section;
}

/** The names on the ACL, as shown. */
async function aclNames(section) {
  const names = [];
  for (const item of await section.$$('ul[aria-label="Characters on the ACL"] > li .name')) {
    names.push((await item.getText()).trim());
  }
  return names;
}

/** Waits until the ACL lists exactly `characters`, in any order. */
async function waitForAclNames(browser, section, characters) {
  const want = characters.map((c) => c.name).sort();
  let last = [];
  await browser.waitUntil(
    async () => {
      last = (await aclNames(section)).sort();
      return JSON.stringify(last) === JSON.stringify(want);
    },
    { timeout: 30000, timeoutMsg: `the ACL never listed ${want}; last: ${last}` },
  );
}

/** Waits until the ACL shows as on or off. */
async function waitForAclOn(browser, section, on) {
  const state = await section.$("p.acl-state");
  await browser.waitUntil(async () => (await state.getAttribute("data-on")) === String(on), {
    timeout: 30000,
    timeoutMsg: `the ACL never showed as ${on ? "on" : "off"}`,
  });
}

/**
 * Looks `character` up by its exact name in the open ACL section and adds
 * it; returns the confirmation's text, as it read before Add.
 */
async function addToAcl(browser, section, character) {
  const before = (await aclNames(section)).length;
  await (await section.$('input[aria-label="Exact character name"]')).setValue(character.name);
  await (await section.$("button=Look up")).click();
  const confirm = await section.$(`div.confirm[aria-label="Add ${character.name}?"]`);
  await confirm.waitForDisplayed({ timeout: 20000, timeoutMsg: `${character.name} was never looked up` });
  const text = await confirm.getText();
  await (await confirm.$("button=Add")).click();
  // The confirmation goes once the edit is signed, and the buttons work again.
  await confirm.waitForExist({ reverse: true, timeoutMsg: `${character.name} was never added to the ACL` });
  assert.equal((await aclNames(section)).length, before + 1, `${character.name} is on the ACL`);
  return text;
}

/** Clicks the ACL's on/off button and waits for it to show. */
async function turnAcl(browser, section, on) {
  const button = await section.$(`button=Turn the ACL ${on ? "on" : "off"}`);
  // Disabled while an edit is being signed.
  await button.waitForEnabled();
  await button.click();
  await waitForAclOn(browser, section, on);
  await (await section.$(`button=Turn the ACL ${on ? "off" : "on"}`)).waitForEnabled();
}

/** A's ACL lists `characters` and is turned on. ARR must be one of them. */
async function aclOnWith(a, characters) {
  const section = await openAcl(a.browser);
  for (const character of characters) await addToAcl(a.browser, section, character);
  await turnAcl(a.browser, section, true);
  await closeNetwork(a.browser);
}

/** B joins, logs BEE in and switches it on with its gate login. */
async function joinWithBee(b, invite) {
  await joinWith(b, invite, MAP);
  await logIn(b, BEE);
  await switchOnWithGateLogin(b, BEE, MAP);
  await closeCharacters(b.browser);
}

/** Waits until `character`'s switch for MAP in B's Characters menu is off. */
async function waitForSwitchedOff(browser, character) {
  const panel = await openCharacters(browser);
  const toggle = await mapSwitch(await characterRow(panel, character.name), MAP);
  await browser.waitUntil(async () => !(await toggle.isSelected()), {
    timeout: 30000,
    timeoutMsg: `${character.name} was never switched off`,
  });
  return panel;
}

sharedTest("a character on the ACL and in an allowed corp syncs", "acl-listed", async (a, b) => {
  await setUpEve(a);
  const invite = await gatedMapWithArr(a, MAP);
  await aclOnWith(a, [ARR, BEE]);

  await joinWithBee(b, invite);
  await waitForSyncedCard(b.browser, JITA);

  // B sees the ACL A signed, and can't edit it.
  const section = await openAcl(b.browser);
  await waitForAclOn(b.browser, section, true);
  await waitForAclNames(b.browser, section, [ARR, BEE]);
  assert.equal(await (await section.$(".edit")).isExisting(), false, "a member who isn't a manager can't edit");
  await b.shot("acl");
});

sharedTest(
  "a character in an allowed corp but not on the ACL is refused, and its member is told why",
  "acl-unlisted",
  async (a, b) => {
    const bb = b.browser;
    await setUpEve(a);
    const invite = await gatedMapWithArr(a, MAP);
    await aclOnWith(a, [ARR]);

    // B has no ACL before its first handshake, so BEE switches on; the
    // handshake brings the ACL and A's refusal, and B switches BEE off,
    // maybe before the switch is seen on.
    await joinWith(b, invite, MAP);
    await logIn(b, BEE);
    const characters = await openCharacters(bb);
    const gateLogin = await rowQuestion(await characterRow(characters, BEE.name), "Log in for gating");
    await clickSwitch(bb, characters, BEE, MAP, gateLogin);
    await gateLogin.waitForDisplayed({ timeoutMsg: "switching BEE on never asked for a gate login" });
    await b.eve.willLogIn(BEE.id, BEE.name);
    await (await gateLogin.$("button=Log in for gating")).click();
    await gateLogin.waitForExist({ reverse: true });
    await closeCharacters(bb);
    await waitForNotice(
      bb,
      `Removed from this map's ACL: ${BEE.name} is switched off. With no character left, you're disconnected from ${MAP}`,
      30000,
    );
    const panel = await waitForSwitchedOff(bb, BEE);
    await b.shot("switched-off");

    // Switching it on again is refused, saying why.
    const row = await characterRow(panel, BEE.name);
    const failure = await row.$("[role=alert]");
    await clickSwitch(bb, panel, BEE, MAP, failure);
    await failure.waitForDisplayed({ timeoutMsg: "no red line for a character not on the ACL" });
    assert.equal(await failure.getText(), "Not on this map's ACL; ask a manager to add it.");
    assert.equal(await (await mapSwitch(row, MAP)).isSelected(), false, "BEE stays off");
    await closeCharacters(bb);

    // The map never arrived.
    assert.ok(await (await bb.$(`h1=Waiting for “${MAP}” to arrive`)).isDisplayed(), "B is still waiting");
    await b.shot("refused");
  },
);

sharedTest(
  "a character on the ACL but outside the allowed corps is refused",
  "acl-outsider",
  async (a, b) => {
    const [ba, bb] = [a.browser, b.browser];
    await setUpEve(a);
    const invite = await gatedMapWithArr(a, MAP);

    // Adding SCOUT warns that the ACL alone won't let it in.
    const section = await openAcl(ba);
    await addToAcl(ba, section, ARR);
    await addToAcl(ba, section, BEE);
    const confirm = await addToAcl(ba, section, SCOUT);
    assert.match(confirm, new RegExp(`${SCOUT.name} is not in an allowed corp or alliance, so the ACL alone won't let them in\\.`));
    await turnAcl(ba, section, true);
    await closeNetwork(ba);

    // B can't switch SCOUT on.
    await joinWithBee(b, invite);
    await waitForSyncedCard(bb, JITA);
    await logIn(b, SCOUT);
    const panel = await openCharacters(bb);
    const scout = await characterRow(panel, SCOUT.name);
    await waitForCheckMark(bb, scout, MAP, "✗");
    const failure = await scout.$("[role=alert]");
    await clickSwitch(bb, panel, SCOUT, MAP, failure);
    await failure.waitForDisplayed({ timeoutMsg: "no red line for a listed outsider" });
    assert.equal(await failure.getText(), `${SCOUT.name} isn't in an allowed corp or alliance of ${MAP}.`);
    await closeCharacters(bb);

    // And A refuses BEE, though listed, once it leaves the allowed corp.
    // B can't reach ESI for now, so A's re-check is the first to see it.
    await b.eve.setPublicDown(true);
    await a.eve.setAffiliation(BEE.id, OUTSIDERS.id);
    await waitForNotice(
      ba,
      `from ${MAP}: none of its characters is in an allowed corp or alliance any more.`,
      30000,
    );
    const peers = await openNetwork(ba);
    const item = await peerItem(peers);
    await waitForText(ba, await item.$(".state"), /^dropped: no character allowed/);
    await a.shot("dropped-outsider");
  },
  { recheckAfter: 5 },
);

sharedTest(
  "a character a manager takes off the ACL mid-session is dropped by its peer and switched off on its own side",
  "acl-removed",
  async (a, b) => {
    const [ba, bb] = [a.browser, b.browser];
    await setUpEve(a);
    const invite = await gatedMapWithArr(a, MAP);
    await aclOnWith(a, [ARR, BEE]);
    await joinWithBee(b, invite);
    await waitForSyncedCard(bb, JITA);
    const peers = await openNetwork(ba);
    await waitForText(ba, await (await peerItem(peers)).$(".state"), /^connected/, 30000);

    // A takes BEE off.
    const section = await openAcl(ba);
    await (await section.$(`button[aria-label="Remove ${BEE.name}"]`)).click();
    await waitForAclNames(ba, section, [ARR]);

    // A drops B at once, and forgets it.
    await waitForNotice(ba, `from ${MAP}: none of its characters is on the map's ACL any more.`, 30000);
    await ba.waitUntil(async () => (await ba.$$(".network-panel .peer-list > li")).length === 0, {
      timeout: 30000,
      timeoutMsg: "A never forgot B",
    });
    await a.shot("forgotten");

    // B is told, and BEE is switched off.
    await waitForNotice(
      bb,
      `Removed from this map's ACL: ${BEE.name} is switched off. With no character left, you're disconnected from ${MAP}`,
      30000,
    );
    await waitForSwitchedOff(bb, BEE);
    await b.shot("removed");
  },
);

sharedTest(
  "an ACL a manager signs after the owner removed it is ignored",
  "acl-removed-manager",
  async (a, b) => {
    const [ba, bb] = [a.browser, b.browser];
    await setUpEve(a);
    const invite = await gatedMapWithArr(a, MAP);
    await aclOnWith(a, [ARR, BEE]);
    await joinWithBee(b, invite);
    await waitForSyncedCard(bb, JITA);

    // A makes B a manager; B gets the controls.
    // Looked up afresh each time, as the menu redraws.
    const managers = async () => (await openNetwork(ba)).$('section[aria-label="Managers"]');
    const make = await (await managers()).$(`button[aria-label="Make ${BEE.name} a manager"]`);
    await make.waitForDisplayed({ timeout: 30000, timeoutMsg: "B was never offered as a manager" });
    // B's key, as its characters are named by the roster, which may change.
    const key = await (await (await managers()).$("li.candidate[data-key]")).getAttribute("data-key");
    await make.click();
    const asManager = async () => (await managers()).$(`li.manager[data-key="${key}"]`);
    await (await asManager()).waitForDisplayed({ timeoutMsg: "B was never shown as a manager" });
    let section = await openAcl(bb);
    await (await section.$("button=Turn the ACL off")).waitForDisplayed({
      timeout: 30000,
      timeoutMsg: "B never got the ACL controls",
    });
    await closeNetwork(bb);

    // B switches BEE off, so it's disconnected and hears nothing.
    const panel = await openCharacters(bb);
    const bee = await characterRow(panel, BEE.name);
    await (await mapSwitch(bee, MAP)).click();
    const question = await rowQuestion(bee, "Switch off");
    await question.waitForDisplayed({ timeoutMsg: "switching the last character off didn't ask" });
    await (await question.$("button=Switch off")).click();
    await waitForSwitchedOff(bb, BEE);
    await closeCharacters(bb);
    await waitForText(ba, await (await peerItem(await openNetwork(ba))).$(".state"), /^(?!connected$)/, 30000);

    // A removes B as manager; B, not knowing, turns the ACL off.
    await (await (await asManager()).$("button=Remove")).click();
    await (await (await managers()).$(`li.candidate[data-key="${key}"]`)).waitForDisplayed({
      timeoutMsg: "B was never removed as manager",
    });
    section = await openAcl(bb);
    await turnAcl(bb, section, false);
    await closeNetwork(bb);
    await b.shot("signed-while-away");

    // BEE back on: B reconnects. A keeps its ACL on; B learns it's no
    // longer a manager, and goes back to A's ACL.
    // Its gate login still holds, so it switches straight on.
    const toggle = await mapSwitch(await characterRow(await openCharacters(bb), BEE.name), MAP);
    await toggle.click();
    await bb.waitUntil(async () => toggle.isSelected(), { timeoutMsg: `${BEE.name} never switched back on` });
    await closeCharacters(bb);
    section = await openAcl(bb);
    await waitForAclOn(bb, section, true);
    await bb.waitUntil(async () => !(await (await section.$(".edit")).isExisting()), {
      timeout: 30000,
      timeoutMsg: "B kept the ACL controls",
    });
    await b.shot("ignored");
    const aSection = await openAcl(ba);
    await waitForAclOn(ba, aSection, true);
    await waitForAclNames(ba, aSection, [ARR, BEE]);
    await waitForText(ba, await (await peerItem(await openNetwork(ba))).$(".state"), /^connected/, 30000);
    await a.shot("ignored");
  },
);

sharedTest("a gated map whose ACL is off syncs as it does without one", "acl-off", async (a, b) => {
  const [ba, bb] = [a.browser, b.browser];
  await setUpEve(a);
  const invite = await gatedMapWithArr(a, MAP);

  // A lists ARR alone, turns the ACL on, then off again.
  const section = await openAcl(ba);
  await addToAcl(ba, section, ARR);
  await turnAcl(ba, section, true);
  await turnAcl(ba, section, false);
  await closeNetwork(ba);

  // BEE, not on it, gets in.
  await joinWithBee(b, invite);
  await waitForSyncedCard(bb, JITA);
  const theirs = await openAcl(bb);
  await waitForAclOn(bb, theirs, false);
  await waitForAclNames(bb, theirs, [ARR]);
  await b.shot("synced");
});
