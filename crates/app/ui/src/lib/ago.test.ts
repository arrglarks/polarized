import { describe, expect, it } from "vitest";
import { agoText } from "./ago";

const NOW = 1_800_000_000_000;

describe("agoText", () => {
  it("rounds to the unit that reads naturally", () => {
    expect(agoText(NOW - 20_000, NOW)).toBe("just now");
    expect(agoText(NOW - 5 * 60_000, NOW)).toBe("5 min ago");
    expect(agoText(NOW - 3 * 3_600_000, NOW)).toBe("3 h ago");
    expect(agoText(NOW - 3 * 86_400_000, NOW)).toBe("3 days ago");
  });

  it("treats a time ahead of the clock as now", () => {
    expect(agoText(NOW + 5_000, NOW)).toBe("just now");
  });
});
