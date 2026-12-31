// #335: the System panel's Make home / Remove home and Pin / Unpin are
// plain toggles labelled with what pressing will do, and focus stays on
// them across the change. An Unpin that takes a chain's last anchor gets the
// undo toast, and the open panel keeps the chain on the view until it is
// closed (#745 D8).

import { appTest } from "../lib/harness.js";
import {
  assert,
  card,
  clickConnection,
  createMap,
  fitView,
  panel,
  searchAndPick,
  switchTo,
  waitForCard,
  waitForCardGone,
  waitForConnection,
  waitForPanel,
  waitForSwitcher,
  waitForText,
} from "../lib/ui.js";

const JITA = 30000142;
const AMARR = 30002187;
const J214534 = 31000100;

/** Presses `button` from the keyboard, as a mouse click on WebKit doesn't focus it. */
async function press(browser, button) {
  await browser.execute((el) => el.focus(), button);
  await browser.keys("Enter");
}

/** The text of the focused element. */
function focusedText(browser) {
  return browser.execute(() => document.activeElement?.textContent?.trim());
}

/** Waits until focus is on the map canvas. */
async function waitForCanvasFocus(browser) {
  await browser.waitUntil(
    async () => (await browser.execute(() => document.activeElement?.id)) === "map-canvas",
    { timeoutMsg: "focus didn't land on the canvas once the chain was hidden" },
  );
}

appTest("home and pin toggles keep focus, and Unpin can be undone", "pin-toggles", async (app, browser) => {
  await createMap(browser, "Toggles");
  await searchAndPick(browser, "Add a home", "Jita");
  await waitForCard(browser, JITA);
  await searchAndPick(browser, "Pin a system", "Amarr");
  await (await waitForCard(browser, AMARR)).click();
  const aside = await browser.$("aside[aria-label='System Amarr']");
  await aside.waitForDisplayed();

  // Make home -> Remove home, focus staying on the button.
  await press(browser, await aside.$("button=Make home"));
  await (await aside.$("button=Remove home")).waitForExist();
  assert.equal(await focusedText(browser), "Remove home", "focus stayed on the toggle");
  await press(browser, await aside.$("button=Remove home"));
  await (await aside.$("button=Make home")).waitForExist();
  assert.equal(await focusedText(browser), "Make home");
  await app.shot("toggled-home");

  // Unpin takes the chain's last anchor. With the panel open the chain only
  // dims, and focus stays on the button.
  await searchAndPick(browser, "Connect to a system", "J214534", aside);
  await waitForConnection(browser, AMARR, J214534);
  await press(browser, await aside.$("button=Unpin"));
  const toast = await browser.$(".toast");
  await toast.waitForDisplayed();
  await waitForText(browser, toast, /Unpinned Amarr\. 2 systems hide once you close the panel\./);
  await (await aside.$("button=Pin")).waitForExist();
  assert.equal(await focusedText(browser), "Pin", "focus stayed on the toggle");
  const kept = await browser.$(".kept-chain");
  await waitForText(browser, kept, /^Nobody here, hides once you close the panel$/);
  for (const system of [AMARR, J214534]) {
    const dimmed = await browser.$(`.svelte-flow__node.kept[data-id="${system}"]`);
    await dimmed.waitForExist({ timeoutMsg: `${system} isn't dimmed` });
  }
  await app.shot("unpinned");

  // Closing it hides the chain. Its card is gone, so focus goes to the canvas.
  await browser.keys("Escape");
  await waitForCardGone(browser, AMARR);
  await waitForCardGone(browser, J214534);
  await aside.waitForExist({ reverse: true, timeoutMsg: "the panel stayed open" });
  await waitForCanvasFocus(browser);
  await waitForText(browser, toast, /Unpinned Amarr/);
  await app.shot("closed");

  // Undo pins it back.
  await (await toast.$("button=Undo")).click();
  await toast.waitForExist({ reverse: true });
  await waitForConnection(browser, AMARR, J214534);
  await fitView(browser);
  await (await card(browser, AMARR)).click();
  const reopened = await browser.$("aside[aria-label='System Amarr']");
  await reopened.waitForDisplayed();
  await (await reopened.$("button=Unpin")).waitForExist({ timeoutMsg: "Amarr isn't pinned again" });
  await app.shot("undone");

  // So does closing the panel of another system in the chain, though focus
  // goes to its card first.
  await press(browser, await reopened.$("button=Unpin"));
  await waitForText(browser, await browser.$(".kept-chain"), /hides once you close the panel$/);
  await (await card(browser, J214534)).click();
  await (await browser.$("aside[aria-label='System J214534']")).waitForDisplayed();
  await browser.keys("Escape");
  await waitForCardGone(browser, J214534);
  await waitForCanvasFocus(browser);
});

appTest("a panel left open keeps its chain while another map shows", "panel-left-open", async (app, browser) => {
  await createMap(browser, "First");
  await searchAndPick(browser, "Pin a system", "Amarr");
  await (await waitForCard(browser, AMARR)).click();
  await waitForPanel(browser, "System Amarr");
  await searchAndPick(browser, "Connect to a system", "J214534", await panel(browser));
  await waitForConnection(browser, AMARR, J214534);
  await (await (await panel(browser)).$("button=Unpin")).click();
  await waitForText(browser, await browser.$(".kept-chain"), /hides once you close the panel$/);
  await fitView(browser);
  await clickConnection(browser, AMARR, J214534);
  await waitForPanel(browser, "Connection Amarr to J214534");

  await createMap(browser, "Second");
  await waitForSwitcher(browser, ["First", "Second"], "Second");
  await waitForPanel(browser, null);
  await switchTo(browser, "First");
  await waitForSwitcher(browser, ["First", "Second"], "First");

  await waitForPanel(browser, "Connection Amarr to J214534");
  await waitForText(browser, await browser.$(".kept-chain"), /hides once you close the panel$/);
  await app.shot("back");

  // The System panel comes back from under it, and keeps the chain too.
  await (await browser.$("aside button[aria-label='Close']")).click();
  await waitForPanel(browser, "System Amarr");
  await waitForConnection(browser, AMARR, J214534);
  await (await browser.$("aside button[aria-label='Close']")).click();
  await waitForCardGone(browser, AMARR);
  await waitForPanel(browser, null);
});
