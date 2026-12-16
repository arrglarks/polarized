import { describe, expect, test } from "vitest";
import type { UnknownSystem } from "./bindings";
import { expiredKeys, ghostBadge, ghostType, isExpired, rowHoleType, sameKeys } from "./unknown";
import { connectionLabel, lifeState } from "./wormhole";

const H = 60 * 60 * 1000;
const T0 = Date.UTC(2026, 11, 7, 12, 0, 0);

function unknown(over: Partial<UnknownSystem> = {}): UnknownSystem {
  return {
    system: 31000007,
    sig_id: "ABC-123",
    hole_type: null,
    class: null,
    class_from_hole_type: false,
    first_seen: T0,
    expires_at: T0 + 48 * H,
    reported: { eol: null, mass: null },
    estimate: null,
    size: null,
    size_from_hole_type: false,
    possible_hole_types: [],
    ...over,
  };
}

describe("the ghost card", () => {
  test("shows the class its hole type leads to, or ? without one", () => {
    expect(ghostBadge(unknown({ hole_type: "H296", class: "C5" }))).toBe("C5");
    expect(ghostBadge(unknown())).toBe("?");
    expect(ghostBadge(unknown({ hole_type: "K162" }))).toBe("?");
  });

  test("names the hole type and where it leads on its second line", () => {
    expect(ghostType(unknown({ hole_type: "H296", class: "C5" }))).toBe("H296 → C5");
    expect(ghostType(unknown({ hole_type: "K162" }))).toBe("K162");
    expect(ghostType(unknown())).toBe("type ?");
  });

  test("shows a class set by hand like one from the hole type", () => {
    expect(ghostBadge(unknown({ class: "C3" }))).toBe("C3");
    expect(ghostType(unknown({ class: "C3" }))).toBe("type ? → C3");
    expect(ghostType(unknown({ hole_type: "K162", class: "HS" }))).toBe("K162 → HS");
  });
});

describe("an unclaimed signature's row", () => {
  const row = (hole_type: string | null, cls: string | null) => ({ hole_type, class: cls });

  test("names the hole type and class as its ghost card does", () => {
    expect(rowHoleType(row("H296", "C5"))).toBe("H296 → C5");
    expect(rowHoleType(row(null, "C3"))).toBe("type ? → C3");
    expect(rowHoleType(row("K162", null))).toBe("K162");
  });

  test("says nothing when neither is known", () => {
    expect(rowHoleType(row(null, null))).toBeNull();
  });

  test("agrees with the ghost card", () => {
    for (const [hole_type, cls] of [
      ["H296", "C5"],
      [null, "C3"],
      ["K162", null],
    ] as const) {
      expect(rowHoleType(row(hole_type, cls))).toBe(
        ghostType(unknown({ hole_type, class: cls })),
      );
    }
  });
});

describe("the line to an unknown system", () => {
  test("counts down like a connection's", () => {
    const u = unknown({
      hole_type: "H296",
      class: "C5",
      estimate: { eol4h_at: T0 + 20 * H, eol1h_at: T0 + 23 * H, expires_at: T0 + 24 * H },
      reported: { eol: null, mass: { mass: "Critical", at: T0 } },
    });
    expect(lifeState(u, T0 + 21 * H)).toBe("eol4h");
    expect(connectionLabel(u, T0 + 21 * H)).toBe("EOL · 3h 00m · crit");
    expect(lifeState(u, T0 + 23 * H)).toBe("eol1h");
    expect(connectionLabel(u, T0 + 23 * H)).toBe("EOL · 1h 00m · crit");
  });

  test("shows no countdown to EOL while fresh (#179)", () => {
    const u = unknown({
      estimate: { eol4h_at: T0 + 20 * H, eol1h_at: T0 + 23 * H, expires_at: T0 + 24 * H },
      reported: { eol: null, mass: { mass: "Reduced", at: T0 } },
    });
    expect(connectionLabel(u, T0 + 15 * H, { onMap: true })).toBe("reduced");
    expect(connectionLabel(u, T0 + 19 * H, { onMap: true })).toBe("reduced");
    expect(connectionLabel(u, T0 + 19 * H)).toBe("reduced");
  });

  test("on the map, starts with its signature's size", () => {
    const u = unknown({ hole_type: "H296", size: "XL" });
    expect(connectionLabel(u, T0, { onMap: true })).toBe("XL");
    const reduced = unknown({
      size: "XL",
      reported: { eol: null, mass: { mass: "Reduced", at: T0 } },
    });
    expect(connectionLabel(reduced, T0, { onMap: true })).toBe("XL · reduced");
  });

  test("has no label with nothing to go on", () => {
    expect(lifeState(unknown(), T0)).toBe("unknown");
    expect(connectionLabel(unknown(), T0)).toBe("");
  });
});

describe("an expired signature", () => {
  test("is expired from its expiry on, exactly", () => {
    const u = unknown();
    expect(isExpired(u, T0 + 48 * H - 1)).toBe(false);
    expect(isExpired(u, T0 + 48 * H)).toBe(true);
  });

  test("never expires when Rust gives it no expiry, as for a claimed signature", () => {
    expect(isExpired({ expires_at: null }, Number.MAX_SAFE_INTEGER)).toBe(false);
  });
});

describe("the expired unknown systems", () => {
  const a = unknown({ system: 31000007, sig_id: "ABC-123", expires_at: T0 + H });
  const b = unknown({ system: 31000001, sig_id: "DEF-456", expires_at: T0 + 2 * H });
  const c = unknown({ system: 31000001, sig_id: "GHI-789", expires_at: T0 + 100 * H });

  test("are listed by key in sorted order, whatever order they come in", () => {
    expect(expiredKeys([a, b, c], T0)).toEqual([]);
    expect(expiredKeys([a, b, c], T0 + H)).toEqual(["31000007/ABC-123"]);
    expect(expiredKeys([a, b, c], T0 + 2 * H)).toEqual([
      "31000001/DEF-456",
      "31000007/ABC-123",
    ]);
    expect(expiredKeys([b, a], T0 + 2 * H)).toEqual(expiredKeys([a, b], T0 + 2 * H));
  });

  test("are the same set when the same keys are expired", () => {
    expect(sameKeys(["x", "y"], ["x", "y"])).toBe(true);
    expect(sameKeys([], [])).toBe(true);
    expect(sameKeys(["x"], ["x", "y"])).toBe(false);
    expect(sameKeys(["x", "y"], ["x", "z"])).toBe(false);
    // Keys hold a space-free system and sig ID, but a join would still
    // confuse these two.
    expect(sameKeys(["a b"], ["a", "b"])).toBe(false);
  });
});
