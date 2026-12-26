// #556: the user is told once that the chosen folder of EVE's logs is gone,
// also when Polarized is restarted, and can choose another from the notice
// (S117 of #541). The dialog is the system's: its answer is preset here.

import { mkdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { appTest } from "../lib/harness.js";
import { assert, createMap, openSettings, waitForNotice, waitForText } from "../lib/ui.js";

const noticeCount = (browser) => browser.execute(() => document.querySelectorAll(".notices li").length);
const focused = (browser) => browser.execute(() => document.activeElement?.tagName.toLowerCase());
const settingsLogs = async (browser) => (await openSettings(browser)).$(".eve-logs");

/** Waits until Settings says `status` of EVE's logs, and closes it. */
async function waitForStatus(browser, status) {
  await waitForText(browser, await settingsLogs(browser), new RegExp(`${status}\\s`));
  await browser.keys("Escape");
}

appTest(
  "a chosen folder of EVE's logs that is gone is told once, and another can be chosen there",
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
    let notice = await waitForNotice(browser, cannotRead(games));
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
    await notice.waitForExist({ reverse: true });
    assert.notEqual(await focused(browser), "body", "focus moved on");
    await waitForStatus(browser, `Reading ${other}`);

    // Another folder, so it is told again, and not after a restart.
    rmSync(other, { recursive: true });
    notice = await waitForNotice(browser, cannotRead(other));
    browser = await app.restart();
    await waitForStatus(browser, `Can't read ${other}`);
    await browser.pause(3000);
    assert.equal(await noticeCount(browser), 0, "it was told before the restart");
  },
  { eveLogs: true, logNoticeAfter: 1 },
);
