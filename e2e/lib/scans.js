// Probe scanner results as EVE copies them, from the runtime and app tests
// (crates/app/tests/it/signatures.rs).

export const FULL_SCAN =
  "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n" +
  "DEF-456\tCosmic Signature\t\t\t12.5%\t18.04 AU\n";

/** FULL_SCAN without DEF-456. */
export const SMALLER_SCAN = "ABC-123\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n";

/**
 * Pastes `text` as Ctrl+V does: a `paste` event carrying it. WebDriver
 * can't put text on the clipboard for a key press, so the event is made
 * here; the real clipboard is covered by the clipboard test.
 */
export function paste(browser, text) {
  return browser.execute((text) => {
    const data = new DataTransfer();
    data.setData("text/plain", text);
    document.body.dispatchEvent(
      new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }),
    );
  }, text);
}

/** A scan with a wormhole signature for each of `ids`, all resolved. */
export function wormholeScan(...ids) {
  return ids
    .map((id) => `${id}\tCosmic Signature\tWormhole\tUnstable Wormhole\t100.0%\t4.21 AU\n`)
    .join("");
}
