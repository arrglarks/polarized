// #554: the user chooses the folder of EVE's logs in Settings, is refused one
// without chat logs, and finds the choice again after a restart (S116 of
// #541). The dialog is the system's: its answer is preset here.

import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { appTest } from "../lib/harness.js";
import { assert, openSettingsGroup, waitForText, WRITE_TIMEOUT } from "../lib/ui.js";

appTest(
  "the chosen folder of EVE's logs is kept, whatever comes after",
  "log-folder",
  async (app, browser) => {
    const games = join(app.documents, "Games", "EVE");
    const logs = join(games, "logs");
    mkdirSync(join(logs, "Chatlogs"), { recursive: true });

    let group = await (await openSettingsGroup(browser, "EVE's logs")).$(".eve-logs");
    const press = async (label) => (await group.$(`button=${label}`)).click();
    /** Waits until the group says just `status` between its fixed text and `buttons`. */
    const says = (status, buttons) =>
      waitForText(browser, group, new RegExp(`third-party tools\\.\\s+${status}\\s+${buttons}$`), WRITE_TIMEOUT);
    const CHOSEN = "Choose folder…\\s+Use the default folders";
    await says(`Reading ${app.eveLogs}`, "Choose folder…");

    // EVE stands for the logs folder in it.
    app.willPickFolder(games);
    await press("Choose folder…");
    await says(`Reading ${logs}`, CHOSEN);
    await app.shot("chosen");

    // Refused.
    app.willPickFolder(app.documents);
    await press("Choose folder…");
    const refusal = `${app.documents} has no chat logs\\. Choose EVE's logs folder, such as Documents/EVE/logs\\.`;
    await says(`Reading ${logs}\\s+${refusal}`, CHOSEN);
    await app.shot("refused");

    // Off and on.
    const box = await group.$("input");
    await box.click();
    await waitForText(browser, group, new RegExp(`third-party tools\\.\\s+${CHOSEN}$`), WRITE_TIMEOUT);
    assert.equal(await box.isSelected(), false);
    await box.click();
    await says(`Reading ${logs}`, CHOSEN);
    assert.ok(await box.isSelected());

    browser = await app.restart();
    group = await (await openSettingsGroup(browser, "EVE's logs")).$(".eve-logs");
    await says(`Reading ${logs}`, CHOSEN);

    // The button goes, and focus with it to the one that stays.
    await press("Use the default folders");
    await says(`Reading ${app.eveLogs}`, "Choose folder…");
    assert.ok(await (await group.$("button=Choose folder…")).isFocused());
  },
  { eveLogs: true },
);
