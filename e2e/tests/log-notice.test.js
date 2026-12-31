// #556: the user is told that the chosen folder of EVE's logs is gone, and can
// choose another from the notice (S117 of #541). The dialog is the system's:
// its answer is preset here. That it is told once, restarts included, is for
// `log_notices.rs`, where time is stepped: here "no notice" could only mean
// "not yet".

import { mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { appTest } from "../lib/harness.js";
import { assert, createMap, groupValues, openSettingsGroup, waitForNotice, waitForText, WRITE_TIMEOUT } from "../lib/ui.js";

// The app tells of a folder once it has saved that it does, so waiting for
// the notice, as for a choice of folder, is waiting for a write.

const noticeCount = (browser) => browser.execute(() => document.querySelectorAll(".notices li").length);
const focused = (browser) => browser.execute(() => document.activeElement?.tagName.toLowerCase());
const settingsLogs = async (browser) => (await openSettingsGroup(browser, "EVE's logs")).$(".eve-logs");

/** Waits until Settings says `status` of EVE's logs, and closes it. */
async function waitForStatus(browser, status) {
  await waitForText(browser, await settingsLogs(browser), new RegExp(`${status}\\s`), WRITE_TIMEOUT);
  await browser.keys("Escape");
}

appTest(
  "a chosen folder of EVE's logs that is gone is told, and another can be chosen there",
  "log-notice",
  async (app, browser) => {
    const cannotRead = (logs) => `Can't read EVE's logs in ${logs}. Jumps come from EVE's servers.`;
    const chooseThere = async (notice) => (await notice.$("button=Choose folder…")).click();
    const makeLogs = (place) => {
      const logs = join(app.documents, place, "EVE", "logs");
      mkdirSync(join(logs, "Chatlogs"), { recursive: true });
      return logs;
    };
    await createMap(browser, "Logs");
    const games = makeLogs("Games");
    app.willPickFolder(games);
    await (await (await settingsLogs(browser)).$("button=Choose folder…")).click();
    await waitForStatus(browser, `Reading ${games}`);
    assert.equal(await noticeCount(browser), 0);

    const before = await focused(browser);
    rmSync(games, { recursive: true });
    const notice = await waitForNotice(browser, cannotRead(games), WRITE_TIMEOUT);
    assert.equal(await focused(browser), before, "the notice takes no focus");
    assert.equal(await noticeCount(browser), 1);
    await app.shot("gone");

    // A refusal is told too, and the notice stays: so the picker was asked.
    app.willPickFolder(app.documents);
    await chooseThere(notice);
    const refusal = await waitForNotice(browser, `${app.documents} has no chat logs.`);
    await (await refusal.$("button[aria-label=Dismiss]")).click();
    await refusal.waitForExist({ reverse: true });
    assert.equal(await noticeCount(browser), 1);

    const other = makeLogs("Other");
    app.willPickFolder(other);
    await chooseThere(notice);
    await notice.waitForExist({ reverse: true, timeout: WRITE_TIMEOUT });
    assert.notEqual(await focused(browser), "body", "focus moved on");
    await waitForStatus(browser, `Reading ${other}`);

    // Another folder, so it is told again.
    rmSync(other, { recursive: true });
    await waitForNotice(browser, cannotRead(other), WRITE_TIMEOUT);
    browser = await app.restart();
    await waitForStatus(browser, `Can't read ${other}`);
    // The list says so while another group shows (#766).
    await openSettingsGroup(browser, "Routes");
    assert.ok((await groupValues(browser)).includes("EVE's logs: Can't read"));
    const [trouble, value] = await browser.execute(() =>
      ["EVE's logs", "Kills"].map((group) => {
        const buttons = [...document.querySelectorAll(".settings-panel nav button")];
        return getComputedStyle(buttons.find((b) => b.textContent.includes(group)).querySelector("small")).color;
      }),
    );
    assert.notEqual(trouble, value, "the trouble doesn't stand out");
    await app.shot("list");
  },
  { eveLogs: true, logNoticeAfter: 1 },
);
