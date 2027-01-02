import { describe, expect, it } from "vitest";
import type { KillFeed, KillFeedState } from "./bindings";
import { feedsTrouble } from "./feeds";

const NOW = 1_800_000_000_000;

describe("the feeds that have failed", () => {
  const latest_at = null;
  const feed = (state: KillFeedState, danger: boolean): KillFeed => ({ state, danger });
  const reading = feed({ kind: "Reading", latest_at }, false);
  const notReached = feed(
    { kind: "NotReached", latest_at, failure: { kind: "TimedOut" }, retry_at: NOW },
    true,
  );
  const blocked = feed({ kind: "Blocked", latest_at, until: NOW, asked: true }, true);

  it("are those in danger only, and why", () => {
    expect(feedsTrouble(false, reading)).toBeNull();
    expect(feedsTrouble(false, null)).toBeNull();
    expect(feedsTrouble(false, notReached)).toBe("zKillboard not reached");
    expect(feedsTrouble(false, blocked)).toBe("zKillboard blocks this computer");
    expect(feedsTrouble(true, reading)).toBe("EVE-Scout not reached");
    expect(feedsTrouble(true, notReached)).toBe("EVE-Scout not reached, zKillboard not reached");
  });
});
