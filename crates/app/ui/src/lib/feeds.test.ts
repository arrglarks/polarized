import { describe, expect, it } from "vitest";
import type { KillFeed, KillFeedState } from "./bindings";
import { feedsBadge } from "./feeds";

const NOW = 1_800_000_000_000;

describe("the Network button's badge", () => {
  const latest_at = null;
  const feed = (state: KillFeedState, danger: boolean): KillFeed => ({ state, danger });
  const reading = feed({ kind: "Reading", latest_at }, false);
  const notReached = feed(
    { kind: "NotReached", latest_at, failure: { kind: "TimedOut" }, retry_at: NOW },
    true,
  );
  const blocked = feed({ kind: "Blocked", latest_at, until: NOW, asked: true }, true);

  it("is there for the feeds in danger only, and says which and why", () => {
    expect(feedsBadge(false, reading)).toBeNull();
    expect(feedsBadge(false, null)).toBeNull();
    expect(feedsBadge(false, notReached)).toBe("zKillboard not reached");
    expect(feedsBadge(false, blocked)).toBe("zKillboard blocks this computer");
    expect(feedsBadge(true, reading)).toBe("EVE-Scout not reached");
    expect(feedsBadge(true, notReached)).toBe("EVE-Scout not reached, zKillboard not reached");
  });
});
