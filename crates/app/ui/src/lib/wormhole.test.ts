import { describe, expect, test } from "vitest";
import type { ConnectionLine } from "./bindings";
import {
  connectionLabel,
  countdown,
  eolReportText,
  eolStageText,
  fromLocalInput,
  lifeState,
  lifetimeText,
  mapLabel,
  massText,
  overriddenText,
  toLocalInput,
  warningMark,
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
    inferred_hole_type: null,
    possible_hole_types: null,
    class: null,
    class_inferred: false,
    class_from_hole_type: false,
    size: null,
    size_inferred: false,
    size_from_hole_type: false,
    no_type_fits: false,
    overridden_class: null,
    overridden_size: null,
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
    estimate: { eol4h_at: T0 + 20 * H, eol1h_at: T0 + 23 * H, expires_at: T0 + 24 * H },
    size: null,
    size_inferred: false,
    size_from_hole_type: false,
    overridden_size: null,
    warning: false,
    eve_scout_entry: null,
    ...over,
  };
}

describe("lifeState", () => {
  test("is fresh, then EOL 4h, then EOL 1h, then likely expired, each from its time", () => {
    const l = line();
    expect(lifeState(l, T0)).toBe("fresh");
    expect(lifeState(l, T0 + 20 * H - 1)).toBe("fresh");
    expect(lifeState(l, T0 + 20 * H)).toBe("eol4h");
    expect(lifeState(l, T0 + 23 * H - 1)).toBe("eol4h");
    expect(lifeState(l, T0 + 23 * H)).toBe("eol1h");
    expect(lifeState(l, T0 + 24 * H - 1)).toBe("eol1h");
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
  test("shows no lifetime while fresh, and counts down to expiry in both EOL stages", () => {
    expect(connectionLabel(line(), T0 + 18 * H)).toBe("");
    expect(connectionLabel(line(), T0 + 21 * H)).toBe("EOL · 3h 00m");
    expect(connectionLabel(line(), T0 + 23 * H + 30 * 60_000)).toBe(
      "EOL · 30m 00s",
    );
    expect(connectionLabel(line(), T0 + 25 * H)).toBe("likely expired");
  });

  test("adds the reported mass, and says nothing more for collapsed ones", () => {
    const crit = line({
      reported: { eol: null, mass: { mass: "Critical", at: T0 }, collapsed: null },
    });
    expect(connectionLabel(crit, T0 + 18 * H)).toBe("crit");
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

describe("connectionLabel reaching EOL 4h (#179)", () => {
  test("never counts down to EOL, so reaching it doesn't read as a reset", () => {
    for (const opts of [{}, { onMap: true }]) {
      expect(connectionLabel(line(), T0 + 15 * H, opts)).toBe("");
      expect(connectionLabel(line(), T0 + 20 * H - 1, opts)).toBe("");
      expect(connectionLabel(line(), T0 + 20 * H, opts)).toBe("EOL · 4h 00m");
      expect(connectionLabel(line(), T0 + 20 * H + 60_000, opts)).toBe("EOL · 3h 59m");
    }
  });
});

describe("connectionLabel on the map", () => {
  const onMap = { onMap: true };

  test("doesn't change the EOL, likely expired or collapsed labels", () => {
    expect(connectionLabel(line(), T0 + 23 * H + 30 * 60_000, onMap)).toBe(
      "EOL · 30m 00s",
    );
    expect(connectionLabel(line(), T0 + 25 * H, onMap)).toBe("likely expired");
    expect(connectionLabel(line({ collapsed: true }), T0, onMap)).toBe("collapsed");
  });
});

describe("connectionLabel on the map with a size", () => {
  const onMap = { onMap: true };
  const xl = (over: Partial<ConnectionLine> = {}) => line({ size: "XL", ...over });

  test("shows the size first, even with nothing else to show", () => {
    expect(connectionLabel(xl(), T0, onMap)).toBe("XL");
    expect(connectionLabel(xl({ estimate: null }), T0, onMap)).toBe("XL");
  });

  test("puts the size before the EOL countdown and the reported mass", () => {
    const reduced = xl({
      reported: { eol: null, mass: { mass: "Reduced", at: T0 }, collapsed: null },
    });
    expect(connectionLabel(reduced, T0, onMap)).toBe("XL · reduced");
    expect(connectionLabel(xl(), T0 + 18 * H, onMap)).toBe("XL");
    expect(connectionLabel(xl(), T0 + 21 * H, onMap)).toBe("XL · EOL · 3h 00m");
  });

  test("shows only collapsed for a collapsed line", () => {
    expect(connectionLabel(xl({ collapsed: true }), T0, onMap)).toBe("collapsed");
  });
});

describe("mapLabel (#259)", () => {
  test("splits the size off, marked inferred when it is", () => {
    const reduced = { eol: null, mass: { mass: "Reduced" as const, at: T0 }, collapsed: null };
    expect(mapLabel(line({ size: "L", size_inferred: true, reported: reduced }), T0)).toEqual({
      size: { text: "L", inferred: true },
      rest: "reduced",
    });
    expect(mapLabel(line({ size: "XL" }), T0 + 21 * H)).toEqual({
      size: { text: "XL", inferred: false },
      rest: "EOL · 3h 00m",
    });
  });

  test("has no size when none is known, and only collapsed once collapsed", () => {
    expect(mapLabel(line(), T0)).toEqual({ size: null, rest: "" });
    expect(mapLabel(line({ size: "XL", collapsed: true }), T0)).toEqual({
      size: null,
      rest: "collapsed",
    });
  });
});

describe("details", () => {
  test("lifetimes read as hours and minutes", () => {
    expect(lifetimeText(24 * 60)).toBe("24h");
    expect(lifetimeText(270)).toBe("4h 30m");
  });

  test("EOL stages read as the game shows them", () => {
    expect(eolStageText("Eol4h")).toBe("EOL 4h");
    expect(eolStageText("Eol1h")).toBe("EOL 1h");
  });

  test("an EOL report says when, and credits EVE-Scout for a scout's", () => {
    const report = { stage: "Eol4h" as const, at: T0, by_eve_scout: false };
    expect(eolReportText(report, "3 min ago")).toBe("EOL 4h reported 3 min ago");
    expect(eolReportText({ ...report, by_eve_scout: true }, "3 min ago")).toBe(
      "EOL 4h reported 3 min ago by EVE-Scout",
    );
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

describe("warnings (#261)", () => {
  test("an overridden hand-set value names itself and what counts instead", () => {
    expect(overriddenText("Class", "C5", "C1")).toBe(
      "Class was set to C5 by hand, but it is C1.",
    );
    expect(overriddenText("Size", "S", "L")).toBe("Size was set to S by hand, but it is L.");
  });

  test("the map line shows one ⚠ for a conflict, a warning or both", () => {
    expect(warningMark({ conflict: false, warning: false })).toBe("");
    expect(warningMark({ conflict: true, warning: false })).toBe("⚠");
    expect(warningMark({ conflict: false, warning: true })).toBe("⚠");
    expect(warningMark({ conflict: true, warning: true })).toBe("⚠");
  });
});
