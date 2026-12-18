// #54: sharing a map. Two apps on the local test network (never Tor): A
// copies an invite, B joins with it, edits flow both ways, and B leaves.

import { appTest, sharedTest } from "../lib/harness.js";
import {
  addHome,
  assert,
  closePeers,
  createMap,
  openJoin,
  openPeers,
  waitForNotice,
  waitForSwitcher,
  waitForSyncedCard,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;

sharedTest("a map is shared by invite, edited on both sides, and left", "sharing", async (a, b) => {
  const ba = a.browser;
  const bb = b.browser;

  await createMap(ba, "Shared chain");
  await waitForSwitcher(ba, ["Shared chain"], "Shared chain");
  await addHome(ba, "Jita", JITA);
  await waitForText(ba, await ba.$("header .tor"), /Tor connected/);

  let peers = await openPeers(ba);
  assert.match(await peers.getText(), /Nobody else is on this map yet/);
  await (await peers.$("button=Copy invite")).click();
  await waitForNotice(ba, "Invite copied");
  await a.shot("invite-copied");
  const invite = await a.clipboardText();
  assert.match(invite, /^polarized:[a-z2-7]+$/);
  await closePeers(ba);

  // B joins from its empty state, from the keyboard (#332): Enter in the
  // invite adds a line, Ctrl+Enter joins.
  await waitForText(bb, await bb.$(".tor"), /Tor connected/);
  await bb.execute((el) => el.focus(), await bb.$("button=Join a map…"));
  await bb.keys("Enter");
  const dialog = await bb.$("dialog[open]");
  await dialog.waitForDisplayed();
  const box = await dialog.$("textarea");
  assert.ok(await box.isFocused(), "the invite box takes focus");
  await box.setValue(invite);
  await bb.keys("Enter");
  assert.equal(await box.getValue(), `${invite}\n`, "Enter adds a line");
  assert.ok(await dialog.isDisplayed(), "Enter doesn't join");
  await b.shot("join-dialog");
  await bb.keys(["Control", "Enter"]);
  await dialog.waitForExist({ reverse: true });
  await waitForSwitcher(bb, ["Shared chain"], "Shared chain");
  // Before waitForSyncedCard, whose Fit View click takes focus.
  await bb.waitUntil(
    () => bb.execute(() => document.activeElement?.matches("main, #map-canvas") ?? false),
    { timeout: 5000, timeoutMsg: "focus goes to the main area once the empty state has gone" },
  );
  await waitForSyncedCard(bb, JITA);
  await b.shot("joined");

  // Both see each other connected and synced.
  peers = await openPeers(bb);
  await waitForText(bb, peers, /connected[\s\S]*synced (just now|\d+ min ago)/, 30000);
  assert.match(await (await bb.$("//button[starts-with(normalize-space(.), 'Peers:')]")).getText(), /1\/1 peer/);
  await b.shot("peers-connected");
  await closePeers(bb);

  // An edit in B appears in A, and one in A appears in B.
  await addHome(bb, "Amarr", AMARR);
  await waitForSyncedCard(ba, AMARR);
  await addHome(ba, "J214534", J214534);
  await waitForSyncedCard(bb, J214534);
  await a.shot("edits-synced");

  // B leaves, after confirming in the question that replaces Leave map….
  peers = await openPeers(bb);
  await (await peers.$("button=Leave map…")).click();
  const confirm = await peers.$("[role=group]");
  await confirm.waitForDisplayed();
  assert.match(await confirm.getText(), /Leave Shared chain\?\s+You'll need a new invite to rejoin\./);
  await b.shot("leave-confirm");
  await (await confirm.$("button=Leave map")).click();
  await (await bb.$("h1=No maps yet")).waitForDisplayed();
  await bb.waitUntil(
    () => bb.execute(() => document.activeElement?.tagName === "MAIN"),
    { timeout: 5000, timeoutMsg: "focus goes to the main area once the header has gone" },
  );
  await b.shot("left");

  // A only finds B unreachable.
  peers = await openPeers(ba);
  await waitForText(ba, peers, /unreachable since/, 30000);
  await a.shot("peer-unreachable");
});

appTest("the join dialog rejects a malformed invite", "join-malformed", async (app, browser) => {
  const dialog = await openJoin(browser);
  await (await dialog.$("textarea")).setValue("polarized:thisisnotaninvite");
  await (await dialog.$("button=Join")).click();
  const alert = await dialog.$("[role=alert]");
  await alert.waitForDisplayed();
  assert.match(await alert.getText(), /^this isn't a usable invite: /);
  await app.shot("rejected");
  assert.ok(await dialog.isDisplayed(), "the dialog stays open to fix the invite");
  await browser.keys("Escape");
  await dialog.waitForExist({ reverse: true });
  await (await browser.$("h1=No maps yet")).waitForDisplayed();
  assert.ok(
    await (await browser.$("button=Join a map…")).isFocused(),
    "focus goes back to the Join a map… that opened it",
  );
});
