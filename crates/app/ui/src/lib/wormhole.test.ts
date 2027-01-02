import { describe, expect, test } from "vitest";
import type { ConnectionLine } from "./bindings";
import { ALL_PARTS, type LinePart } from "./lineParts";
import {
  connectionLabel,
  countdown,
  eolReportText,
  eolStageText,
  firstSeenAt,
  fromLocalInput,
  lifeState,
  lifetimeText,
  massText,
  overriddenText,
  shortLabel,
  shortState,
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
    claimable: [],
    inferred_hole_type: null,
    possible_hole_types: null,
    class: null,
    no_type_fits: false,
    overridden_class: null,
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
    size_given: false,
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
    const labels = (at: number) => [connectionLabel(line(), at), shortLabel(line(), at)?.rest ?? ""];
    expect(labels(T0 + 15 * H)).toEqual(["", ""]);
    expect(labels(T0 + 20 * H - 1)).toEqual(["", ""]);
    expect(labels(T0 + 20 * H)).toEqual(["EOL · 4h 00m", "4h"]);
    expect(labels(T0 + 20 * H + 60_000)).toEqual(["EOL · 3h 59m", "3h"]);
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

  test("first seen commits a whole moment, and refuses a partial one with why", () => {
    const t = Date.UTC(2026, 11, 7, 12, 34, 0);
    expect(firstSeenAt(toLocalInput(t))).toBe(t);
    expect(() => firstSeenAt("")).toThrow("Enter a date and a time.");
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

describe("shortLabel", () => {
  const text = (l: ConnectionLine, now: number, conflict = false) => {
    const label = shortLabel(l, now, { conflict });
    return label && [label.mark, label.size?.text, label.rest].filter(Boolean).join("|");
  };

  test("shows the size, the higher unit of the time left at end of life, and the mass left (#805)", () => {
    const at = (left: number) => T0 + 24 * H - left * 60_000;
    const left = (mass: "Reduced" | "Critical") => ({ eol: null, mass: { mass, at: T0 }, collapsed: null });

    expect(text(line({ size: "XL", reported: left("Reduced") }), at(3 * 60 + 53))).toBe("XL|3h · <50%");
    expect(text(line({ size: "M", reported: left("Critical") }), at(41.98))).toBe("M|41m · <10%");
    expect(text(line({ size: "XL" }), T0)).toBe("XL");
    expect(text(line({ size: "XL", estimate: null }), T0)).toBe("XL");
  });

  test("reads as a wormhole's row, with the size and ⚠ in front (#688 D23)", () => {
    const reported = { eol: null, mass: { mass: "Reduced" as const, at: T0 }, collapsed: null };
    expect(text(line({ size: "XL", warning: true, reported }), T0 + 20 * H + 1)).toBe("⚠|XL|3h · <50%");
    expect(text(line(), T0, true)).toBe("⚠");
    expect(text(line({ size: "L" }), T0 + 25 * H)).toBe("expired");
    expect(text(line({ collapsed: true }), T0)).toBe("collapsed");
  });

  test("marks an inferred size as inferred", () => {
    expect(shortLabel(line({ size: "L", size_inferred: true }), T0)?.size).toEqual({ text: "L", inferred: true });
  });

  test("is nothing when there is nothing to show", () => {
    expect(shortLabel(line(), T0)).toBeNull();
  });

  describe("with parts switched off (#586)", () => {
    const at3h = T0 + 20 * H + 1;
    const reported = { eol: null, mass: { mass: "Reduced" as const, at: T0 }, collapsed: null };
    const full = line({ size: "XL", reported });
    /** What `l` says with `off` switched off. */
    const without = (off: LinePart[], l: ConnectionLine, now: number, conflict = false) => {
      const parts = { ...ALL_PARTS, ...Object.fromEntries(off.map((part) => [part, false])) };
      const label = shortLabel(l, now, { conflict, parts });
      return label && [label.mark, label.size?.text, label.rest].filter(Boolean).join("|");
    };

    test("leaves out those and no others", () => {
      expect(without([], full, at3h)).toBe("XL|3h · <50%");
      expect(without(["size"], full, at3h)).toBe("3h · <50%");
      expect(without(["timeLeft"], full, at3h)).toBe("XL|<50%");
      expect(without(["mass"], full, at3h)).toBe("XL|3h");
      expect(without(["signature"], full, at3h)).toBe("XL|3h · <50%");
      expect(without(["size", "timeLeft", "mass"], full, at3h)).toBeNull();
    });

    test("always says ⚠ and collapsed", () => {
      const all: LinePart[] = ["signature", "size", "timeLeft", "mass"];
      expect(without(all, full, at3h, true)).toBe("⚠");
      expect(without(all, line({ collapsed: true, warning: true }), T0)).toBe("⚠|collapsed");
    });

    test("an expired line without its time left says nothing in its place", () => {
      expect(without(["timeLeft"], full, T0 + 25 * H)).toBeNull();
      expect(without(["timeLeft"], full, T0 + 25 * H, true)).toBe("⚠");
      expect(without(["size", "mass"], full, T0 + 25 * H)).toBe("expired");
    });
  });
});

// #588 (spec #585 W8): what a closed wormhole row ends in.
describe("shortState", () => {
  const MIN = 60 * 1000;
  /** What it reads as, without its style. */
  const text = (l: Parameters<typeof shortState>[0], now: number) => {
    const { size, rest } = shortState(l, now);
    return [size?.text, rest].filter(Boolean).join(" · ");
  };
  const crit = { eol: null, mass: { mass: "Critical" as const, at: T0 }, collapsed: null };
  const reduced = { eol: null, mass: { mass: "Reduced" as const, at: T0 }, collapsed: null };

  test("a fresh hole shows its size alone, and one nothing is known of nothing", () => {
    expect(shortState(line({ size: "L" }), T0)).toEqual({
      life: "fresh",
      size: { text: "L", inferred: false },
      rest: "",
    });
    expect(shortState(line({ estimate: null }), T0)).toEqual({ life: "unknown", size: null, rest: "" });
  });

  test("time left shows at end of life only: whole hours, or minutes under an hour", () => {
    const l = line({ size: "L" });
    expect(text(l, T0 + 20 * H - 1)).toBe("L");
    expect(text(l, T0 + 20 * H)).toBe("L · 4h");
    expect(text(l, T0 + 20 * H + 1)).toBe("L · 3h");
    expect(text(l, T0 + 23 * H)).toBe("L · 1h");
    expect(text(l, T0 + 23 * H + 1)).toBe("L · 59m");
    expect(text(l, T0 + 24 * H - MIN)).toBe("L · 1m");
    expect(text(l, T0 + 24 * H - 1)).toBe("L · 0m");
    expect(shortState(l, T0 + 20 * H).life).toBe("eol4h");
    expect(shortState(l, T0 + 23 * H).life).toBe("eol1h");
  });

  test("mass comes last, by how much is left", () => {
    expect(text(line({ size: "L", reported: reduced }), T0 + 20 * H + 1)).toBe("L · 3h · <50%");
    expect(text(line({ reported: crit }), T0)).toBe("<10%");
  });

  test("an expired or collapsed hole says only that", () => {
    const expired = shortState(line({ size: "L", reported: crit }), T0 + 24 * H);
    expect(expired).toEqual({ life: "expired", size: null, rest: "expired" });
    const collapsed = shortState(line({ collapsed: true, estimate: null, reported: crit }), T0);
    expect(collapsed).toEqual({ life: "collapsed", size: null, rest: "collapsed" });
  });

  test("an unknown system expires when Rust says, with no estimate too", () => {
    const unknown = { ...line({ size: "L", estimate: null }), expires_at: T0 + 48 * H };
    expect(text(unknown, T0 + 48 * H - 1)).toBe("L");
    expect(shortState(unknown, T0 + 48 * H)).toEqual({ life: "expired", size: null, rest: "expired" });
  });

  test("an inferred size is marked as one", () => {
    expect(shortState(line({ size: "XL", size_inferred: true }), T0).size).toEqual({
      text: "XL",
      inferred: true,
    });
  });
});
