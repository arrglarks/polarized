// #336: a connection's Seen in game buttons sit under a "Report" label, with
// Collapsed as danger. Collapsed and the mass reports get an undo toast, and
// undoing Collapsed brings back the line's size and the Seen in game section.
// #587: Clear mass takes a mass report back, with no toast, and hands its
// focus on, as Clear EOL does.

import { appTest } from "../lib/harness.js";
import {
  assert,
  clickConnection,
  createMap,
  fitView,
  panel,
  searchAndPick,
  waitForCard,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
// A C2 whose static is a B274 to high-sec (#261).
const J164417 = 31000355;

appTest("Collapsed is reported under Report and undone from its toast", "seen-in-game", async (app, browser) => {
  await createMap(browser, "Holes");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  await searchAndPick(browser, "Connect to a system", "J164417", await panel(browser));
  await waitForCard(browser, J164417);
  await fitView(browser);

  await clickConnection(browser, JITA, J164417);
  const connectionPanel = await browser.$("aside[aria-label='Connection Jita to J164417']");
  await connectionPanel.waitForDisplayed();
  const end = await connectionPanel.$("//section[h3[normalize-space(.)='In J164417']]");
  await (await end.$(".//label[contains(., 'Type')]/input")).setValue("B274");
  await browser.keys("Enter");
  const label = await browser.$(".connection-label");
  await label.waitForExist({ timeoutMsg: "the line's size didn't appear" });
  await waitForText(browser, label, /^L$/);

  // The report buttons are a group named "Report"; Collapsed is danger.
  const report = await connectionPanel.$("[role=group][aria-labelledby]");
  await report.waitForDisplayed();
  const named = await browser.execute(
    (el) => document.getElementById(el.getAttribute("aria-labelledby"))?.textContent,
    report,
  );
  assert.equal(named, "Report");
  const collapsed = await report.$("button=Collapsed");
  assert.match(await collapsed.getAttribute("class"), /\bdanger\b/);
  // Nothing reported yet, so nothing to clear.
  assert.equal(await (await connectionPanel.$("button=Clear EOL")).isExisting(), false);
  assert.equal(await (await connectionPanel.$("button=Clear mass")).isExisting(), false);

  // A mass report offers its undo.
  await (await report.$("button=Mass critical")).click();
  const toast = await browser.$(".toast");
  await toast.waitForDisplayed();
  await waitForText(browser, toast, /Reported Jita → J164417 mass critical/);
  // The status line fills in apart from the toast, and moves the buttons:
  // click once it has (#666).
  const status = await connectionPanel.$("[role=status]");
  await waitForText(browser, status, /^crit$/);

  // Collapsed replaces it: the size and Seen in game go.
  await collapsed.click();
  await waitForText(browser, toast, /Marked Jita → J164417 collapsed/);
  await browser.waitUntil(
    async () => !(await (await connectionPanel.$("h3=Seen in game")).isExisting()),
    { timeoutMsg: "Seen in game stayed on a collapsed connection" },
  );
  await waitForText(browser, await browser.$(".connection-label"), /^collapsed$/);
  await app.shot("collapsed");

  // Undo brings both back.
  await (await toast.$("button=Undo")).click();
  await toast.waitForExist({ reverse: true });
  await (await connectionPanel.$("h3=Seen in game")).waitForDisplayed({
    timeoutMsg: "Undo didn't bring back Seen in game",
  });
  // The line's label is drawn anew, with its size and the mass report:
  // find it afresh each time.
  await browser.waitUntil(
    async () => (await (await browser.$(".connection-label")).getText()) === "L · crit",
    { timeoutMsg: "the line's size and mass report didn't come back" },
  );
  assert.match(await connectionPanel.getText(), /Mass critical reported/);
  await app.shot("collapsed-undone");

  // Clear mass takes the report off the line and the panel, and goes itself.
  await (await connectionPanel.$("button=Clear mass")).click();
  await browser.waitUntil(
    async () => (await (await browser.$(".connection-label")).getText()) === "L",
    { timeoutMsg: "the line still shows the mass report" },
  );
  await (await connectionPanel.$("button=Clear mass")).waitForExist({ reverse: true });
  assert.doesNotMatch(await connectionPanel.getText(), /Mass critical reported/);
  assert.equal(await toast.isExisting(), false, "clearing has no undo toast");
  // Its focus goes to the first mass button, never to the page's body.
  await browser.waitUntil(
    () => browser.execute(() => document.activeElement?.textContent === "Mass reduced"),
    { timeoutMsg: "focus didn't go to Mass reduced" },
  );
  await app.shot("mass-cleared");

  // Clear EOL does the same, with the first EOL button.
  await (await connectionPanel.$("button=EOL 1h")).click();
  const clearEol = await connectionPanel.$("button=Clear EOL");
  await clearEol.waitForDisplayed();
  // The status line can show a moment later, and moves the buttons (#666).
  await waitForText(browser, status, /^EOL · /);
  await clearEol.click();
  await clearEol.waitForExist({ reverse: true });
  await browser.waitUntil(
    () => browser.execute(() => document.activeElement?.textContent === "EOL 4h"),
    { timeoutMsg: "focus didn't go to EOL 4h" },
  );
});
