// #43: a probe scan pasted into the selected system adds its signatures; a
// later scan missing one offers to remove it, in a popup over the map (#576).

import { appTest } from "../lib/harness.js";
import { FULL_SCAN, SMALLER_SCAN, paste, wormholeScan } from "../lib/scans.js";
import {
  assert,
  createMap,
  hasClass,
  leadToFromRow,
  mapMenuToggle,
  pressesLikeMacWebKit,
  resetPanelWidth,
  searchAndPick,
  signatureLine,
  signatureRow,
  waitForCard,
  waitForCardGone,
  waitForConnection,
  waitForNotice,
  waitForPanel,
  waitForText,
  waitUntil,
} from "../lib/ui.js";

const JITA = 30000142;
const J164417 = 31000355;
const AMARR = 30002187;

/** The signature IDs the panel lists. */
function listed(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll("section[aria-label=Signatures] li strong")].map((s) =>
      s.textContent.trim(),
    ),
  );
}

/** The sections the panel shows, each heading followed by its sig IDs. */
function sections(browser) {
  return browser.execute(() =>
    [...document.querySelectorAll("section[aria-label=Signatures] :is(li h4, li strong)")].map((e) =>
      e.textContent.trim(),
    ),
  );
}

/** What signature `sig`'s row shows: its kind, from its icon, and name. */
function rowFields(browser, sig) {
  return browser.execute((sig) => {
    const row = [...document.querySelectorAll("section[aria-label=Signatures] li")].find(
      (li) => li.querySelector("strong")?.textContent.trim() === sig,
    );
    return [
      row?.querySelector(".kind-toggle")?.title,
      row?.querySelector("input")?.value,
    ];
  }, sig);
}

/** Waits until no offer to remove signatures matches `selector` (asking the
 * page, as `waitForCardGone` does: #580). */
async function waitForOfferGone(browser, selector = ".offer", timeout = 10000) {
  await browser.waitUntil(
    () => browser.execute((selector) => document.querySelector(selector) === null, selector),
    { timeout, timeoutMsg: `${selector} never went` },
  );
}

/** Picks `name` in the kind picker in `scope`, a row or the Add box. */
async function pickKind(scope, name) {
  await (await scope.$(".kind-toggle")).click();
  const option = await scope.$(`.//*[@role="menu"]//button[normalize-space(.)="${name}"]`);
  await option.waitForDisplayed();
  await option.click();
  await (await scope.$("[role=menu]")).waitForExist({ reverse: true });
}

appTest("a pasted scan adds signatures and offers to remove missing ones", "signatures", async (app, browser) => {
  await createMap(browser, "Scans");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  const signatures = await browser.$("aside[aria-label='System Jita'] section[aria-label=Signatures]");
  await signatures.waitForDisplayed();

  await paste(browser, FULL_SCAN);
  await waitForNotice(browser, "Scan pasted into Jita: 2 added");
  await browser.waitUntil(async () => (await listed(browser)).join() === "DEF-456,ABC-123", {
    timeoutMsg: "the signatures never showed",
  });
  assert.match(await signatures.getText(), /Signatures \(2\)/);
  assert.deepEqual(await sections(browser), [
    "Unknown (1)",
    "DEF-456",
    "Wormholes (1)",
    "ABC-123",
  ]);
  assert.deepEqual(await rowFields(browser, "ABC-123"), ["Wormhole", "Unstable Wormhole"]);
  await app.shot("pasted");

  await paste(browser, SMALLER_SCAN);
  await waitForNotice(browser, "1 not in the scan");
  const offer = await browser.$(".stack .offer");
  await offer.waitForDisplayed();
  assert.equal(await browser.$("aside .offer").isExisting(), false, "the panel shows an offer");
  assert.match(await offer.getText(), /1 signature in Jita wasn't in this scan — remove it\?/);
  assert.match(await offer.getText(), /DEF-456/);
  await app.shot("removal-offer");

  const remove = await offer.$("button=Remove");
  assert.ok(await hasClass(remove, "danger"), "the offer's Remove isn't danger");
  await remove.click();
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123", {
    timeoutMsg: "DEF-456 was never removed",
  });
  await waitForOfferGone(browser);
  // Nothing it took was claimed: deleted at once, with an undo (#338).
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /Deleted signature DEF-456/);
  await app.shot("removed");
});

/** Makes the window lose or gain focus, as far as the page can tell: under
 * test there is no other window to give it to. */
function setWindowFocus(browser, on) {
  return browser.execute((on) => {
    document.hasFocus = () => on;
    window.dispatchEvent(new Event(on ? "focus" : "blur"));
  }, on);
}

/** Where focus is, as the offers' tests tell it. */
function focusPlace(browser) {
  return browser.execute(() => {
    const el = document.activeElement;
    if (el === null || el === document.body) return "body";
    if (el.id === "map-canvas") return "canvas";
    const system = el.closest(".offer")?.dataset.system;
    const label = el.getAttribute("aria-label") ?? el.textContent.trim();
    return system ? `${system}: ${label}` : label;
  });
}

function waitForFocus(browser, place) {
  let last;
  return waitUntil(
    browser,
    async () => (last = await focusPlace(browser)) === place,
    () => `focus never went to ${place}; last: ${last}`,
  );
}

/** Focuses `selector`'s element from the page, as Tab would. */
const focusOn = (browser, selector) =>
  browser.execute((s) => document.querySelector(s).focus(), selector);

/** The sig IDs struck through as offered for removal. */
const struck = (browser) =>
  browser.execute(() =>
    [...document.querySelectorAll("section[aria-label=Signatures] li.missing strong")].map((e) =>
      e.textContent.trim(),
    ),
  );

// #576: the offer goes by its × or Esc, and by itself, without a change to
// the map. Its time doesn't run while the window is out of focus.
appTest("an offer to remove signatures is dismissed or times out, changing nothing", "removal-offer", async (app, browser) => {
  await createMap(browser, "Offers");
  await searchAndPick(browser, "Add a home", "Jita");
  await searchAndPick(browser, "Pin a system", "Amarr");
  await setWindowFocus(browser, true);
  const jita = `.offer[data-system="${JITA}"]`;
  const amarr = `.offer[data-system="${AMARR}"]`;
  /** Scans `system` with DEF-456, then without it. */
  async function missOne(system, name) {
    await (await waitForCard(browser, system)).click();
    await waitForPanel(browser, `System ${name}`);
    await paste(browser, FULL_SCAN);
    await browser.waitUntil(async () => (await listed(browser)).join() === "DEF-456,ABC-123", {
      timeoutMsg: `${name}'s signatures never showed`,
    });
    await paste(browser, SMALLER_SCAN);
  }
  /** Waits for `selector`'s offer to go, and checks that nothing else did. */
  async function gone(selector, timeout = 10000) {
    await waitForOfferGone(browser, selector, timeout);
    assert.deepEqual(await listed(browser), ["DEF-456", "ABC-123"], "a signature went too");
    assert.deepEqual(await struck(browser), [], "a row is still struck through");
    assert.equal(await browser.$(".toast").isExisting(), false, "dismissing an offer has an undo");
  }

  // One per system. Neither takes focus as it appears.
  await missOne(AMARR, "Amarr");
  await (await browser.$(amarr)).waitForDisplayed();
  await missOne(JITA, "Jita");
  await (await browser.$(jita)).waitForDisplayed();
  assert.deepEqual(await struck(browser), ["DEF-456"]);
  assert.equal(
    await browser.execute(() => document.activeElement?.closest(".offer") != null),
    false,
    "an offer took focus",
  );
  const announced = await browser.execute(() =>
    [...document.querySelectorAll(".stack > [aria-live]")].map((el) => el.textContent.trim()),
  );
  assert.ok(
    announced.includes("1 signature in Jita wasn't in this scan — remove it?"),
    `the offer wasn't announced: ${announced}`,
  );
  await browser.pause(500); // The screenshot shows what is painted.
  await app.shot("two-offers");

  // × by keyboard, then Esc: focus goes to the other offer, then the canvas.
  await focusOn(browser, `${jita} .dismiss`);
  await browser.keys("Enter");
  await gone(jita);
  await waitForFocus(browser, `${AMARR}: Dismiss the offer for Amarr`);
  await browser.keys("Escape");
  await waitForOfferGone(browser, amarr);
  await waitForFocus(browser, "canvas");

  // A later scan without it offers again. While the window is out of focus
  // the offer outlasts its 15 s; back in focus, it goes by itself.
  await setWindowFocus(browser, false);
  await paste(browser, SMALLER_SCAN);
  await (await browser.$(jita)).waitForDisplayed();
  await browser.pause(17000);
  assert.ok(await browser.$(jita).isDisplayed(), "it timed out while the window was out of focus");
  await setWindowFocus(browser, true);
  await gone(jita, 30000);

  // By mouse, with presses that leave focus on body.
  await pressesLikeMacWebKit(browser);
  await paste(browser, SMALLER_SCAN);
  await (await browser.$(`${jita} .dismiss`)).click();
  await gone(jita);
  await waitForFocus(browser, "canvas");
});

// #576: with a claimed signature missing, Remove asks in the popup, which
// then waits for the answer.
appTest("the offer's removal question opens in the popup and holds it", "removal-offer-question", async (app, browser) => {
  await createMap(browser, "Questions");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  await waitForPanel(browser, "System Jita");
  await setWindowFocus(browser, true);
  await paste(browser, wormholeScan("ABC-123", "DEF-456"));
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123,DEF-456", {
    timeoutMsg: "the signatures never showed",
  });
  await leadToFromRow(browser, "DEF-456", "J164417");
  await waitForCard(browser, J164417);
  await waitForConnection(browser, JITA, J164417, { via: { system: JITA, sig: "DEF-456" } });
  await paste(browser, wormholeScan("ABC-123"));
  const offer = await browser.$(".offer");
  await offer.waitForDisplayed();
  const question = await offer.$(".ask[role=group]");
  /** Whether the popup's time stands still. */
  const held = () =>
    browser.execute(
      () => getComputedStyle(document.querySelector(".offer .time")).animationPlayState === "paused",
    );
  const waitForHeld = (want, why) =>
    browser.waitUntil(async () => (await held()) === want, { timeoutMsg: why });
  const removing = () =>
    browser.execute(() => document.querySelector(".svelte-flow__node.removing") !== null);
  async function ask() {
    await focusOn(browser, ".offer .danger");
    await browser.keys("Enter");
    await question.waitForDisplayed({ timeoutMsg: "Remove opened no question in the popup" });
    await waitForFocus(browser, `${JITA}: Cancel`);
    await browser.waitUntil(removing, { timeoutMsg: "the map never showed the preview" });
  }

  await waitForHeld(false, "its time never ran");
  await ask();
  await waitForText(browser, question, /Remove 1 system\?/);
  await browser.pause(500); // The screenshot shows what is painted.
  await app.shot("asking");
  // Focus leaves the popup, and the question still holds it.
  await focusOn(browser, "#map-canvas");
  await waitForFocus(browser, "canvas");
  assert.ok(await held(), "the time runs while the question is open");
  await focusOn(browser, ".offer .ask button");
  // Esc cancels the question alone; focus goes back to Remove.
  await browser.keys("Escape");
  await question.waitForExist({ reverse: true });
  await waitForFocus(browser, `${JITA}: Remove`);
  assert.ok(await offer.isDisplayed(), "Esc in the question dismissed the offer too");
  await focusOn(browser, "#map-canvas");
  await waitForHeld(false, "its time never ran on after the question");

  // × takes the open question and its preview along.
  await ask();
  await focusOn(browser, ".offer .dismiss");
  await browser.keys("Enter");
  await waitForOfferGone(browser);
  await waitForFocus(browser, "canvas");
  await browser.waitUntil(async () => !(await removing()), {
    timeoutMsg: "the preview outlived its question",
  });
  assert.deepEqual(await listed(browser), ["ABC-123", "DEF-456"]);

  // Confirming removes what it takes, with an undo.
  await paste(browser, wormholeScan("ABC-123"));
  await offer.waitForDisplayed();
  await ask();
  await browser.keys("Tab");
  await waitForFocus(browser, `${JITA}: Remove`);
  await browser.keys("Enter");
  await waitForCardGone(browser, J164417);
  await waitForOfferGone(browser);
  await waitForFocus(browser, "canvas");
  assert.deepEqual(await listed(browser), ["ABC-123"]);
  await waitForText(browser, await browser.$(".toast"), /Removed 1 system/);
  await app.shot("removed");
});

// #338: the × on an unclaimed signature deletes it at once with an undo,
// and focus moves to the next row, the previous one, or the heading.
appTest("deleting a signature gets an undo and keeps focus in the list", "signature-delete", async (app, browser) => {
  await createMap(browser, "Deletes");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  const signatures = await browser.$("aside[aria-label='System Jita'] section[aria-label=Signatures]");
  await signatures.waitForDisplayed();
  await paste(browser, FULL_SCAN);
  await browser.waitUntil(async () => (await listed(browser)).join() === "DEF-456,ABC-123", {
    timeoutMsg: "the signatures never showed",
  });

  /** Presses the × on `sig`'s row from the keyboard. */
  async function deleteByKey(sig) {
    const x = await signatures.$(`button[aria-label='Remove ${sig}']`);
    await browser.execute((el) => el.focus(), x);
    await browser.keys("Enter");
  }
  const focused = () =>
    browser.execute(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.tagName);

  await deleteByKey("DEF-456");
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123", {
    timeoutMsg: "DEF-456 was never deleted",
  });
  const toast = await browser.$(".toast");
  await waitForText(browser, toast, /Deleted signature DEF-456/);
  await browser.waitUntil(async () => (await focused()) === "Remove ABC-123", {
    timeoutMsg: "focus didn't go to the next row, in the next section",
  });
  await app.shot("deleted");

  await (await toast.$("button=Undo")).click();
  await browser.waitUntil(async () => (await listed(browser)).join() === "DEF-456,ABC-123", {
    timeoutMsg: "Undo never brought DEF-456 back",
  });
  await toast.waitForExist({ reverse: true });

  // The last row: focus goes to the previous one, then to the heading.
  await deleteByKey("ABC-123");
  await browser.waitUntil(async () => (await focused()) === "Remove DEF-456", {
    timeoutMsg: "focus didn't go to the previous row",
  });
  await deleteByKey("DEF-456");
  await browser.waitUntil(async () => (await focused()) === "H3", {
    timeoutMsg: "focus didn't go to the heading",
  });
  await app.shot("emptied");
});

// #360: a scan that resolves a signature moves its row to another section,
// with the name being typed in it and focus.
appTest("a paste moves a row to its section and keeps what is typed in it", "signature-sections", async (app, browser) => {
  await createMap(browser, "Sections");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  await (await browser.$("aside[aria-label='System Jita'] section[aria-label=Signatures]")).waitForDisplayed();
  await paste(browser, `${FULL_SCAN}GHI-789\tCosmic Anomaly\tCombat Site\tBlood Den\t100.0%\t2.00 AU\n`);
  const sectionsAre = (want) =>
    browser.waitUntil(async () => (await sections(browser)).join() === want.join(), {
      timeoutMsg: `the sections never were ${want}`,
    });
  await sectionsAre(["Unknown (1)", "DEF-456", "Wormholes (1)", "ABC-123", "Anomalies (1)", "GHI-789"]);

  const name = await (await signatureRow(browser, "DEF-456")).$("input");
  await name.setValue("Half ty");
  await paste(
    browser,
    `${FULL_SCAN.replace("DEF-456\tCosmic Signature\t\t", "DEF-456\tCosmic Signature\tData Site\t")}GHI-789\tCosmic Anomaly\tCombat Site\tBlood Den\t100.0%\t2.00 AU\n`,
  );
  await sectionsAre(["Wormholes (1)", "ABC-123", "Other Signatures (1)", "DEF-456", "Anomalies (1)", "GHI-789"]);
  assert.deepEqual(await rowFields(browser, "DEF-456"), ["Data", "Half ty"]);
  await browser.waitUntil(
    async () =>
      browser.execute(() => document.activeElement?.closest("li")?.querySelector("strong")?.textContent === "DEF-456"),
    { timeoutMsg: "focus didn't move with the row" },
  );
  await app.shot("moved");

  // Another edit, as a peer's, takes "Leads to" away while it has focus:
  // focus goes to the moved row's kind.
  const leadsTo = await (await signatureRow(browser, "ABC-123")).$("button=Leads to");
  await browser.execute((el) => el.focus(), leadsTo);
  await browser.execute(async (systemId) => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const { active_map: mapId } = await invoke("get_installation");
    await invoke("set_signature_kind", {
      mapId,
      systemId,
      sigId: "ABC-123",
      scanGroup: "Signature",
      group: "Relic",
    });
  }, JITA);
  await browser.waitUntil(
    () =>
      browser.execute(
        () => document.activeElement?.getAttribute("aria-label") === "Kind of ABC-123: Relic",
      ),
    { timeoutMsg: "focus didn't go to the moved row's kind" },
  );
  await sectionsAre(["Other Signatures (2)", "ABC-123", "DEF-456", "Anomalies (1)", "GHI-789"]);
});

// #339 (spec #316 §1.5, §16.1): Add opens a staged form box that applies
// nothing until Add is pressed. A refusal keeps what was typed and shows the
// error in the box (#294); an ID the system already has is refused.
appTest("adding a signature, and a duplicate ID is refused", "signature-add", async (app, browser) => {
  await createMap(browser, "Drafts");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  const signatures = await browser.$("aside[aria-label='System Jita'] section[aria-label=Signatures]");
  await signatures.waitForDisplayed();
  const focused = () =>
    browser.execute(() => {
      const el = document.activeElement;
      return el?.getAttribute("name") ?? el?.textContent.trim();
    });

  const add = await signatures.$("button=Add");
  await add.click();
  const form = await signatures.$("form.staged");
  await form.waitForDisplayed();
  assert.match(await form.getText(), /^Add signature/);
  assert.equal(await focused(), "id", "opening the box focuses its first field");
  const sigId = await form.$("input[name=id]");
  const kind = await form.$(".kind-toggle");
  const name = await form.$("input[name=name]");
  // #312: the field shapes what you type into AAA-000.
  await sigId.setValue("a1b-c");
  assert.equal(await sigId.getValue(), "ABC-", "letters go up, the dash goes in by itself");
  await browser.keys("-");
  assert.equal(await sigId.getValue(), "ABC-", "a typed dash makes no second one");
  await browser.keys(["x", "1", "2", "3", "4"]);
  assert.equal(await sigId.getValue(), "ABC-123", "only three digits after the dash");
  // One key a call: repeated keys in one call press only once.
  for (const left of ["ABC-12", "ABC-1", "ABC"]) {
    await browser.keys("Backspace");
    assert.equal(await sigId.getValue(), left, "Backspace takes the dash with the last digit");
  }
  // Incomplete: the field takes it, Rust doesn't.
  await browser.keys("1");
  assert.equal(await sigId.getValue(), "ABC-1");
  // Ctrl+Z stays the field's own undo (ADR 0016 rule 23): each shaped edit
  // goes on the field's undo stack. WebDriver's key presses don't reach
  // WebKitGTK's undo binding (Ctrl+Z does nothing in a plain field either),
  // so run the field's undo command as the key would.
  const undone = await browser.execute(() => {
    document.querySelector("input[name=id]").focus();
    document.execCommand("undo");
    return document.querySelector("input[name=id]").value;
  });
  assert.equal(undone, "ABC", "undo steps back one shaped edit");
  await sigId.setValue("abc1");
  assert.equal(await sigId.getValue(), "ABC-1");
  assert.equal(await kind.getAttribute("aria-label"), "Kind: Unknown");
  await pickKind(form, "Combat anomaly");
  assert.equal((await kind.getText()).trim(), "Combat anomaly");
  // Esc in the open picker closes it alone, and leaves the box (#350).
  await kind.click();
  await (await form.$("[role=menu]")).waitForDisplayed();
  await app.shot("kind-menu");
  await browser.keys("Escape");
  await (await form.$("[role=menu]")).waitForExist({ reverse: true });
  assert.ok(await form.isDisplayed(), "Esc in the kind picker closed the box");
  await name.setValue("Blood Hideaway");
  await browser.keys("Enter");

  const error = await form.$("[role=alert]");
  await waitForText(browser, error, /"ABC-1" is not a sig ID like ABC-123/);
  assert.equal(await sigId.getValue(), "ABC-1");
  assert.equal(await kind.getAttribute("aria-label"), "Kind: Combat anomaly");
  assert.equal(await name.getValue(), "Blood Hideaway");
  assert.equal(await focused(), "id", "focus goes to the field with the error");
  assert.equal(await sigId.getAttribute("aria-describedby"), await error.getAttribute("id"));
  assert.deepEqual(await listed(browser), []);
  await app.shot("refused");

  await sigId.setValue("abc123");
  assert.equal(await sigId.getValue(), "ABC-123");
  await (await form.$("button=Add")).click();
  await browser.waitUntil(async () => (await listed(browser)).join() === "ABC-123", {
    timeoutMsg: "the corrected signature was never added",
  });
  await form.waitForExist({ reverse: true });
  assert.deepEqual(await rowFields(browser, "ABC-123"), ["Combat anomaly", "Blood Hideaway"]);
  assert.equal(await focused(), "Add", "focus goes back to Add, not to the new row");
  assert.equal(
    await (await signatures.$("[role=status]")).getProperty("textContent"),
    "Added signature ABC-123",
  );
  await app.shot("added");

  // The same ID again is refused, and the row is left as it was.
  await add.click();
  const again = await signatures.$("form.staged");
  await again.waitForDisplayed();
  const againId = await again.$("input[name=id]");
  await pickKind(again, "Gas");
  await againId.setValue("abc-123");
  await browser.keys("Enter");
  await waitForText(
    browser,
    await again.$("[role=alert]"),
    /^Jita already has ABC-123\. Edit it on its row\.$/,
  );
  assert.equal(await againId.getValue(), "ABC-123");
  assert.deepEqual(await listed(browser), ["ABC-123"]);
  assert.deepEqual(await rowFields(browser, "ABC-123"), ["Combat anomaly", "Blood Hideaway"]);
  await app.shot("duplicate");

  // Esc clears the typed field, then cancels from the empty one.
  await browser.keys("Escape");
  assert.equal(await againId.getValue(), "");
  assert.ok(await again.isDisplayed(), "the first Esc only cleared the field");
  await browser.keys("Escape");
  await again.waitForExist({ reverse: true });
  assert.equal(await focused(), "Add", "Esc from an empty field cancels, and focus goes back to Add");
  assert.deepEqual(await listed(browser), ["ABC-123"]);
});

// #364: a row's kind icon and sig ID are one button, so the sig ID and the
// space beside it open the kind picker too.
appTest("a signature's sig ID opens its kind picker", "signature-id-kind", async (app, browser) => {
  await createMap(browser, "Sig IDs");
  await searchAndPick(browser, "Add a home", "Jita");
  await (await waitForCard(browser, JITA)).click();
  const signatures = await browser.$("aside[aria-label='System Jita'] section[aria-label=Signatures]");
  await signatures.waitForDisplayed();
  await paste(browser, FULL_SCAN);
  await browser.waitUntil(async () => (await listed(browser)).join() === "DEF-456,ABC-123", {
    timeoutMsg: "the signatures never showed",
  });

  const row = await signatureRow(browser, "ABC-123");
  const control = await row.$("button[aria-label='Kind of ABC-123: Wormhole']");
  const menu = () => row.$("[role=menu]");
  const focusedLabel = () => browser.execute(() => document.activeElement?.getAttribute("aria-label"));
  /** Clicks the row's line at `spot`: on the icon, the sig ID or between them. */
  async function clickAt(spot) {
    const at = await browser.execute(
      (li, spot) => {
        const icon = li.querySelector("svg").getBoundingClientRect();
        const id = li.querySelector("strong").getBoundingClientRect();
        const x = {
          icon: icon.x + icon.width / 2,
          between: (icon.right + id.left) / 2,
          id: id.x + id.width / 2,
        }[spot];
        return { x: Math.round(x), y: Math.round(id.y + id.height / 2) };
      },
      row,
      spot,
    );
    await browser.action("pointer").move({ ...at, origin: "viewport" }).down().up().perform();
  }

  for (const spot of ["id", "between", "icon"]) {
    await clickAt(spot);
    await (await menu()).waitForDisplayed({ timeoutMsg: `clicking the ${spot} didn't open the picker` });
    if (spot === "id") await app.shot("open");
    await clickAt(spot);
    await (await menu()).waitForExist({
      reverse: true,
      timeoutMsg: `clicking the ${spot} again didn't close the picker`,
    });
  }
  assert.equal(await control.getAttribute("title"), "Wormhole");

  // Esc and a pick put focus back on it.
  await clickAt("id");
  await (await menu()).waitForDisplayed();
  await browser.keys("Escape");
  await browser.waitUntil(async () => (await focusedLabel()) === "Kind of ABC-123: Wormhole", {
    timeoutMsg: "Esc didn't put focus back on the control",
  });
  await (await row.$("strong")).click();
  const gas = await row.$('.//*[@role="menu"]//button[normalize-space(.)="Gas"]');
  await gas.waitForDisplayed();
  await gas.click();
  await browser.waitUntil(async () => (await focusedLabel()) === "Kind of ABC-123: Gas", {
    timeoutMsg: "the pick didn't put focus back on the control",
  });

  // A scan without it offers it for removal: its sig ID is struck through.
  await paste(browser, SMALLER_SCAN);
  await (await browser.$(".offer")).waitForDisplayed();
  const look = await browser.execute(() =>
    [...document.querySelectorAll("section[aria-label=Signatures] li.missing strong")].map((id) => {
      const style = getComputedStyle(id);
      return [id.textContent, style.textDecorationLine, style.whiteSpace, Number(style.fontWeight) >= 700];
    }),
  );
  assert.deepEqual(look, [["DEF-456", "line-through", "nowrap", true]]);
  await app.shot("offered");
});

// #340 (spec #316 §16.2, §16.7, §16.1): a row's kind, picked from its
// icon and sig ID (#350, #364), applies at once and its name is an editable
// field; Leads to is a disclosure, one open at a time. The System panel commits a row's name before it closes or
// swaps, opening the Add box commits it too, and a draft in the Add box is
// never dropped.
appTest("a signature row edits its name and kind in place", "signature-row", async (app, browser) => {
  await createMap(browser, "Rows");
  await searchAndPick(browser, "Add a home", "Jita");
  await searchAndPick(browser, "Pin a system", "Amarr");
  const jita = await waitForCard(browser, JITA);
  const amarr = await waitForCard(browser, AMARR);
  await jita.click();
  const panelSelector = "aside[aria-label='System Jita']";
  let signatures = await browser.$(`${panelSelector} section[aria-label=Signatures]`);
  await signatures.waitForDisplayed();
  await paste(browser, FULL_SCAN);
  await browser.waitUntil(async () => (await listed(browser)).join() === "DEF-456,ABC-123", {
    timeoutMsg: "the signatures never showed",
  });

  /** Jita's panel, opened again from its card so every row shows what Rust holds. */
  async function reopen() {
    const panel = await browser.$(panelSelector);
    if (await panel.isExisting()) {
      await (await panel.$("button[aria-label=Close]")).click();
      await waitForPanel(browser, null);
    }
    await jita.click();
    await waitForPanel(browser, "System Jita");
    signatures = await browser.$(`${panelSelector} section[aria-label=Signatures]`);
    await signatures.waitForDisplayed();
  }
  const kind = async (sig) => (await rowFields(browser, sig))[0];
  const name = (sig) => signatures.$(`.//label[span[normalize-space(.)="Name of ${sig}"]]/input`);
  /** Waits for a name: what Rust holds may reach the panel a moment later. */
  const waitForName = async (sig, expected) => {
    let last;
    await waitUntil(
      browser,
      async () => (last = await (await name(sig)).getValue()) === expected,
      () => `${sig}'s name was never ${expected}; last: ${last}`,
    );
  };
  const focused = () =>
    browser.execute(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.tagName);

  assert.equal(await signatures.$("button*=✎").isExisting(), false, "a row still has ✎");
  assert.equal(await signatures.$("button=Save").isExisting(), false, "a row still has Save");
  assert.equal(await (await name("ABC-123")).getValue(), "Unstable Wormhole");

  // The kind picker takes focus at the current kind; the arrows move focus
  // and pick nothing, and Esc closes it without a change (#350).
  const defKind = await (await signatureRow(browser, "DEF-456")).$(".kind-toggle");
  assert.equal(await defKind.getAttribute("aria-label"), "Kind of DEF-456: Unknown");
  const option = () => browser.execute(() => document.activeElement?.textContent.trim());
  const optionIs = (name) =>
    browser.waitUntil(async () => (await option()) === name, {
      timeoutMsg: `focus never went to ${name}`,
    });
  await browser.execute((el) => el.focus(), defKind);
  await browser.keys("Enter");
  await optionIs("Unknown");
  await browser.keys("ArrowUp");
  await optionIs("Anomaly");
  assert.equal(
    await browser.execute(() => getComputedStyle(document.activeElement).outlineStyle),
    "solid",
    "the focused kind has no focus ring",
  );
  await app.shot("kind-menu");
  await browser.keys("Escape");
  await browser.waitUntil(async () => (await focused()) === "Kind of DEF-456: Unknown", {
    timeoutMsg: "Esc didn't put focus back on the icon",
  });
  assert.equal(await defKind.getAttribute("aria-expanded"), "false");
  assert.ok(await (await browser.$(panelSelector)).isDisplayed(), "Esc in the picker closed the panel");

  // Enter picks: it applies at once, writes only the kind, and focus goes
  // back to the icon.
  await browser.keys("Enter");
  await optionIs("Unknown");
  await browser.keys("ArrowDown");
  await optionIs("Wormhole");
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await focused()) === "Kind of DEF-456: Wormhole", {
    timeoutMsg: "the pick never showed on the focused icon",
  });
  // Its row moved to the Wormholes section, focus with it (#360).
  assert.deepEqual(await sections(browser), ["Wormholes (2)", "ABC-123", "DEF-456"]);
  await (await (await signatureRow(browser, "DEF-456")).$("button=Leads to")).waitForExist({
    timeout: 10000,
  });
  await reopen();
  assert.equal(await kind("DEF-456"), "Wormhole");

  // The name commits on Enter, and focus stays in it.
  await (await name("DEF-456")).setValue("Forgotten Frontier");
  await browser.keys("Enter");
  assert.equal(await focused(), "INPUT");
  // Esc in a changed name puts it back and leaves the panel open.
  await (await name("DEF-456")).setValue("Typo");
  await browser.keys("Escape");
  // Esc shows the latest pushed name, and the commit's push may come a
  // moment after it.
  await waitForName("DEF-456", "Forgotten Frontier");
  assert.ok(await (await browser.$(panelSelector)).isDisplayed(), "Esc in a changed name closed the panel");
  await app.shot("edited");

  // The name is on the sig ID's line, and a long one stays there (#363).
  await resetPanelWidth(browser);
  const longName = "A very long name that can't fit beside the sig ID in the panel";
  await (await name("ABC-123")).setValue(longName);
  await browser.keys("Enter");
  for (const sig of ["ABC-123", "DEF-456"]) {
    const line = await signatureLine(browser, sig);
    assert.ok(line.oneLine, `${sig}'s row isn't one line`);
    assert.ok(line.nameWidth >= 60, `${sig}'s name is only ${line.nameWidth}px wide`);
  }
  // Tab goes as it reads: icon and sig ID, name, Leads to.
  const abcKind = await (await signatureRow(browser, "ABC-123")).$(".kind-toggle");
  await browser.execute((el) => el.focus(), abcKind);
  await browser.keys("Tab");
  assert.ok(await (await name("ABC-123")).isFocused(), "Tab from the icon didn't go to the name");
  await browser.keys("Tab");
  assert.equal(
    await browser.execute(() => document.activeElement?.textContent.trim()),
    "Leads to",
    "Tab from the name didn't go to Leads to",
  );

  // A peer's change shows under the line, at its full width.
  await (await name("ABC-123")).setValue("Mine");
  await browser.execute(async (system) => {
    const { invoke } = window.__TAURI_INTERNALS__;
    const { active_map: mapId } = await invoke("get_installation");
    await invoke("set_signature_name", { mapId, systemId: system, sigId: "ABC-123", name: "Theirs" });
  }, JITA);
  const note = await (await signatureRow(browser, "ABC-123")).$("p*=A peer changed this to");
  await note.waitForDisplayed({ timeoutMsg: "no peer note" });
  assert.ok((await signatureLine(browser, "ABC-123")).oneLine, "the note broke up the line");
  const [noteBox, rowBox] = await browser.execute(
    (p) => [p, p.closest(".row")].map((e) => e.getBoundingClientRect().width),
    note,
  );
  assert.ok(noteBox >= rowBox - 1, "the note doesn't have the line's full width");
  await app.shot("peer-note");
  await (await note.$("button=Use theirs")).click();
  await waitForName("ABC-123", "Theirs");
  await note.waitForExist({ reverse: true });

  // Closing the panel commits a name being edited.
  await (await name("ABC-123")).setValue("Big hole");
  await reopen();
  await waitForName("ABC-123", "Big hole");
  await waitForName("DEF-456", "Forgotten Frontier");
  assert.equal(await kind("ABC-123"), "Wormhole", "the name wrote only itself");

  // So does swapping it for another system's.
  await (await name("ABC-123")).setValue("Bigger hole");
  await amarr.click();
  await waitForPanel(browser, "System Amarr");
  await reopen();
  await waitForName("ABC-123", "Bigger hole");

  // Opening the Add box commits a name being edited elsewhere in the panel.
  await (await name("DEF-456")).setValue("Ruined Site");
  await (await signatures.$("button=Add")).click();
  const form = await signatures.$("form.staged");
  await form.waitForDisplayed();
  // What is typed in the Add box isn't dropped: the panel stays with it.
  await (await form.$("input[name=id]")).setValue("GHI-789");
  await (await browser.$(`${panelSelector} button[aria-label=Close]`)).click();
  await browser.waitUntil(
    () => browser.execute(() => document.activeElement?.getAttribute("name") === "id"),
    { timeout: 5000, timeoutMsg: "focus didn't go to the Add box" },
  );
  assert.ok(await form.isDisplayed(), "closing dropped the Add box's draft");
  await (await form.$("button=Cancel")).click();
  await form.waitForExist({ reverse: true });
  await reopen();
  await waitForName("DEF-456", "Ruined Site");

  // Leads to is a disclosure: focus stays on its toggle, Esc inside closes
  // it and puts focus back, and only one row has it open.
  const toggle = async (sig) => (await signatureRow(browser, sig)).$("button=Leads to");
  const expanded = async (sig) => (await toggle(sig)).getAttribute("aria-expanded");
  await browser.execute((el) => el.focus(), await toggle("ABC-123"));
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await expanded("ABC-123")) === "true", {
    timeoutMsg: "Leads to never opened",
  });
  assert.equal(
    await browser.execute(() => document.activeElement?.textContent.trim()),
    "Leads to",
    "opening Leads to moved focus",
  );
  await browser.keys("Tab");
  assert.equal(await focused(), "Leads to", "Tab didn't go into Leads to");
  await browser.keys("Escape");
  await browser.waitUntil(async () => (await expanded("ABC-123")) === "false", {
    timeoutMsg: "Esc didn't close Leads to",
  });
  assert.equal(
    await browser.execute(() => document.activeElement?.textContent.trim()),
    "Leads to",
    "focus didn't go back to the toggle",
  );
  assert.ok(await (await browser.$(panelSelector)).isDisplayed(), "Esc closed the panel too");

  // It is one of the window's disclosure menus: opening it closes the Map
  // menu, by keyboard too (no press outside the Map menu to close it).
  const mapToggle = await mapMenuToggle(browser);
  await browser.execute((el) => el.focus(), mapToggle);
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await mapToggle.getAttribute("aria-expanded")) === "true", {
    timeoutMsg: "the Map menu never opened",
  });
  await browser.execute((el) => el.focus(), await toggle("ABC-123"));
  await browser.keys("Enter");
  await browser.waitUntil(async () => (await expanded("ABC-123")) === "true", {
    timeoutMsg: "Leads to never opened over the Map menu",
  });
  await browser.waitUntil(async () => (await mapToggle.getAttribute("aria-expanded")) === "false", {
    timeoutMsg: "opening Leads to left the Map menu open",
  });

  // Only one row has it open: another row's toggle opens its own in its place.
  await (await toggle("DEF-456")).click();
  await browser.waitUntil(async () => (await expanded("DEF-456")) === "true", {
    timeoutMsg: "Leads to on DEF-456 never opened",
  });
  assert.equal(await expanded("ABC-123"), "false", "two rows have Leads to open");
  await app.shot("leads-to");

  // A click outside closes it.
  await (await browser.$(`${panelSelector} h2`)).click();
  await browser.waitUntil(async () => (await expanded("DEF-456")) === "false", {
    timeoutMsg: "a click outside didn't close Leads to",
  });
});
