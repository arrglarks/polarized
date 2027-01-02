// #45 and #46: logging a character in through (fake) EVE SSO, and the
// one-time question before a character is shared by two maps. #331: the
// menu's questions ask in their control's place, and Log out… asks first.
// #803: the menu shows a character at a time, and its button's colour says
// how all of them are.

import { push } from "../lib/corners.js";
import { appTest } from "../lib/harness.js";
import {
  assert,
  charactersButton,
  closeCharacters,
  createMap,
  cutOff,
  groupValues,
  openCharacters,
  pressesLikeMacWebKit,
  pressSwitch,
  resize,
  restoringSettings,
  setTextSize,
  showCharacter as row,
  waitForCharacters,
  waitForGone,
  waitForSwitcher,
  waitForText,
  waitUntil,
  WRITE_TIMEOUT,
} from "../lib/ui.js";

const PILOT = 90000001;
const NAME = "Test Pilot";
const JITA = 30000142;

/** The character's switch for map `map`. */
function mapSwitch(character, map) {
  return character.$(`.//label[normalize-space(.)="${map}"]/input`);
}

appTest("a character logs in and asks before being shared by two maps", "characters", async (app, browser) => {
  await createMap(browser, "First");
  await app.eve.putCharacter(PILOT, JITA);
  await app.eve.willLogIn(PILOT, NAME);

  let panel = await openCharacters(browser);
  await (await panel.$("button=Log in a character")).click();
  const pilot = await row(panel, NAME);
  assert.equal(await (await panel.$("nav, .groups")).isExisting(), false, "one character needs no list");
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
  // The question asks in the switch's place.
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
const THIRD = 90000003;
const THIRD_NAME = "Third Pilot";

/** Logs `characters` in, each `[id, name]`, in the (open) `panel`. */
async function logInAll(app, browser, panel, characters) {
  for (const [id, name] of characters) {
    await app.eve.putCharacter(id, JITA);
    await app.eve.willLogIn(id, name);
    await (await panel.$("button=Log in a character")).click();
    // It is picked by itself: nothing here clicks it.
    await (await panel.$(`.picked[aria-label="${name}"]`)).waitForDisplayed({
      timeout: WRITE_TIMEOUT,
      timeoutMsg: `${name} was never shown once logged in`,
    });
    await waitForText(browser, await (await row(panel, name)).$(".status"), /^Logged in$/);
  }
}

/** The list's button for `name`. */
const inList = (panel, name) => panel.$(`.//nav//button[starts-with(normalize-space(.), "${name}")]`);

appTest("Log out… asks in its place, and focus moves on after it", "characters-logout", async (app, browser) => {
  await createMap(browser, "First");
  let panel = await openCharacters(browser);
  // Listed by name: Other, Test, Third.
  await logInAll(app, browser, panel, [
    [PILOT, NAME],
    [OTHER, OTHER_NAME],
    [THIRD, THIRD_NAME],
  ]);

  // Log out… is danger and asks in its place, with Cancel focused.
  let shown = await row(panel, OTHER_NAME);
  const logOut = await shown.$("button=Log out…");
  assert.match(await logOut.getAttribute("class"), /danger/, "Log out… is danger");
  await browser.execute((el) => el.focus(), logOut);
  await browser.keys("Enter");
  let question = await shown.$("[role=group]");
  await question.waitForDisplayed({ timeoutMsg: "Log out… didn't ask" });
  assert.match(
    await question.getText(),
    new RegExp(`Log out ${OTHER_NAME}\\?\\s+You'll need to log in through EVE again to use it\\.`),
  );
  assert.match(await (await question.$("button=Log out")).getAttribute("class"), /danger/, "Log out is danger");
  await waitForFocus(browser, await question.$("button=Cancel"), "Cancel");
  await app.shot("logout-question");

  // Esc cancels it: focus goes back to Log out….
  await browser.keys("Escape");
  await question.waitForExist({ reverse: true });
  await waitForFocus(browser, await shown.$("button=Log out…"), "Log out… after Esc");

  // Another character shows meanwhile, and the question is still there.
  await browser.keys("Enter");
  await (await shown.$("[role=group]")).waitForDisplayed();
  await (await inList(panel, NAME)).click();
  await (await panel.$(`.picked[aria-label="${NAME}"]`)).waitForDisplayed();
  assert.equal(await (await (await row(panel, NAME)).$("[role=group]")).isExisting(), false, "asked about another");
  shown = await row(panel, OTHER_NAME);
  assert.ok(await (await shown.$("[role=group]")).isDisplayed(), "the question is gone");

  // Closing the menu cancels a question open in it. It opens again on the
  // character picked last.
  await closeCharacters(browser);
  await waitForGone(browser, ".characters-panel");
  panel = await openCharacters(browser);
  await (await panel.$(`.picked[aria-label="${OTHER_NAME}"]`)).waitForDisplayed();
  assert.equal(await (await panel.$(".character [role=group]")).isExisting(), false, "no question survived");

  // Logging out shows the next character, with focus on it in the list.
  const logOutShown = async (name) => {
    await browser.execute((el) => el.focus(), await (await row(panel, name)).$("button=Log out…"));
    await browser.keys("Enter");
    question = await (await row(panel, name)).$("[role=group]");
    await waitForFocus(browser, await question.$("button=Cancel"), "Cancel");
    await browser.keys("Tab");
    await browser.keys("Enter");
    await waitForGone(browser, `.characters-panel .picked[aria-label="${name}"]`, {
      timeout: WRITE_TIMEOUT,
      timeoutMsg: `${name} was never logged out`,
    });
  };
  await logOutShown(OTHER_NAME);
  await (await panel.$(`.picked[aria-label="${NAME}"]`)).waitForDisplayed();
  await waitForFocus(browser, await inList(panel, NAME), "the next character");

  // The last one in the list has none after it: the one before it shows. It
  // is the only one left, so there is no list, and focus goes to "Log in a
  // character".
  await logOutShown(THIRD_NAME);
  await (await panel.$(`.picked[aria-label="${NAME}"]`)).waitForDisplayed();
  assert.equal(await (await panel.$("nav")).isExisting(), false, "a list of one");
  await waitForFocus(browser, await panel.$("button=Log in a character"), "Log in a character");

  // So does it without any. By mouse this time: WebKit leaves focus on body
  // after a press, and focus still moves.
  await pressesLikeMacWebKit(browser);
  await (await (await row(panel, NAME)).$("button=Log out…")).click();
  question = await (await row(panel, NAME)).$("[role=group]");
  await question.waitForDisplayed();
  await (await question.$("button=Log out")).click();
  await waitForText(browser, panel, /Log in your EVE characters so their jumps can be mapped\./, WRITE_TIMEOUT);
  await waitForFocus(browser, await panel.$("button=Log in a character"), "Log in a character");
  await app.shot("logged-out");
});

appTest("the menu is used by keyboard, a character at a time", "characters-keyboard", async (app, browser) => {
  await createMap(browser, "First");
  let panel = await openCharacters(browser);
  await logInAll(app, browser, panel, [
    [PILOT, NAME],
    [OTHER, OTHER_NAME],
  ]);
  // The list makes the menu wider, and it is still in the window.
  assert.deepEqual(await cutOff(browser), []);
  await closeCharacters(browser);
  // Each was switched on for the only map as it logged in.
  const both = ["Other Pilot: Logged in, 1 map", "Test Pilot: Logged in, 1 map"];
  let listed;
  await browser.execute((el) => el.focus(), await charactersButton(browser));
  await browser.keys("Enter");
  panel = await openCharacters(browser);
  await waitUntil(
    browser,
    async () => {
      listed = await groupValues(browser, ".characters-panel");
      return listed.join() === both.join();
    },
    () => `the list never was ${both}; last: ${listed}`,
    { timeout: WRITE_TIMEOUT },
  );
  await app.shot("list");

  // Tab goes through the list, "Log in a character", then the details.
  await browser.keys("Tab");
  await waitForFocus(browser, await inList(panel, OTHER_NAME), "the first character");
  await browser.keys("Tab");
  await browser.keys("Enter");
  await (await panel.$(`.picked[aria-label="${NAME}"]`)).waitForDisplayed();
  await waitForFocus(browser, await inList(panel, NAME), "the one picked");
  await browser.keys("Tab");
  await waitForFocus(browser, await panel.$("button=Log in a character"), "Log in a character");
  await browser.keys("Tab");
  await waitForFocus(browser, await mapSwitch(await row(panel, NAME), "First"), "its first switch");
  // What others see of it is folded in under the switch.
  await browser.keys("Tab");
  const others = await (await row(panel, NAME)).$("button*=Others see");
  await waitForFocus(browser, others, "what others see");
  await browser.keys("Enter");
  await (await (await row(panel, NAME)).$("label*=Location")).waitForDisplayed();
  await app.shot("others-see");

  // Picking a character is no layer: Esc closes the menu.
  await browser.keys("Escape");
  await waitForGone(browser, ".characters-panel");
  await waitForFocus(browser, await charactersButton(browser), "the button");
});

appTest("the button says how long EVE's servers have been gone", "characters-outage", async (app, browser) => {
  await createMap(browser, "First");
  await waitForCharacters(browser, "trouble", /^nobody is logged in$/);
  const panel = await openCharacters(browser);
  await logInAll(app, browser, panel, [[PILOT, NAME]]);
  await waitForCharacters(browser, "ok", /^everything is fine$/);
  assert.equal(await (await charactersButton(browser)).getText(), "", "the button has text");

  // Switched off, nothing of it is mapped into the active map.
  await pressSwitch(await mapSwitch(await row(panel, NAME), "First"));
  await waitForCharacters(browser, "trouble", /^no character on for First$/);
  await waitForText(browser, panel, /^None of your characters is switched on for First, so their jumps aren't mapped there\./);
  await pressSwitch(await mapSwitch(await row(panel, NAME), "First"));
  await waitForCharacters(browser, "ok", /^everything is fine$/);

  await app.eve.setCharactersDown(true);
  await waitForCharacters(browser, "trouble", /^EVE servers didn't answer, trying again$/);
  await waitForText(browser, await (await row(panel, NAME)).$(".status"), /^EVE servers didn't answer, trying again/);
  await app.shot("orange");

  // Five minutes later, by the page's clock: no push says so.
  await browser.execute(() => {
    const now = Date.now;
    window.realNow = now;
    Date.now = () => now() + 5 * 60_000;
  });
  await waitForCharacters(browser, "failed", /^EVE servers not reached for 5 min$/);
  await app.shot("red");

  // Rust asks again within a minute.
  await app.eve.setCharactersDown(false);
  await waitForCharacters(browser, "ok", /^everything is fine$/, 90000);
  await browser.execute(() => (Date.now = window.realNow));
  await app.shot("green");
});

appTest("a question for a character that isn't showing waits for it", "characters-question-waits", async (app, browser) => {
  await createMap(browser, "First");
  const panel = await openCharacters(browser);
  await logInAll(app, browser, panel, [
    [PILOT, NAME],
    [OTHER, OTHER_NAME],
  ]);
  await closeCharacters(browser);
  await createMap(browser, "Second");
  await waitForSwitcher(browser, ["First", "Second"], "Second");
  const menu = await openCharacters(browser);

  // Rust's answer, which is a question, comes once another character shows.
  await browser.execute(() => {
    const { callbacks } = window.__TAURI_INTERNALS__;
    callbacks.get = (id) => {
      const answer = Map.prototype.get.call(callbacks, id);
      return (data) => {
        if (data?.kind === "NeedsConfirmation") window.answerSwitch = () => answer(data);
        else answer?.(data);
      };
    };
  });
  await pressSwitch(await mapSwitch(await row(menu, NAME), "Second"));
  const other = await row(menu, OTHER_NAME);
  await (await other.$("button=Log out…")).click();
  const shown = await other.$("[role=group]");
  await shown.waitForDisplayed({ timeoutMsg: "Log out… didn't ask" });
  await browser.waitUntil(() => browser.execute(() => typeof window.answerSwitch === "function"), {
    timeout: WRITE_TIMEOUT,
    timeoutMsg: "the switch was never answered",
  });
  await browser.execute(() => window.answerSwitch());

  // The list says so, and the question that shows stays.
  let listed;
  await waitUntil(
    browser,
    async () => {
      listed = await groupValues(browser, ".characters-panel");
      return listed.includes(`${NAME}: Needs an answer`);
    },
    () => `the list never said that ${NAME} asks; last: ${listed}`,
    { timeout: 5000 },
  );
  assert.ok(await shown.isDisplayed(), "the question that showed is gone");
  await app.shot("waits");

  const question = await (await row(menu, NAME)).$("[role=group]");
  await question.waitForDisplayed({ timeoutMsg: "the question never showed" });
  assert.match(await question.getText(), new RegExp(`Switch ${NAME} on in First and Second`));
  await waitForFocus(browser, await question.$("button=Cancel"), "Cancel");
});

/** Pushes `characters` and the login `phase` as Rust does, until Rust's own
 * next push. Fields left out are those of a character that is fine. */
async function pushCharacters(browser, characters, phase = null) {
  await push(browser, "characters", {
    characters: characters.map((c, i) => ({
      character_id: PILOT + i,
      status: { kind: "Ok" },
      switches: [],
      needs_login_for_gating: false,
      jump_source: null,
      ...c,
    })),
    login: phase,
    gated_maps_without_character: [],
  });
}

appTest("a login in the browser can be cancelled whichever character shows", "characters-login", async (app, browser) => {
  await createMap(browser, "First");
  const panel = await openCharacters(browser);
  const both = [{ name: NAME }, { name: OTHER_NAME }];
  await pushCharacters(browser, both, "WaitingForBrowser");
  for (const name of [NAME, OTHER_NAME]) {
    await row(panel, name);
    assert.ok(await (await panel.$("button=Waiting for the browser…")).isDisplayed(), `no progress with ${name}`);
    assert.ok(await (await panel.$("button=Cancel")).isDisplayed(), `no Cancel with ${name}`);
  }
  assert.deepEqual(await cutOff(browser), []);
  await app.shot("waiting");

  // Once it has ended, focus goes from Cancel to the button beside it.
  await browser.execute((el) => el.focus(), await panel.$("button=Cancel"));
  await pushCharacters(browser, both);
  const logIn = await panel.$("button=Log in a character");
  await logIn.waitForDisplayed();
  await waitForFocus(browser, logIn, "Log in a character");
});

appTest("at 200% in the smallest window, warnings leave the picked character in sight", "characters-narrow", async (app, browser) => {
  await restoringSettings(app, async () => {
    await createMap(browser, "A map with quite a long name, as an alliance might give it");
    await resize(browser, 640, 480);
    await setTextSize(browser, 200);
    const panel = await openCharacters(browser);
    const since = Date.now() - 12 * 60_000;
    const retry_at = Date.now() + 60_000;
    await pushCharacters(browser, [
      { name: NAME },
      { name: OTHER_NAME, status: { kind: "TokenExpired" } },
      { name: THIRD_NAME, status: { kind: "EsiError", since, retry_at } },
    ]);
    const shown = await row(panel, NAME);
    const summary = await panel.$("summary");
    assert.equal(await summary.getText(), "3 need attention");
    await app.shot("summed-up");
    assert.deepEqual(await cutOff(browser), []);
    const { bottom, scrolled } = await browser.execute(
      (status, panel) => ({ bottom: status.getBoundingClientRect().bottom, scrolled: panel.scrollTop }),
      await shown.$(".status"),
      panel,
    );
    assert.equal(scrolled, 0);
    assert.ok(bottom <= 480, `its status is down to ${bottom}`);

    await summary.click();
    await waitForText(browser, panel, /Other Pilot: Login expired\s*Third Pilot: EVE servers not reached for 12 min/);
    assert.match(await panel.getText(), /None of your characters is switched on for A map with quite a long name/);
    assert.deepEqual(await cutOff(browser), []);
    await app.shot("spelled-out");

    // Each of them can be read, and reached, in the select.
    await waitForText(browser, await (await row(panel, OTHER_NAME)).$(".status"), /^Login expired: log in again$/);
    assert.ok(await (await (await row(panel, OTHER_NAME)).$("button=Log in again")).isExisting());
    assert.deepEqual(await cutOff(browser), []);
    await app.shot("expired");
  });
});
