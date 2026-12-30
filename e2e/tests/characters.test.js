// #45 and #46: logging a character in through (fake) EVE SSO, and the
// one-time question before a character is shared by two maps. #331: the
// menu's questions ask on the character's row, and Log out… asks first.

import { appTest } from "../lib/harness.js";
import { assert, createMap, openCharacters, pressesLikeMacWebKit, pressSwitch, waitForSwitcher, waitForText, WRITE_TIMEOUT } from "../lib/ui.js";

const PILOT = 90000001;
const NAME = "Test Pilot";
const JITA = 30000142;

/** The characters panel's row for `name`. */
function row(panel, name) {
  return panel.$(`.//li[span[@class and contains(@class, "name") and normalize-space(.)="${name}"]]`);
}

/** The row's switch for map `map`. */
function mapSwitch(characterRow, map) {
  return characterRow.$(`.//label[normalize-space(.)="${map}"]/input`);
}

appTest("a character logs in and asks before being shared by two maps", "characters", async (app, browser) => {
  await createMap(browser, "First");
  await app.eve.putCharacter(PILOT, JITA);
  await app.eve.willLogIn(PILOT, NAME);

  let panel = await openCharacters(browser);
  await (await panel.$("button=Log in a character")).click();
  const pilot = await row(panel, NAME);
  await pilot.waitForDisplayed({ timeoutMsg: "the character never showed up" });
  await waitForText(browser, await pilot.$(".status"), /^Logged in$/);
  // The row can show "Logged in" a moment before the switch comes on: the
  // character is listed when its login ends, and switched on after it is
  // saved (#292).
  const first = await mapSwitch(pilot, "First");
  await browser.waitUntil(async () => first.isSelected(), {
    timeout: WRITE_TIMEOUT,
    timeoutMsg: "the character was never switched on in the active map",
  });
  await app.shot("logged-in");

  // A new map leaves the character off, since it's on in another map.
  await createMap(browser, "Second");
  await waitForSwitcher(browser, ["First", "Second"], "Second");
  panel = await openCharacters(browser);
  let second = await mapSwitch(await row(panel, NAME), "Second");
  await second.waitForExist();
  assert.equal(await second.isSelected(), false, "off in the new map");

  await pressSwitch(second);
  // The question asks on the character's row, in the switch's place.
  const question = await (await row(panel, NAME)).$("[role=group]");
  await question.waitForDisplayed({ timeoutMsg: "switching on in a second map didn't ask" });
  assert.match(
    await question.getText(),
    new RegExp(`Switch ${NAME} on in First and Second\\?\\s+Anyone in two of these maps could tell they are yours\\.`),
  );
  assert.equal(await second.isExisting(), false, "the question replaces the switch");
  const verb = await question.$("button=Switch on");
  assert.doesNotMatch((await verb.getAttribute("class")) ?? "", /danger|primary/, "Switch on is plain");
  await app.shot("shared-character-question");

  await verb.click();
  await question.waitForExist({ reverse: true, timeout: WRITE_TIMEOUT });
  // The switch is back in its place: a new element.
  second = await mapSwitch(await row(panel, NAME), "Second");
  await browser.waitUntil(async () => second.isSelected(), {
    timeout: WRITE_TIMEOUT,
    timeoutMsg: "the switch never came on",
  });

  // Asked once only: off and on again doesn't ask.
  await pressSwitch(second);
  await browser.waitUntil(async () => !(await second.isSelected()), {
    timeout: WRITE_TIMEOUT,
    timeoutMsg: "the switch never went off",
  });
  await pressSwitch(second);
  await browser.waitUntil(async () => second.isSelected(), {
    timeout: WRITE_TIMEOUT,
    timeoutMsg: "the switch never came on again",
  });
  assert.equal(await question.isExisting(), false, "not asked a second time");
  await app.shot("shared");
});

/** Whether `element` has focus. */
async function focused(browser, element) {
  return browser.execute((el) => el === document.activeElement, element);
}

async function waitForFocus(browser, element, what) {
  await browser.waitUntil(() => focused(browser, element), {
    timeout: 5000,
    timeoutMsg: `focus never went to ${what}`,
  });
}

const OTHER = 90000002;
const OTHER_NAME = "Other Pilot";

appTest("Log out… asks on its row, and focus moves on after it", "characters-logout", async (app, browser) => {
  await createMap(browser, "First");
  let panel = await openCharacters(browser);
  for (const [id, name] of [
    [PILOT, NAME],
    [OTHER, OTHER_NAME],
  ]) {
    await app.eve.putCharacter(id, JITA);
    await app.eve.willLogIn(id, name);
    await (await panel.$("button=Log in a character")).click();
    await (await row(panel, name)).waitForDisplayed({ timeoutMsg: `${name} never showed up` });
    await waitForText(browser, await (await row(panel, name)).$(".status"), /^Logged in$/);
  }
  const first = await panel.$("ul > li");
  const firstName = (await (await first.$(".name")).getText()).trim();
  const otherName = firstName === NAME ? OTHER_NAME : NAME;

  // Log out… is danger and asks in its place, with Cancel focused.
  const logOut = await first.$("button=Log out…");
  assert.match(await logOut.getAttribute("class"), /danger/, "Log out… is danger");
  await browser.execute((el) => el.focus(), logOut);
  await browser.keys("Enter");
  let question = await first.$("[role=group]");
  await question.waitForDisplayed({ timeoutMsg: "Log out… didn't ask" });
  assert.match(
    await question.getText(),
    new RegExp(`Log out ${firstName}\\?\\s+You'll need to log in through EVE again to use it\\.`),
  );
  assert.match(await (await question.$("button=Log out")).getAttribute("class"), /danger/, "Log out is danger");
  await waitForFocus(browser, await question.$("button=Cancel"), "Cancel");
  await app.shot("logout-question");

  // Esc cancels it: focus goes back to Log out….
  await browser.keys("Escape");
  await question.waitForExist({ reverse: true });
  await waitForFocus(browser, await first.$("button=Log out…"), "Log out… after Esc");

  // Closing the menu cancels a question open in it.
  await browser.keys("Enter");
  await (await first.$("[role=group]")).waitForDisplayed();
  const toggle = await browser.$("//button[starts-with(normalize-space(.), 'Characters')]");
  await toggle.click();
  await browser.waitUntil(async () => (await toggle.getAttribute("aria-expanded")) === "false");
  panel = await openCharacters(browser);
  await (await row(panel, firstName)).waitForDisplayed();
  assert.equal(await (await panel.$("[role=group]")).isExisting(), false, "no question survived");

  // Logging out moves focus to the next row.
  await browser.execute((el) => el.focus(), await (await row(panel, firstName)).$("button=Log out…"));
  await browser.keys("Enter");
  question = await (await row(panel, firstName)).$("[role=group]");
  await waitForFocus(browser, await question.$("button=Cancel"), "Cancel");
  await browser.keys("Tab");
  await browser.keys("Enter");
  await (await row(panel, firstName)).waitForExist({ reverse: true, timeout: WRITE_TIMEOUT, timeoutMsg: `${firstName} was never logged out` });
  await waitForFocus(browser, await row(panel, otherName), "the next row");

  // With no next row, focus goes to "Log in a character". By mouse this
  // time: WebKit leaves focus on body after a press, and focus still moves.
  await pressesLikeMacWebKit(browser);
  await (await (await row(panel, otherName)).$("button=Log out…")).click();
  question = await (await row(panel, otherName)).$("[role=group]");
  await question.waitForDisplayed();
  await (await question.$("button=Log out")).click();
  await (await row(panel, otherName)).waitForExist({ reverse: true, timeout: WRITE_TIMEOUT, timeoutMsg: `${otherName} was never logged out` });
  await waitForFocus(browser, await panel.$("button=Log in a character"), "Log in a character");
  await app.shot("logged-out");
});
