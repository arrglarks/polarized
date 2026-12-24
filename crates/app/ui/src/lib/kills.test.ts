import { describe, expect, it } from "vitest";
import type { Kills } from "./bindings";
import {
  heat,
  iskText,
  killAge,
  killsBySystem,
  moreText,
  sinceText,
  stripAge,
  stripTitle,
  totalKills,
} from "./kills";

const NOW = 1_800_000_000_000;
const MINUTE = 60_000;
const SECOND = 1_000;

const JITA = 30000142;
const AMARR = 30002187;
const HEK = 30002053;

const topic: Kills = {
  map_id: "a",
  feed: { state: { kind: "Reading", latest_at: NOW }, danger: false },
  systems: [
    { system_id: JITA, count: 3, latest_at: NOW - 40 * MINUTE, newest: [] },
    { system_id: AMARR, count: 2, latest_at: NOW - 5 * MINUTE, newest: [] },
  ],
};

describe("killsBySystem", () => {
  it("has the systems of the map that is shown", () => {
    expect(killsBySystem(topic, "a").get(JITA)?.count).toBe(3);
  });

  it("is empty for another map's kills, or before any arrived", () => {
    expect(killsBySystem(topic, "b").size).toBe(0);
    expect(killsBySystem(null, "a").size).toBe(0);
  });
});

describe("totalKills", () => {
  const bySystem = killsBySystem(topic, "a");

  it("adds up the systems' kills and takes the latest", () => {
    expect(totalKills(bySystem, [JITA, HEK, AMARR])).toEqual({
      count: 5,
      latest_at: NOW - 5 * MINUTE,
    });
  });

  it("is null without kills, so there is no strip", () => {
    expect(totalKills(bySystem, [HEK])).toBeNull();
    expect(totalKills(bySystem, [])).toBeNull();
  });
});

describe("stripAge", () => {
  it("is minutes, then hours and minutes", () => {
    expect(stripAge(NOW - 30 * SECOND, NOW)).toBe("0m");
    expect(stripAge(NOW - 24 * MINUTE, NOW)).toBe("24m");
    expect(stripAge(NOW - 60 * MINUTE, NOW)).toBe("1h00");
    expect(stripAge(NOW - 71 * MINUTE, NOW)).toBe("1h11");
    expect(stripAge(NOW - 125 * MINUTE, NOW)).toBe("2h05");
  });

  it("treats a time ahead of the clock as now", () => {
    expect(stripAge(NOW + 5 * MINUTE, NOW)).toBe("0m");
  });
});

describe("heat", () => {
  it("is hot for 15 minutes, warm up to an hour, then cold", () => {
    expect(heat(NOW, NOW)).toBe("hot");
    expect(heat(NOW - 15 * MINUTE + SECOND, NOW)).toBe("hot");
    expect(heat(NOW - 15 * MINUTE, NOW)).toBe("warm");
    expect(heat(NOW - 60 * MINUTE + SECOND, NOW)).toBe("warm");
    expect(heat(NOW - 60 * MINUTE, NOW)).toBe("cold");
  });
});

describe("stripTitle", () => {
  it("says it in full and names zKillboard", () => {
    expect(stripTitle({ count: 3, latest_at: NOW - 24 * MINUTE }, NOW)).toBe(
      "3 kills in the last 3 hours, the latest 24 min ago (zKillboard)",
    );
    expect(stripTitle({ count: 14, latest_at: NOW - 71 * MINUTE }, NOW)).toBe(
      "14 kills in the last 3 hours, the latest 1 h 11 min ago (zKillboard)",
    );
    expect(stripTitle({ count: 1, latest_at: NOW - 10 * SECOND }, NOW)).toBe(
      "1 kill in the last 3 hours, less than a minute ago (zKillboard)",
    );
    expect(stripTitle({ count: 2, latest_at: NOW - 60 * MINUTE }, NOW)).toBe(
      "2 kills in the last 3 hours, the latest 1 h ago (zKillboard)",
    );
  });
});

describe("killAge", () => {
  it("is minutes, then hours and minutes", () => {
    expect(killAge(NOW - 30 * SECOND, NOW)).toBe("<1 min");
    expect(killAge(NOW - 24 * MINUTE, NOW)).toBe("24 min");
    expect(killAge(NOW - 60 * MINUTE, NOW)).toBe("1 h");
    expect(killAge(NOW - 125 * MINUTE, NOW)).toBe("2 h 5 min");
  });
});

describe("iskText", () => {
  it("is short, in thousands, millions or billions", () => {
    expect(iskText(406_988)).toBe("407K");
    expect(iskText(12_400_000)).toBe("12M");
    expect(iskText(5_250_000_000)).toBe("5.3B");
    expect(iskText(112_000_000_000)).toBe("112.0B");
  });

  it("goes up a unit rather than say a thousand of one", () => {
    expect(iskText(999_499)).toBe("999K");
    expect(iskText(999_500)).toBe("1M");
    expect(iskText(999_600_000)).toBe("1.0B");
  });

  it("doesn't make a small value bigger", () => {
    expect(iskText(0)).toBe("0");
    expect(iskText(640)).toBe("640");
  });
});

describe("the list's words", () => {
  it("say how many there were in all, and where that is from", () => {
    expect(sinceText(14)).toBe("14 in 3 h, from zKillboard");
  });

  it("say how many aren't listed, if any", () => {
    expect(moreText({ count: 14, newest: Array(10).fill(null) })).toBe("4 more on zKillboard");
    expect(moreText({ count: 10, newest: Array(10).fill(null) })).toBeNull();
    expect(moreText({ count: 1, newest: Array(1).fill(null) })).toBeNull();
  });
});
