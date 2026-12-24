import { describe, expect, it } from "vitest";
import type { Kills } from "./bindings";
import { heat, killsBySystem, stripAge, stripTitle, totalKills } from "./kills";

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
    { system_id: JITA, count: 3, latest_at: NOW - 40 * MINUTE },
    { system_id: AMARR, count: 2, latest_at: NOW - 5 * MINUTE },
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
