/**
 * `browser.waitUntil` with a message made when it gives up, so that it can
 * say what was there last.
 */
export async function waitUntil(browser, check, message, options = {}) {
  try {
    await browser.waitUntil(check, options);
  } catch (e) {
    if (e.code !== "WAIT_UNTIL_TIMEOUT") throw e;
    throw new Error(message(), { cause: e });
  }
}
