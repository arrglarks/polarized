// #54: sharing a map. Two apps on the local test network (never Tor): A
// copies an invite, B joins with it, edits flow both ways, and B leaves.

import { appTest, sharedTest } from "../lib/harness.js";
import {
  assert,
  createMap,
  fitView,
  searchAndPick,
  waitForCard,
  waitForNotice,
  waitForSwitcher,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;

/** Opens the active map's peers menu if it is closed, and returns its panel. */
async function openPeers(browser) {
  const button = await browser.$("//button[starts-with(normalize-space(.), 'Peers:')]");
  if ((await button.getAttribute("aria-expanded")) !== "true") await button.click();
  const panel = await browser.$(".peers-panel");
  await panel.waitForDisplayed();
  return panel;
}

async function closePeers(browser) {
  const button = await browser.$("//button[starts-with(normalize-space(.), 'Peers:')]");
  if ((await button.getAttribute("aria-expanded")) === "true") await button.click();
}

/** Opens the join dialog from the empty state or the header. */
async function openJoin(browser) {
  const empty = await browser.$("button=Join a map");
  const button = (await empty.isExisting()) ? empty : await browser.$("button=Join map");
  await button.click();
  const dialog = await browser.$("dialog[open]");
  await dialog.waitForDisplayed();
  return dialog;
}

async function addHome(browser, name, id) {
  await searchAndPick(browser, "Add a home", name);
  await fitView(browser);
  await waitForCard(browser, id);
}

/** Waits for a card that arrives by sync, fitting the view as it may land off screen. */
async function waitForSyncedCard(browser, id) {
  await browser.waitUntil(
    async () => {
      await fitView(browser);
      return (await browser.$(`.svelte-flow__node[data-id="${id}"]`)).isDisplayed();
    },
    { timeout: 30000, timeoutMsg: `system ${id} never arrived by sync` },
  );
}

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

  // B joins from its empty state.
  await waitForText(bb, await bb.$(".tor"), /Tor connected/);
  const dialog = await openJoin(bb);
  await (await dialog.$("textarea")).setValue(invite);
  await b.shot("join-dialog");
  await (await dialog.$("button=Join")).click();
  await dialog.waitForExist({ reverse: true });
  await waitForSwitcher(bb, ["Shared chain"], "Shared chain");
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

  // B leaves, after confirming.
  peers = await openPeers(bb);
  await (await peers.$("button=Leave map…")).click();
  const confirm = await bb.$("dialog[open]");
  await confirm.waitForDisplayed();
  assert.match(await confirm.getText(), /Leave “Shared chain”\?/);
  await b.shot("leave-confirm");
  await (await confirm.$("button=Leave map")).click();
  await (await bb.$("h1=No maps yet")).waitForDisplayed();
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
  await (await dialog.$("button=Cancel")).click();
  await (await browser.$("h1=No maps yet")).waitForDisplayed();
});
