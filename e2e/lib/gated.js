// Gated maps (ADR 0014) in WebDriver terms: the characters and
// corporations the fake EVE knows, creating a gated map with the policy
// picker, logging characters in, and switching them on with their gate
// login. Selectors follow what is on screen, as in `ui.js`.

import {
  addHome,
  assert,
  closeMapMenu,
  openCharacters,
  openJoin,
  openMapMenu,
  pressMapButton,
  waitForSwitcher,
  waitForText,
  waitForTor,
  waitUntil,
} from "./ui.js";

const JITA = 30000142;

/** The allowed corp. */
export const DWELLERS = { id: 98000001, name: "Hole Dwellers" };
/** A corp outside every policy here. */
export const OUTSIDERS = { id: 98000002, name: "Outsiders Inc" };
/** A corp and an alliance with one exact name. */
export const HOLES_CORP = { id: 98000003, name: "Holes" };
export const HOLES_ALLIANCE = { id: 99000002, name: "Holes" };

/** A's character, in the allowed corp. */
export const ARR = { id: 2112000001, name: "Arr Glarks", corp: DWELLERS };
/** B's character, in the allowed corp. */
export const BEE = { id: 2112000002, name: "Bee Keeper", corp: DWELLERS };
/** C's character, in the allowed corp. */
export const CEE = { id: 2112000004, name: "Cee Farer", corp: DWELLERS };
/** A character outside the allowed corp. */
export const SCOUT = { id: 2112000003, name: "Scout Outside", corp: OUTSIDERS };

/**
 * Tells every fake on `app`'s test network who the characters, corps and
 * alliances above are.
 */
export async function setUpEve(app) {
  for (const corp of [DWELLERS, OUTSIDERS, HOLES_CORP]) {
    await app.eve.setName(corp.id, "corporation", corp.name);
  }
  await app.eve.setName(HOLES_ALLIANCE.id, "alliance", HOLES_ALLIANCE.name);
  for (const character of [ARR, BEE, CEE, SCOUT]) {
    await app.eve.setName(character.id, "character", character.name);
    await app.eve.setAffiliation(character.id, character.corp.id);
  }
}

/** Opens the create dialog and picks "Only characters in these…". */
export async function openGatedCreate(browser, name) {
  await pressMapButton(browser, "Create a map…");
  const dialog = await browser.$("dialog[open]");
  const input = await dialog.$("input");
  await input.waitForDisplayed();
  await input.setValue(name);
  await (await dialog.$(".//label[contains(., 'Only characters in these')]")).click();
  await (await picker(dialog)).waitForDisplayed();
  return dialog;
}

/** The policy picker's name field in `dialog`. */
function picker(dialog) {
  return dialog.$('input[aria-label="Exact corp or alliance name"]');
}

/** Types an exact name into the policy picker and clicks Add. */
export async function lookUpName(dialog, name) {
  await (await picker(dialog)).setValue(name);
  await (await dialog.$("button=Add")).click();
}

/**
 * The policy picker's chips, as their text in lower case ("corp hole
 * dwellers"): the kind is shown in capitals.
 */
export async function chips(dialog) {
  const list = await dialog.$$('ul[aria-label="Allowed corps and alliances"] > li');
  const texts = [];
  for (const chip of list) {
    const text = (await chip.getText()).replace(/\s+/g, " ").replace(/\s*×$/, "");
    texts.push(text.trim().toLowerCase());
  }
  return texts;
}

/** Waits until the picker's chips are `want` (each "Corp Hole Dwellers", any case). */
export async function waitForChips(browser, dialog, want) {
  const wanted = want.map((w) => w.toLowerCase());
  let last = [];
  await waitUntil(
    browser,
    async () => {
      last = await chips(dialog);
      return JSON.stringify(last) === JSON.stringify(wanted);
    },
    () => `the picker's chips were never ${want}; last: ${last}`,
  );
}

/** Creates gated map `name` allowing the corps and alliances `exactNames` (each one match). */
export async function createGatedMap(browser, name, exactNames) {
  const dialog = await openGatedCreate(browser, name);
  for (const [i, exact] of exactNames.entries()) {
    await lookUpName(dialog, exact);
    await browser.waitUntil(async () => (await chips(dialog)).length === i + 1, {
      timeoutMsg: `${exact} was never added to the policy`,
    });
  }
  await (await dialog.$("button=Create")).click();
  await dialog.waitForExist({ reverse: true });
}

/** The characters panel's row for `name`. */
export function characterRow(panel, name) {
  return panel.$(`.//li[span[contains(@class, "name") and normalize-space(.)="${name}"]]`);
}

/** The row's switch for map `map` (a gated map's label also has 🔒 and a mark). */
export function mapSwitch(row, map) {
  return row.$(`.//label[contains(normalize-space(.), "${map}")]/input`);
}

/** The row's check mark for map `map`: "✓", "✗", "?" or "". */
export async function checkMark(row, map) {
  const mark = await row.$(`.//label[contains(normalize-space(.), "${map}")]/span[contains(@class, "check")]`);
  return (await mark.isExisting()) ? (await mark.getText()).trim() : "";
}

/** Waits until the row's check mark for `map` is `want`. */
export async function waitForCheckMark(browser, row, map, want) {
  let last = "";
  await waitUntil(
    browser,
    async () => {
      last = await checkMark(row, map);
      return last === want;
    },
    () => `the check mark for ${map} was never ${want}; last: "${last}"`,
  );
}

/** Closes the characters menu if it is open. */
export async function closeCharacters(browser) {
  const button = await browser.$("//button[starts-with(normalize-space(.), 'Characters')]");
  if ((await button.getAttribute("aria-expanded")) === "true") await button.click();
}

/**
 * Logs `character` in through the fake SSO, and returns its row in the
 * (open) characters menu.
 */
export async function logIn(app, character) {
  const browser = app.browser;
  await app.eve.putCharacter(character.id, JITA);
  await app.eve.willLogIn(character.id, character.name);
  const panel = await openCharacters(browser);
  await (await panel.$("button=Log in a character")).click();
  const row = await characterRow(panel, character.name);
  await row.waitForDisplayed({ timeoutMsg: `${character.name} never showed up` });
  await waitForText(browser, await row.$(".status"), /^Logged in/);
  return row;
}

/**
 * The follow-up question on `row` whose verb is `verb` ("Switch on",
 * "Log in for gating", "Switch off", "Log out"). It sits in the place of
 * the control that started it.
 */
export function rowQuestion(row, verb) {
  return row.$(`.//div[@role="group"][.//button[normalize-space(.)="${verb}"]]`);
}

/**
 * Clicks `character`'s switch for `map` in the (open) characters `panel`.
 * If that asks, once, whether a character may be on in two maps, says yes.
 * `settled` is the element whose showing means the switch was answered.
 */
export async function clickSwitch(browser, panel, character, map, settled) {
  const row = await characterRow(panel, character.name);
  await (await mapSwitch(row, map)).click();
  const question = await rowQuestion(row, "Switch on");
  await browser.waitUntil(async () => (await question.isDisplayed()) || (await settled.isDisplayed()), {
    timeoutMsg: `switching ${character.name} on for ${map} was never answered`,
  });
  if (await question.isDisplayed()) {
    await (await question.$("button=Switch on")).click();
    await question.waitForExist({ reverse: true });
  }
}

/**
 * Switches `character` on for gated map `map` in the characters menu, going
 * through its gate login: the question on its row that asks for it, then
 * the login itself. Returns the row.
 */
export async function switchOnWithGateLogin(app, character, map) {
  const browser = app.browser;
  const panel = await openCharacters(browser);
  const row = await characterRow(panel, character.name);
  const box = await rowQuestion(row, "Log in for gating");
  await clickSwitch(browser, panel, character, map, box);
  await box.waitForDisplayed({ timeoutMsg: `switching ${character.name} on never asked for a gate login` });
  assert.match(await box.getText(), new RegExp(`Log in ${character.name} for gating on ${map}\\?`));
  assert.match(await box.getText(), new RegExp(`${character.name} passes\\. Members of ${map} check it themselves`));
  await app.eve.willLogIn(character.id, character.name);
  await (await box.$("button=Log in for gating")).click();
  // The question goes, and the switch is back in its place.
  await box.waitForExist({ reverse: true });
  const toggle = await mapSwitch(row, map);
  await browser.waitUntil(async () => toggle.isSelected(), {
    timeoutMsg: `${character.name} was never switched on for ${map}`,
  });
  await waitForText(browser, await row.$(".status"), /gate login ✓/);
  return row;
}

/** Copies an invite to the active map from its Map menu, and returns it. */
export async function copyInvite(app) {
  const menu = await openMapMenu(app.browser);
  await (await menu.$("button=Copy invite")).click();
  let invite = "";
  await app.browser.waitUntil(
    async () => {
      invite = await app.clipboardText();
      return /^polarized:[a-z2-7]+$/.test(invite);
    },
    { timeoutMsg: "the invite never reached the clipboard" },
  );
  await closeMapMenu(app.browser);
  return invite;
}

/** A peer's item in the open Network menu: the only one, or the first. */
export function peerItem(panel) {
  return panel.$(".peer-list > li");
}

/** The gate character lines of a peer item, as their text. */
export async function gateCharacters(item) {
  const lines = await item.$$("li.gate-character");
  const texts = [];
  for (const line of lines) texts.push((await line.getText()).replace(/\s+/g, " ").trim());
  return texts;
}

/**
 * A creates gated map `map` for Hole Dwellers with Jita on it, logs ARR in
 * and switches it on with its gate login, and returns an invite.
 */
export async function gatedMapWithArr(a, map) {
  const browser = a.browser;
  await createGatedMap(browser, map, [DWELLERS.name]);
  await waitForSwitcher(browser, [map], map);
  await addHome(browser, "Jita", JITA);
  await logIn(a, ARR);
  await switchOnWithGateLogin(a, ARR, map);
  await closeCharacters(browser);
  await waitForTor(browser);
  return copyInvite(a);
}

/** B pastes `invite` to `map` into the join dialog and joins; the map waits to arrive. */
export async function joinWith(b, invite, map) {
  const browser = b.browser;
  await waitForTor(browser);
  const dialog = await openJoin(browser);
  await (await dialog.$("textarea")).setValue(invite);
  await (await dialog.$("button=Join")).click();
  await dialog.waitForExist({ reverse: true });
  await (await browser.$(`h1=Waiting for “${map}” to arrive`)).waitForDisplayed();
}
