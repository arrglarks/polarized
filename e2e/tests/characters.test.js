// #45 and #46: logging a character in through (fake) EVE SSO, and the
// one-time question before a character is shared by two maps.

import { appTest } from "../lib/harness.js";
import { assert, createMap, openCharacters, waitForSwitcher, waitForText } from "../lib/ui.js";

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
    timeoutMsg: "the character was never switched on in the active map",
  });
  await app.shot("logged-in");

  // A new map leaves the character off, since it's on in another map.
  await createMap(browser, "Second");
  await waitForSwitcher(browser, ["First", "Second"], "Second");
  panel = await openCharacters(browser);
  const second = await mapSwitch(await row(panel, NAME), "Second");
  await second.waitForExist();
  assert.equal(await second.isSelected(), false, "off in the new map");

  await second.click();
  const question = await panel.$("[role=alertdialog]");
  await question.waitForDisplayed({ timeoutMsg: "switching on in a second map didn't ask" });
  assert.match(await question.getText(), new RegExp(`Switch ${NAME} on in First and Second\\?`));
  assert.equal(await second.isSelected(), false, "still off while asking");
  await app.shot("shared-character-question");

  await (await question.$("button=Switch on")).click();
  await browser.waitUntil(async () => second.isSelected(), {
    timeoutMsg: "the switch never came on",
  });
  await question.waitForExist({ reverse: true });

  // Asked once only: off and on again doesn't ask.
  await second.click();
  await browser.waitUntil(async () => !(await second.isSelected()), {
    timeoutMsg: "the switch never went off",
  });
  await second.click();
  await browser.waitUntil(async () => second.isSelected(), {
    timeoutMsg: "the switch never came on again",
  });
  assert.equal(await question.isExisting(), false, "not asked a second time");
  await app.shot("shared");
});
