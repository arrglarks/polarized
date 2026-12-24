import { describe, expect, it } from "vitest";
import type { FeedFailure, KillFeed, KillFeedState } from "./bindings";
import { feedsBadge, killFeedHelp, killFeedText } from "./zkillboard";

const NOW = 1_800_000_000_000;
const SECOND = 1_000;
const MINUTE = 60 * SECOND;

describe("zKillboard in the Network menu", () => {
  it("reads, with the latest kill's age", () => {
    const state: KillFeedState = { kind: "Reading", latest_at: NOW - MINUTE };
    expect(killFeedText(state, NOW)).toBe("reading, latest kill 1 min ago");
    expect(killFeedHelp(state, NOW)).toBe(
      "This computer reads zKillboard's feed for the map's other members.",
    );
    expect(killFeedText({ kind: "Reading", latest_at: null }, NOW)).toBe(
      "reading, no recent kills",
    );
  });

  it("says how much there is to catch up on", () => {
    const text = (minutes_to_go: number | null) =>
      killFeedText({ kind: "CatchingUp", minutes_to_go }, NOW);
    expect(text(100)).toBe("catching up, 1 h 40 min to go");
    expect(text(120)).toBe("catching up, 2 h to go");
    expect(text(3)).toBe("catching up, 3 min to go");
    expect(text(null)).toBe("catching up");
    expect(killFeedHelp({ kind: "CatchingUp", minutes_to_go: 100 }, NOW)).toBe(
      "Reading the last 3 hours of kills. Newer ones are still missing.",
    );
  });

  it("comes from another member, with the latest kill's age", () => {
    const state: KillFeedState = { kind: "FromAnotherMember", latest_at: NOW - MINUTE };
    expect(killFeedText(state, NOW)).toBe("from another member, latest kill 1 min ago");
    expect(killFeedText({ ...state, latest_at: null }, NOW)).toBe("from another member");
    expect(killFeedHelp(state, NOW)).toBe(
      "Another member reads zKillboard's feed and passes the kills on.",
    );
  });

  it("says how long there has been no news and when this computer starts", () => {
    const state: KillFeedState = {
      kind: "NoNews",
      since: NOW - 2 * MINUTE,
      reads_at: NOW + 50 * SECOND,
    };
    expect(killFeedText(state, NOW)).toBe("no news for 2 min");
    expect(killFeedHelp(state, NOW)).toBe(
      "Nobody has sent kills for a while. This computer starts reading within a minute.",
    );
  });

  it("says so if nobody has sent anything since it started", () => {
    const state: KillFeedState = { kind: "NoNews", since: null, reads_at: NOW + 130 * SECOND };
    expect(killFeedText(state, NOW)).toBe("no news yet");
    expect(killFeedHelp(state, NOW)).toBe(
      "Nobody has sent kills yet. This computer starts reading within 3 min.",
    );
  });

  it("is paused while no character is switched on for a gated map", () => {
    expect(killFeedText({ kind: "Paused" }, NOW)).toBe("paused");
    expect(killFeedHelp({ kind: "Paused" }, NOW)).toBe(
      "No character is switched on for this map, so it gets no kills.",
    );
  });

  it("isn't read without a map, which needs no explanation", () => {
    expect(killFeedText({ kind: "NoMap" }, NOW)).toBe("not read without a map");
    expect(killFeedHelp({ kind: "NoMap" }, NOW)).toBeNull();
  });

  it("is off, and says where to turn it on and what still goes on", () => {
    expect(killFeedText({ kind: "Off" }, NOW)).toBe("off");
    expect(killFeedHelp({ kind: "Off" }, NOW)).toBe(
      "Kills are off on this computer. Turn them on in Settings. Kills other members send are still passed on.",
    );
  });
});

describe("zKillboard not reached", () => {
  const notReached = (failure: FeedFailure, retry_at: number): KillFeedState => ({
    kind: "NotReached",
    latest_at: NOW - 14 * MINUTE,
    failure,
    retry_at,
  });

  it("says why and when it is tried again", () => {
    const state = notReached({ kind: "TimedOut" }, NOW + 40 * SECOND);
    expect(killFeedText(state, NOW)).toBe("not reached, latest kill 14 min ago");
    expect(killFeedHelp(state, NOW)).toBe(
      "zKillboard not reached: timed out. Trying again in 40 s. No other member is sending kills either.",
    );
    expect(killFeedHelp(state, NOW + 41 * SECOND)).toContain(": timed out. Trying again now. No");
  });

  it("names each failure", () => {
    const help = (failure: FeedFailure) => killFeedHelp(notReached(failure, NOW), NOW);
    expect(help({ kind: "Unreachable" })).toContain("not reached: couldn't connect.");
    expect(help({ kind: "Status", code: 503 })).toContain("not reached: returned HTTP 503.");
    expect(help({ kind: "Junk" })).toContain("not reached: returned junk.");
  });

  it("has no age without a recent kill", () => {
    const state: KillFeedState = {
      kind: "NotReached",
      latest_at: null,
      failure: { kind: "Unreachable" },
      retry_at: NOW,
    };
    expect(killFeedText(state, NOW)).toBe("not reached");
  });
});

describe("zKillboard blocking this computer", () => {
  const blocked = (asked: boolean, until: number): KillFeedState => ({
    kind: "Blocked",
    latest_at: NOW - 14 * MINUTE,
    until,
    asked,
  });

  it("says how long zKillboard asked to wait", () => {
    const state = blocked(true, NOW + 12 * MINUTE);
    expect(killFeedText(state, NOW)).toBe("blocked, latest kill 14 min ago");
    expect(killFeedHelp(state, NOW)).toBe(
      "zKillboard asked this computer to wait. Trying again in 12 min. No other member is sending kills either.",
    );
  });

  it("doesn't say zKillboard asked for a wait it didn't name", () => {
    expect(killFeedHelp(blocked(false, NOW + 60 * MINUTE), NOW)).toBe(
      "zKillboard refuses this computer's requests and doesn't say for how long. Trying again in 1 h. No other member is sending kills either.",
    );
  });
});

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
