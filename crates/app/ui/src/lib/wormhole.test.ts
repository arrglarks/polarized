import { describe, expect, test } from "vitest";
import type { ConnectionLine } from "./bindings";
import {
  connectionLabel,
  countdown,
  fromLocalInput,
  lifeState,
  lifetimeText,
  massText,
  toLocalInput,
} from "./wormhole";

const H = 60 * 60 * 1000;
const T0 = Date.UTC(2026, 11, 7, 12, 0, 0);

function line(over: Partial<ConnectionLine> = {}): ConnectionLine {
  const end = (system: number) => ({
    system,
    sig_id: null,
    hole_type: null,
    details: null,
    founding: false,
    claimable: [],
    conflict: false,
  });
  return {
    id: "1:2",
    a: 1,
    b: 2,
    collapsed: false,
    a_wormhole: end(1),
    b_wormhole: end(2),
    first_seen: T0,
    reported: { eol: null, mass: null, collapsed: null },
    estimate: { eol_at: T0 + 20 * H, expires_at: T0 + 24 * H },
    ...over,
  };
}

describe("lifeState", () => {
  test("is fresh before the EOL time, EOL from it and likely expired from expiry", () => {
    const l = line();
    expect(lifeState(l, T0)).toBe("fresh");
    expect(lifeState(l, T0 + 20 * H - 1)).toBe("fresh");
    expect(lifeState(l, T0 + 20 * H)).toBe("eol");
    expect(lifeState(l, T0 + 24 * H)).toBe("expired");
  });

  test("collapsed wins over any estimate, and no estimate is unknown", () => {
    expect(lifeState(line({ collapsed: true, estimate: null }), T0)).toBe(
      "collapsed",
    );
    expect(lifeState(line({ estimate: null }), T0)).toBe("unknown");
  });
});

describe("countdown", () => {
  test("shows hours and minutes, then minutes and seconds in the last hour", () => {
    expect(countdown(23 * H + 59 * 60_000 + 59_000)).toBe("23h 59m");
    expect(countdown(H)).toBe("1h 00m");
    expect(countdown(H - 1000)).toBe("59m 59s");
    expect(countdown(5_000)).toBe("0m 05s");
    expect(countdown(0)).toBe("0m 00s");
    expect(countdown(-5_000)).toBe("0m 00s");
  });
});

describe("connectionLabel", () => {
  test("counts down to EOL while fresh, and to expiry once EOL", () => {
    expect(connectionLabel(line(), T0 + 18 * H)).toBe("EOL in 2h 00m");
    expect(connectionLabel(line(), T0 + 23 * H + 30 * 60_000)).toBe(
      "EOL · 30m 00s",
    );
    expect(connectionLabel(line(), T0 + 25 * H)).toBe("likely expired");
  });

  test("adds the reported mass, and says nothing more for collapsed ones", () => {
    const crit = line({
      reported: { eol: null, mass: { mass: "Critical", at: T0 }, collapsed: null },
    });
    expect(connectionLabel(crit, T0 + 18 * H)).toBe("EOL in 2h 00m · crit");
    const reduced = line({
      estimate: null,
      reported: { eol: null, mass: { mass: "Reduced", at: T0 }, collapsed: null },
    });
    expect(connectionLabel(reduced, T0)).toBe("reduced");
    expect(connectionLabel(line({ estimate: null }), T0)).toBe("");
    expect(
      connectionLabel(line({ collapsed: true, estimate: null }), T0),
    ).toBe("collapsed");
  });
});

describe("connectionLabel on the map, with the EOL threshold", () => {
  const THRESHOLD = 240;

  test("leaves out the countdown while EOL is more than the threshold away", () => {
    const crit = line({
      reported: { eol: null, mass: { mass: "Critical", at: T0 }, collapsed: null },
    });
    expect(connectionLabel(crit, T0 + 15 * H, THRESHOLD)).toBe("crit");
    expect(connectionLabel(line(), T0 + 15 * H, THRESHOLD)).toBe("");
    expect(connectionLabel(line(), T0 + 16 * H - 1, THRESHOLD)).toBe("");
  });

  test("shows the countdown once EOL is within the threshold, boundary included", () => {
    expect(connectionLabel(line(), T0 + 16 * H, THRESHOLD)).toBe("EOL in 4h 00m");
    expect(connectionLabel(line(), T0 + 18 * H, THRESHOLD)).toBe("EOL in 2h 00m");
  });

  test("doesn't change the EOL, likely expired or collapsed labels", () => {
    for (const minutes of [1, THRESHOLD, 1440]) {
      expect(connectionLabel(line(), T0 + 23 * H + 30 * 60_000, minutes)).toBe(
        "EOL · 30m 00s",
      );
      expect(connectionLabel(line(), T0 + 25 * H, minutes)).toBe("likely expired");
      expect(
        connectionLabel(line({ collapsed: true }), T0, minutes),
      ).toBe("collapsed");
    }
  });
});

describe("details", () => {
  test("lifetimes read as hours and minutes", () => {
    expect(lifetimeText(24 * 60)).toBe("24h");
    expect(lifetimeText(270)).toBe("4h 30m");
  });

  test("masses read in millions or billions of kg", () => {
    expect(massText(3_300_000_000)).toBe("3.3B kg");
    expect(massText(375_000_000)).toBe("375M kg");
    expect(massText(5_000_000)).toBe("5M kg");
    expect(massText(900)).toBe("900 kg");
  });
});

describe("local date inputs", () => {
  test("round-trip a moment to the minute", () => {
    const t = Date.UTC(2026, 11, 7, 12, 34, 0);
    const text = toLocalInput(t);
    expect(text).toMatch(/^\d{4}-\d\d-\d\dT\d\d:\d\d$/);
    expect(fromLocalInput(text)).toBe(t);
  });

  test("blank or broken text is no moment", () => {
    expect(fromLocalInput("")).toBeNull();
    expect(fromLocalInput("soon")).toBeNull();
  });
});
