// #552: a jump into known space may be a respawn, so it is held until ESI
// settles it. A scan pasted meanwhile waits, and goes into the new system
// (S115 of #541).

import { logInToEve } from "../lib/eve-logs.js";
import { appTest } from "../lib/harness.js";
import { paste } from "../lib/scans.js";
import {
  addHome,
  assert,
  card,
  createMap,
  openCharacters,
  waitForCharacterOn,
  waitForConnection,
  waitForNotice,
  waitForText,
} from "../lib/ui.js";

const PILOT = { id: 90000013, name: "Held Pilot" };
const JITA = { id: 30000142, name: "Jita" };
const AMARR = 30002187;
const J214534 = { id: 31000100, name: "J214534" };

/** No wormhole, as the jump would resolve that in the system it leaves. */
const SCAN =
  "DEF-456\tCosmic Signature\t\t\t12.5%\t18.04 AU\n" +
  "GHI-789\tCosmic Signature\t\t\t8.0%\t3.71 AU\n";

appTest(
  "a scan pasted while a jump is held goes into the new system once ESI settles it",
  "waiting-scans",
  async (app, browser) => {
    await createMap(browser, "Logs");
    await addHome(browser, J214534.name, J214534.id);
    await app.eve.putCharacter(PILOT.id, AMARR);
    await app.eve.willLogIn(PILOT.id, PILOT.name);
    const panel = await openCharacters(browser);
    await (await panel.$("button=Log in a character")).click();
    await waitForText(browser, panel, /Held Pilot\s+Logged in/);
    await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();

    const log = await logInToEve(app, browser, PILOT, J214534);
    await app.eve.putCharacter(PILOT.id, J214534.id);
    await waitForCharacterOn(browser, J214534.id, J214534.name, PILOT.name);

    log.arrive(JITA.name);
    // Nothing shows that the jump is held, so paste until a scan waits. One
    // from before the app has read the line goes into the old system.
    await browser.waitUntil(
      async () => {
        await paste(browser, SCAN);
        return (await noticeTexts(browser)).includes(
          "Scan waiting: checking how Held Pilot got to Jita.",
        );
      },
      { interval: 500, timeoutMsg: "no scan ever waited" },
    );
    assert.ok(!(await (await card(browser, JITA.id)).isExisting()), "Jita is on the map already");
    const takesFocus = () => document.querySelector(".notices").contains(document.activeElement);
    assert.equal(await browser.execute(takesFocus), false, "the notice took focus");
    await app.shot("scan-waiting");

    await app.eve.putCharacter(PILOT.id, JITA.id);
    // First, as this notice goes by itself.
    await waitForNotice(browser, "Scan pasted into Jita: 2 added", 20000);
    await waitForConnection(browser, J214534.id, JITA.id);
    await waitForCharacterOn(browser, JITA.id, JITA.name, PILOT.name);
    const signatures = await browser.$(
      "aside[aria-label='System Jita'] section[aria-label=Signatures]",
    );
    await waitForText(browser, signatures, /Signatures \(2\)/);
    await app.shot("scan-in-jita");
  },
  { eveLogs: true },
);

/** The text of every notice shown (asking the page, as `waitForConnection` does). */
function noticeTexts(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll(".notices li span")].map((n) => n.textContent.trim()),
  );
}
