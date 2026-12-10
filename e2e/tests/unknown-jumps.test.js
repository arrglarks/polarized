// #106 and #109: a character's jump (from fake ESI) through the only
// unknown system that could be the hole resolves it: the connection is
// keyed by its signature and the ghost goes. With several candidates the
// plain connection is mapped at once, and a prompt that blocks nothing
// asks which signature it was; picking one claims it.

import { appTest } from "../lib/harness.js";
import { paste, wormholeScan } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  connection,
  createMap,
  fitView,
  openCharacters,
  signatureRow,
  waitForCard,
  waitForConnection,
  waitForGhosts,
  waitForNotice,
  waitForText,
} from "../lib/ui.js";

const PILOT = 90000106;
const NAME = "Hole Pilot";
const JITA = 30000142;
const J214534 = 31000100;
const J120335 = 31000200;

/** The prompt asking `question`. */
function prompt(browser, question) {
  return browser.$(`//section[contains(@class, "prompt")][.//strong[normalize-space(.)="${question}"]]`);
}

appTest("a jump resolves its only candidate, or asks which signature", "unknown-jumps", async (app, browser) => {
  await createMap(browser, "Jumps");
  await addHome(browser, "Jita", JITA);
  await (await card(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita']")).waitForDisplayed();
  await paste(browser, wormholeScan("ABC-123"));
  await waitForNotice(browser, "Scan pasted into Jita: 1 added");

  await app.eve.putCharacter(PILOT, JITA);
  await app.eve.willLogIn(PILOT, NAME);
  const characters = await openCharacters(browser);
  await (await characters.$("button=Log in a character")).click();
  await waitForText(browser, characters, new RegExp(`${NAME}\\s+Logged in`));
  await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();
  await waitForText(browser, await (await card(browser, JITA)).$(".characters"), new RegExp(`^${NAME}`), 20000);

  // One candidate: the jump resolves ABC-123, with no prompt.
  await app.eve.putCharacter(PILOT, J214534);
  await waitForConnection(browser, JITA, J214534, {
    via: { system: JITA, sig: "ABC-123" },
    timeout: 20000,
    timeoutMsg: "the jump never resolved ABC-123",
  });
  await waitForCard(browser, J214534);
  await waitForGhosts(browser, []);
  assert.equal(await (await connection(browser, JITA, J214534)).isExisting(), false, "no plain connection");
  assert.equal(await (await browser.$(".prompt")).isExisting(), false, "no prompt");
  await fitView(browser);
  await app.shot("resolved");

  // Two candidates in J214534 (the selection followed the character).
  await (await browser.$("aside[aria-label='System J214534']")).waitForDisplayed();
  await paste(browser, wormholeScan("DEF-456", "GHI-789"));
  await waitForNotice(browser, "Scan pasted into J214534: 2 added");
  await app.eve.putCharacter(PILOT, J120335);
  await waitForConnection(browser, J214534, J120335, {
    timeout: 20000,
    timeoutMsg: "the second jump was never mapped",
  });
  const asking = await prompt(browser, "Which signature did you jump through?");
  await asking.waitForDisplayed();
  assert.match(await asking.getText(), /In J214534/);
  await waitForGhosts(browser, [`${J214534}/DEF-456`, `${J214534}/GHI-789`]);
  await fitView(browser);
  await app.shot("which-signature");

  await (await asking.$("button=GHI-789")).click();
  await asking.waitForExist({ reverse: true, timeoutMsg: "the prompt stayed after the pick" });
  await waitForGhosts(browser, [`${J214534}/DEF-456`]);
  await (await card(browser, J214534)).click();
  await (await browser.$("aside[aria-label='System J214534']")).waitForDisplayed();
  await waitForText(browser, await signatureRow(browser, "GHI-789"), /→ J120335/);
  await app.shot("claimed");
});
