/**
 * What the two public feeds, EVE-Scout's and zKillboard's, have in common
 * in the UI.
 */
import type { FeedFailure, KillFeed } from "./bindings";

/**
 * What a click on a link to a feed's website does: `open` opens it in the
 * system's default browser. The webview won't follow the link itself (#283).
 */
export function opensWebsite(open: () => Promise<unknown>) {
  return async (event: MouseEvent, onError: (e: unknown) => void) => {
    event.preventDefault();
    try {
      await open();
    } catch (e) {
      onError(e);
    }
  };
}

/** Why a request to a feed failed. */
export function failureText(failure: FeedFailure): string {
  switch (failure.kind) {
    case "TimedOut":
      return "timed out";
    case "Unreachable":
      return "couldn't connect";
    case "Status":
      return `returned HTTP ${failure.code}`;
    case "Junk":
      return "returned junk";
    case "Empty":
      return "returned an empty list";
  }
}

/**
 * Which of the feeds have failed, for the Network button and its menu, such
 * as "EVE-Scout not reached", or `null` for none. `eveScout` is whether EVE-Scout's feed
 * is a danger; `kills` is `null` until its state has arrived.
 */
export function feedsTrouble(eveScout: boolean, kills: KillFeed | null): string | null {
  const reasons = eveScout ? ["EVE-Scout not reached"] : [];
  if (kills?.danger) {
    const blocked = kills.state.kind === "Blocked";
    reasons.push(blocked ? "zKillboard blocks this computer" : "zKillboard not reached");
  }
  return reasons.length === 0 ? null : reasons.join(", ");
}
