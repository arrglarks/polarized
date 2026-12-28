/**
 * How long to wait, in ms, for something that is written to disk first. The
 * app shows most changes only once they are safely there, and WebKit's
 * processes write on after the app has ended. While other programs write a
 * lot, one such write can stall for seconds, and a change can take several
 * (#564). A wait with no write in it keeps the default limit (`waitforTimeout`
 * in harness.js).
 */
export const WRITE_TIMEOUT = 30000;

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
