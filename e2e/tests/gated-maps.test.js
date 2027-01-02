// #201, #203 and #211: gated maps (ADR 0014). Creating one with the policy
// picker, joining from a gated invite, switching characters on, two members
// syncing through the gate, an outsider refused, a character dropped at the
// re-check once it leaves the allowed corp, a login that is too old or was
// revoked flagged and made again, and what shows while ESI's public routes
// are down.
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
  clickSwitch,
  createGatedMap,
  gateCharacters,
  gatedMapWithArr,
  joinWith,
  logIn,
  lookUpName,
  mapSwitch,
  openGatedCreate,
  peerItem,
  rowQuestion,
  setUpEve,
  switchOnGated,
  waitForCheckMark,
  waitForChips,
} from "../lib/gated.js";
import {
  addHome,
  assert,
  showCharacter,
  closeCharacters,
  closeNetwork,
  copyInvite,
  createMap,
  mapMenuToggle,
  openCharacters,
  openJoin,
  openMapMenu,
  openNetworkGroup,
  pressSwitch,
  waitForCharacters,
  waitForMapSaved,
  waitForNotice,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
  waitForTor,
  WRITE_TIMEOUT,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const MAP = "Gated chain";

/** The words shown wherever a gated map is created or joined. */
const ANONYMITY =
  /Every character you switch on for a gated map is shown to all its members and checked against these corps and alliances\./;

/** Leaves the only map, a gated one it owns, which asks twice (#406). */
async function leaveOwnMap(browser) {
  const menu = await openMapMenu(browser);
  await (await menu.$("button=Leave map…")).click();
  for (const verb of ["Leave map", "Leave anyway"]) {
    const button = await menu.$(`button=${verb}`);
    await button.waitForDisplayed({ timeout: WRITE_TIMEOUT });
    await button.click();
  }
  await (await browser.$("h1=No maps yet")).waitForDisplayed({ timeout: WRITE_TIMEOUT });
}

appTest(
  "a gated map is created from the keyboard with the policy picker, choosing between a corp and an alliance of one name",
  "gated-create",
  async (app, browser) => {
    await setUpEve(app);
    /** Focuses `element` as Tab would. */
    const focus = async (element) => browser.execute((el) => el.focus(), element);
    const focused = (element) => element.isFocused();

    // Create a map… opens the dialog, and its Name field takes focus.
    await focus(await browser.$("button=Create a map…"));
    await browser.keys("Enter");
    const dialog = await browser.$("dialog[open]");
    await dialog.waitForDisplayed();
    const name = await dialog.$("input");
    assert.ok(await focused(name), "Name takes focus");
    await name.setValue(MAP);
    await focus(await dialog.$(".//label[contains(., 'Only characters in these')]/input"));
    await browser.keys(" ");
    const box = await dialog.$('input[aria-label="Exact corp or alliance name"]');
    await box.waitForDisplayed();
    assert.match(await dialog.getText(), ANONYMITY);

    // An exact name, in any case, that matches one corp is added at once
    // by Enter in the box (#333), which keeps focus and clears.
    await focus(box);
    await box.setValue("hole dwellers");
    await browser.keys("Enter");
    await waitForChips(browser, dialog, ["Corp Hole Dwellers"]);
    assert.equal(await box.getValue(), "", "the box clears once the name is added");
    assert.ok(await focused(box), "the box keeps focus");
    assert.ok(await dialog.isDisplayed(), "Enter in the box doesn't create the map");

    // Esc clears what was typed, and the dialog stays.
    await box.setValue("nobody");
    await browser.keys("Escape");
    assert.equal(await box.getValue(), "", "Esc clears the box");
    assert.ok(await dialog.isDisplayed(), "the first Esc doesn't close the dialog");

    // One that matches a corp and an alliance is offered as a choice, as
    // list options with the name alone.
    await box.setValue("Holes");
    await browser.keys("Enter");
    const which = await dialog.$('[role=listbox][aria-labelledby="policy-which"]');
    await which.waitForDisplayed({ timeoutMsg: "a name matching two was never offered as a choice" });
    const offered = [];
    for (const option of await which.$$("[role=option]")) {
      offered.push((await option.getText()).replace(/\s+/g, " ").trim().toLowerCase());
    }
    assert.deepEqual(offered, ["corp holes", "alliance holes"]);
    await app.shot("which-one");
    await focus((await which.$$("[role=option]"))[1]);
    await browser.keys("Enter");
    await waitForChips(browser, dialog, ["Corp Hole Dwellers", "Alliance Holes"]);
    assert.equal(await which.isExisting(), false, "the choice is gone once made");
    assert.ok(await focused(box), "focus goes back to the box once the choice has gone");

    // Removing an entry moves focus to the next one's ×.
    await focus(await dialog.$('button[aria-label="Remove Hole Dwellers"]'));
    await browser.keys("Enter");
    await waitForChips(browser, dialog, ["Alliance Holes"]);
    assert.ok(await focused(await dialog.$('button[aria-label="Remove Holes"]')), "focus goes to the next entry");
    await focus(box);
    await box.setValue("Hole Dwellers");
    await browser.keys("Enter");
    await waitForChips(browser, dialog, ["Alliance Holes", "Corp Hole Dwellers"]);
    assert.match(
      await (await dialog.$(".count")).getText(),
      /^2 of \d+\. A character passes if its corp, or its corp's alliance, is listed\.$/,
    );
    await app.shot("policy");

    // Enter in Name creates it.
    await focus(name);
    await browser.keys("Enter");
    await waitForMapSaved(dialog);
    await waitForSwitcher(browser, [MAP], MAP);
    await waitForNotice(browser, `Switch on a character for ${MAP} in the Characters menu to start syncing.`);

    // The Network menu shows the policy; nobody is shown yet.
    const access = await openNetworkGroup(browser, "Access");
    const policy = await access.$('section[aria-label="Access policy"]');
    await waitForText(browser, policy, /Gated: members must be in/);
    await waitForText(browser, policy, /corp hole dwellers[\s\S]*alliance holes/i);
    assert.match(await policy.getText(), /You're shown as nobody yet: switch a character on in the Characters menu/);
    await app.shot("peers-policy");
    await closeNetwork(browser);

    // The Characters menu says the map can't sync.
    const characters = await openCharacters(browser);
    await waitForText(
      browser,
      characters,
      new RegExp(`${MAP} is gated and none of your characters is switched on for it, so it can't sync\\.`),
    );
    await waitForCharacters(browser, "trouble", /^nobody is logged in$/);
  },
);

sharedTest(
  "a gated invite is joined, a character switched on, and the map synced through the gate",
  "gated-sync",
  async (a, b) => {
    const [ba, bb] = [a.browser, b.browser];
    await setUpEve(a);
    const invite = await gatedMapWithArr(a, MAP);

    // B has an ungated map of its own too, which its characters go on in.
    await createMap(bb, "Home");
    await waitForSwitcher(bb, ["Home"], "Home");
    await logIn(b, BEE);
    await logIn(b, SCOUT);
    await closeCharacters(bb);

    // The invite's preview: who can join, and how B's characters fare.
    await waitForTor(bb);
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
    await waitForMapSaved(dialog);
    await (await bb.$(`h1=Waiting for “${MAP}” to arrive`)).waitForDisplayed();
    const toSwitchOn = await waitForNotice(
      bb,
      `Switch on a character for ${MAP} in the Characters menu: the map can't arrive until one passes.`,
    );

    // SCOUT fails its check: a red line, and it stays off. (Being on in
    // Home too, switching it on asks once about sharing it.)
    const panel = await openCharacters(bb);
    const scout = await showCharacter(panel, SCOUT.name);
    await waitForCheckMark(bb, scout, MAP, "✗");
    const scoutSwitch = await mapSwitch(scout, MAP);
    const failure = await scout.$("[role=alert]");
    await clickSwitch(bb, panel, SCOUT, MAP, () => failure.isDisplayed());
    await failure.waitForDisplayed({ timeoutMsg: "no red line for a character that fails" });
    assert.equal(await failure.getText(), `${SCOUT.name} isn't in an allowed corp or alliance of ${MAP}.`);
    assert.equal(await scoutSwitch.isSelected(), false, "SCOUT stays off");
    assert.ok(await toSwitchOn.isDisplayed(), "the notice stays while no character is on");
    await b.shot("not-allowed");

    // BEE passes, and is switched on with no other login. The notice that
    // asked for it goes (#639).
    await waitForCheckMark(bb, await showCharacter(panel, BEE.name), MAP, "✓");
    const bee = await switchOnGated(b, BEE, MAP);
    assert.match(await (await bee.$(".status")).getText(), /^Logged in$/);
    await toSwitchOn.waitForExist({ reverse: true, timeoutMsg: "the notice to switch a character on stayed" });
    await b.shot("switched-on");
    await closeCharacters(bb);

    // The map arrives through the gate.
    await waitForSyncedCard(bb, JITA);
    await b.shot("arrived");

    // Each Network menu: the policy, who this member is shown as, and the
    // other's gate character, passing.
    for (const [browser, self, other] of [
      [ba, ARR, BEE],
      [bb, BEE, ARR],
    ]) {
      const access = await openNetworkGroup(browser, "Access");
      const policy = await access.$('section[aria-label="Access policy"]');
      await waitForText(browser, policy, /Gated: members must be in[\s\S]*corp hole dwellers/i);
      await waitForText(browser, policy, new RegExp(`You're shown as ${self.name}`));
      const item = await peerItem(await openNetworkGroup(browser, "Peers"));
      await waitForText(browser, await item.$(".state"), /^connected$/, 30000);
      await browser.waitUntil(
        async () => {
          const lines = await gateCharacters(item);
          return lines.length === 1 && lines[0].startsWith(`${other.name} ${DWELLERS.name} passes · checked`);
        },
        { timeoutMsg: `${other.name} was never shown passing` },
      );
      await closeNetwork(browser);
    }
    await a.shot("peers");
    await b.shot("peers");
  },
);

sharedTest(
  "an outsider with no character allowed doesn't sync, and its waiting screen says why",
  "gated-outsider",
  async (a, b) => {
    const bb = b.browser;
    await setUpEve(a);
    const invite = await gatedMapWithArr(a, MAP);

    // B joins, then logs in SCOUT, which can't be switched on.
    await joinWith(b, invite, MAP);
    await logIn(b, SCOUT);
    await closeCharacters(bb);

    // With no character switched on, B doesn't dial A at all.
    const trouble = await bb.$(".waiting .refusal");
    await trouble.waitForDisplayed({ timeout: 30000, timeoutMsg: "the waiting screen never said why" });
    assert.equal(
      await trouble.getText(),
      `${MAP} is gated and none of your characters is switched on for it, so it can't sync.`,
    );
    await b.shot("no-character");
  },
);

sharedTest(
  "a character that leaves the allowed corp is dropped at the re-check",
  "gated-recheck",
  async (a, b) => {
    const [ba, bb] = [a.browser, b.browser];
    await setUpEve(a);
    const invite = await gatedMapWithArr(a, MAP);
    await joinWith(b, invite, MAP);
    await logIn(b, BEE);
    await switchOnGated(b, BEE, MAP);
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

    // A's Network menu: B dropped, its character not allowed.
    const peers = await openNetworkGroup(ba, "Peers");
    const item = await peerItem(peers);
    await waitForText(ba, await item.$(".state"), /^dropped: no character allowed, tried again in \d+ min$/);
    assert.deepEqual(await gateCharacters(item), [`${BEE.name} ${OUTSIDERS.name} not allowed`]);
    await a.shot("dropped-peer");
    await closeNetwork(ba);

    // B's own re-check sees it once ESI is back, and switches BEE off.
    await b.eve.setPublicDown(false);
    await waitForNotice(
      bb,
      `${BEE.name} left the allowed corps. With no character in them, you're disconnected from ${MAP}`,
      30000,
    );
    const panel = await openCharacters(bb);
    const beeSwitch = await mapSwitch(await showCharacter(panel, BEE.name), MAP);
    await bb.waitUntil(async () => !(await beeSwitch.isSelected()), {
      timeoutMsg: "BEE was never switched off",
    });
    await b.shot("switched-off");
  },
  { recheckAfter: 5 },
);

sharedTest(
  "a revoked login is flagged once in the Characters menu, and logging in again syncs once more",
  "gated-revoked",
  async (a, b) => {
    const [ba, bb] = [a.browser, b.browser];
    await setUpEve(a);
    const invite = await gatedMapWithArr(a, MAP);
    await joinWith(b, invite, MAP);
    // B's tokens are renewed within seconds, so a revocation shows soon.
    await b.eve.setAccessTokenLifetime(40);
    await logIn(b, BEE);
    await switchOnGated(b, BEE, MAP);
    await closeCharacters(bb);
    await waitForSyncedCard(bb, JITA);

    await b.eve.revoke(BEE.id);

    // The next renewal finds it revoked: the button is red, and the menu says so.
    await waitForCharacters(bb, "failed", new RegExp(`^${BEE.name}: login expired$`), 60000);
    const panel = await openCharacters(bb);
    let row = await showCharacter(panel, BEE.name);
    await waitForText(bb, await row.$(".status"), /^Login expired: log in again$/);
    assert.equal(await (await row.$("[role=alert]")).isExisting(), false, "one problem, not two");
    assert.equal(await (await mapSwitch(row, MAP)).isSelected(), true, "BEE stays switched on");
    await b.shot("login-expired");

    // Logging in again clears the flag.
    row = await logIn(b, BEE);
    await waitForCharacters(bb, "ok", /^everything is fine$/);
    await closeCharacters(bb);

    // The two sync again.
    await addHome(ba, "Amarr", AMARR);
    await waitForSyncedCard(bb, AMARR);
  },
);

appTest(
  "a character whose login is from before publicData logs in again to be switched on",
  "gated-older-login",
  async (app) => {
    const browser = app.browser;
    await setUpEve(app);
    await createGatedMap(browser, MAP, [DWELLERS.name]);
    await waitForSwitcher(browser, [MAP], MAP);
    await app.eve.putCharacter(ARR.id, JITA);
    await app.eve.willLogInAsBefore(ARR.id, ARR.name);
    const panel = await openCharacters(browser);
    await (await panel.$("button=Log in a character")).click();
    const row = await showCharacter(panel, ARR.name);
    await waitForText(browser, await row.$(".status"), /^Logged in$/);

    const question = await rowQuestion(row, "Log in again");
    await clickSwitch(browser, panel, ARR, MAP, () => question.isDisplayed());
    assert.match(await question.getText(), new RegExp(`Log in ${ARR.name} again\\?`));
    await app.shot("asked");

    await app.eve.willLogIn(ARR.id, ARR.name);
    await (await question.$("button=Log in again")).click();
    await question.waitForExist({ reverse: true });
    await browser.waitUntil(async () => (await mapSwitch(row, MAP)).isSelected(), {
      timeout: WRITE_TIMEOUT,
      timeoutMsg: `${ARR.name} was never switched on`,
    });
    await app.shot("switched-on");
  },
);

/**
 * The text of `selector` in what the characters menu shows of `character`, once
 * it shows. The row is drawn again whenever the topic changes, so it is
 * asked for afresh each time rather than held.
 */
async function waitInRow(browser, character, selector, want, timeoutMsg) {
  let last = null;
  await browser.waitUntil(
    async () => {
      const panel = await openCharacters(browser);
      const found = await (await showCharacter(panel, character.name)).$(selector);
      last = (await found.isExisting()) ? (await found.getText()).trim() : null;
      return last === want;
    },
    { timeoutMsg },
  );
}

appTest(
  "while ESI's public routes are down, gated maps say so and only a recent check passes",
  "gated-esi-down",
  async (app, browser) => {
    await setUpEve(app);
    // An invite to a map it isn't in any more: one to a map it is in isn't
    // previewed with who can join (#706).
    await createGatedMap(browser, "Left chain", [DWELLERS.name]);
    await waitForSwitcher(browser, ["Left chain"], "Left chain");
    const invite = await copyInvite(app);
    await leaveOwnMap(browser);

    await createGatedMap(browser, MAP, [DWELLERS.name]);
    await waitForSwitcher(browser, [MAP], MAP);
    // Checked for the map as it logs in.
    await logIn(app, ARR);
    await closeCharacters(browser);

    // While ESI is up, the picker suggests the character's corp.
    let dialog = await openGatedCreate(browser, "Day chain");
    const suggestion = await dialog.$(`button.option*=${DWELLERS.name}`);
    await suggestion.waitForDisplayed({ timeoutMsg: "the character's corp was never suggested" });
    await (await dialog.$("button=Cancel")).click();
    await dialog.waitForExist({ reverse: true });

    await app.eve.setPublicDown(true);

    // A character logged in now was never checked, so it can't be switched on.
    await logIn(app, BEE);
    const panel = await openCharacters(browser);
    await pressSwitch(await mapSwitch(await showCharacter(panel, BEE.name), MAP));
    await waitInRow(
      browser,
      BEE,
      "[role=alert]",
      `Can't check ${BEE.name}: the EVE servers gave no answer for it. Try again later.`,
      "switching on a character never checked said nothing with ESI down",
    );
    assert.equal(
      await (await mapSwitch(await showCharacter(panel, BEE.name), MAP)).isSelected(),
      false,
      "still off",
    );
    await app.shot("unverifiable");
    await closeCharacters(browser);

    // The picker can't suggest, or look a name up.
    dialog = await openGatedCreate(browser, "Day chain");
    await lookUpName(dialog, DWELLERS.name);
    const problem = await dialog.$("[role=alert]");
    await problem.waitForDisplayed({ timeoutMsg: "a lookup with ESI down said nothing" });
    assert.equal(await problem.getText(), "Can't reach the EVE servers to look that up. Try again in a moment.");
    assert.equal(await (await dialog.$(`button.option*=${DWELLERS.name}`)).isExisting(), false, "nothing suggested");
    assert.equal(await (await dialog.$("button=Create")).isEnabled(), false, "no policy to create with");
    await app.shot("lookup-unreachable");
    // In the name box, Esc clears what was typed, and a second Esc closes
    // the dialog (#333).
    const box = await dialog.$('input[aria-label="Exact corp or alliance name"]');
    await browser.execute((el) => el.focus(), box);
    await browser.keys("Escape");
    assert.equal(await box.getValue(), "", "the first Esc clears the box");
    assert.ok(await dialog.isDisplayed(), "the first Esc doesn't close the dialog");
    await browser.keys("Escape");
    await dialog.waitForExist({ reverse: true });
    assert.ok(await (await mapMenuToggle(browser)).isFocused(), "focus goes back to the Map menu that opened it");

    // A gated invite previews its policy by raw ID, and no character can be
    // checked.
    const join = await openJoin(browser);
    await (await join.$("textarea")).setValue(invite);
    const gate = await join.$('section[aria-label="Who can join"]');
    await gate.waitForDisplayed({ timeoutMsg: "the gated invite was never previewed" });
    assert.match(await gate.getText(), new RegExp(`#${DWELLERS.id}`));
    assert.match(await gate.getText(), /Can't reach the EVE servers for the names, so only their IDs are shown\./);
    const checks = [];
    for (const line of await gate.$$("ul.characters > li")) {
      checks.push((await line.getText()).replace(/\s+/g, " ").trim());
    }
    assert.deepEqual(checks, [
      `${ARR.name} ? can't be checked: the EVE servers gave no answer for it`,
      `${BEE.name} ? can't be checked: the EVE servers gave no answer for it`,
    ]);
    await app.shot("preview-unreachable");
    await (await join.$("button=Cancel")).click();
    await join.waitForExist({ reverse: true });

    // ARR was checked as it logged in, so it passes on that check while ESI
    // is down (ADR 0014's grace).
    await switchOnGated(app, ARR, MAP);

    // Once ESI is back, BEE is checked and passes.
    await app.eve.setPublicDown(false);
    await switchOnGated(app, BEE, MAP);

    // Switching BEE off asks nothing: ARR is still on.
    const panel2 = await openCharacters(browser);
    const bee = await showCharacter(panel2, BEE.name);
    await pressSwitch(await mapSwitch(bee, MAP));
    await browser.waitUntil(async () => !(await (await mapSwitch(bee, MAP)).isSelected()), {
      timeout: WRITE_TIMEOUT,
      timeoutMsg: `${BEE.name} was never switched off`,
    });

    // The last gated character off asks on its row, in the switch's place;
    // Cancel puts focus back on the switch.
    const arr = await showCharacter(panel2, ARR.name);
    await pressSwitch(await mapSwitch(arr, MAP));
    const question = await rowQuestion(arr, "Switch off");
    await question.waitForDisplayed({ timeoutMsg: "switching the last character off didn't ask" });
    assert.match(
      await question.getText(),
      new RegExp(`Switch ${ARR.name} off ${MAP}\\?\\s+It's your last character on ${MAP}\\.`),
    );
    assert.equal(await (await mapSwitch(arr, MAP)).isExisting(), false, "the question replaces the switch");
    assert.match(await (await question.$("button=Switch off")).getAttribute("class"), /danger/, "Switch off is danger");
    await app.shot("last-off-question");
    await browser.keys("Escape");
    await question.waitForExist({ reverse: true });
    await browser.waitUntil(
      async () => browser.execute((el) => el === document.activeElement, await mapSwitch(arr, MAP)),
      { timeout: 5000, timeoutMsg: "focus never went back to the switch" },
    );
    assert.equal(await (await mapSwitch(arr, MAP)).isSelected(), true, "Cancel leaves it on");

    // Switch off switches it off.
    await pressSwitch(await mapSwitch(arr, MAP));
    await question.waitForDisplayed();
    await (await question.$("button=Switch off")).click();
    await question.waitForExist({ reverse: true, timeout: WRITE_TIMEOUT });
    await browser.waitUntil(async () => !(await (await mapSwitch(arr, MAP)).isSelected()), {
      timeout: WRITE_TIMEOUT,
      timeoutMsg: `${ARR.name} was never switched off`,
    });
  },
);
