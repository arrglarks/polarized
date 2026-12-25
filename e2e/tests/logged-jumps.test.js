// #545: a jump the EVE client writes to the character's Local chat log is
// mapped, and the character and the selected system follow, before ESI has
// seen any of it (S114 of #541).

import { logInToEve } from "../lib/eve-logs.js";
import { appTest } from "../lib/harness.js";
import {
  addHome,
  createMap,
  openCharacters,
  waitForCharacterOn,
  waitForConnection,
  waitForText,
} from "../lib/ui.js";

const PILOT = { id: 90000012, name: "Fast Pilot" };
const JITA = 30000142;
const J214534 = { id: 31000100, name: "J214534" };
const J120335 = { id: 31000200, name: "J120335" };

appTest(
  "a jump in the Local chat log is mapped while ESI still names the old system",
  "logged-jumps",
  async (app, browser) => {
    await createMap(browser, "Logs");
    await addHome(browser, J214534.name, J214534.id);
    await app.eve.putCharacter(PILOT.id, JITA);
    await app.eve.willLogIn(PILOT.id, PILOT.name);
    const panel = await openCharacters(browser);
    await (await panel.$("button=Log in a character")).click();
    await waitForText(browser, panel, /Fast Pilot\s+Logged in/);
    await (await browser.$("//button[starts-with(normalize-space(.), 'Characters')]")).click();

    const log = await logInToEve(app, browser, PILOT, J214534);
    await app.eve.putCharacter(PILOT.id, J214534.id);

    log.arrive(J120335.name);
    await waitForConnection(browser, J214534.id, J120335.id);
    await waitForCharacterOn(browser, J120335.id, J120335.name, PILOT.name);
    await app.shot("jumped-into-j120335");
  },
  { eveLogs: true },
);
