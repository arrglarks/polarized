import { describe, expect, test } from "vitest";
import type { Size, UnknownSystem } from "./bindings";
import { expiredKeys, ghostBadge, ghostColour, ghostLine, isExpired, rowKnown, sameKeys } from "./unknown";
import { connectionLabel, lifeState, lineLabel } from "./wormhole";

const H = 60 * 60 * 1000;
const T0 = Date.UTC(2026, 11, 7, 12, 0, 0);

function unknown(over: Partial<UnknownSystem> = {}): UnknownSystem {
  return {
    system: 31000007,
    sig_id: "ABC-123",
    hole_type: null,
    inferred_hole_type: null,
    class: null,
    class_inferred: false,
    class_given: false,
    first_seen: T0,
    expires_at: T0 + 48 * H,
    reported: { eol: null, mass: null },
    estimate: null,
    size: null,
    size_inferred: false,
    size_given: false,
    possible_hole_types: [],
    no_type_fits: false,
    overridden_class: null,
    overridden_size: null,
    warning: false,
    ...over,
  };
}

describe("the ghost card", () => {
  const plain = (text: string) => ({ text, inferred: false });
  const inferred = (text: string) => ({ text, inferred: true });

  test("shows the class its hole type leads to, or ? without one", () => {
    expect(ghostBadge(unknown({ hole_type: "H296", class: "C5" }))).toEqual(plain("C5"));
    expect(ghostBadge(unknown())).toEqual(plain("?"));
    expect(ghostBadge(unknown({ hole_type: "K162" }))).toEqual(plain("?"));
  });

  test("names the hole type and where it leads on its second line", () => {
    expect(ghostLine(unknown({ hole_type: "H296", class: "C5" }))).toEqual({
      type: plain("H296"),
      class: plain("C5"),
    });
    expect(ghostLine(unknown({ hole_type: "K162" }))).toEqual({
      type: plain("K162"),
      class: null,
    });
    expect(ghostLine(unknown())).toEqual({ type: plain("type ?"), class: null });
  });

  test("shows a class set by hand like one from the hole type", () => {
    expect(ghostBadge(unknown({ class: "C3" }))).toEqual(plain("C3"));
    expect(ghostLine(unknown({ class: "C3" }))).toEqual({
      type: plain("type ?"),
      class: plain("C3"),
    });
  });

  test("marks an inferred type and class as inferred (#258)", () => {
    const u = unknown({ inferred_hole_type: "Q003", class: "NS", class_inferred: true });
    expect(ghostBadge(u)).toEqual(inferred("NS"));
    expect(ghostLine(u)).toEqual({ type: inferred("Q003"), class: inferred("NS") });
  });

  test("marks an inferred class while the type is still unknown", () => {
    const u = unknown({ class: "Pochven", class_inferred: true });
    expect(ghostBadge(u)).toEqual(inferred("Pochven"));
    expect(ghostLine(u)).toEqual({ type: plain("type ?"), class: inferred("Pochven") });
  });
});

describe("the ghost card's colour (#424)", () => {
  test("is its class's colour once the class is known", () => {
    expect(ghostColour(unknown({ hole_type: "H296", class: "C5" }))).toBe(
      "var(--class-c5, var(--class-unknown))",
    );
    expect(ghostColour(unknown({ class: "HS", class_given: true }))).toBe(
      "var(--class-hs, var(--class-unknown))",
    );
  });

  test("is a toned-down class colour when the class is inferred", () => {
    expect(ghostColour(unknown({ class: "NS", class_inferred: true }))).toBe(
      "color-mix(in srgb, var(--class-ns, var(--class-unknown)) var(--class-inferred-strength), var(--class-unknown))",
    );
  });

  test("is none without a class, so the card stays muted", () => {
    expect(ghostColour(unknown())).toBeNull();
    expect(ghostColour(unknown({ hole_type: "K162" }))).toBeNull();
  });
});

describe("an unclaimed signature's row", () => {
  const row = (hole_type: string | null, cls: string | null, size: Size | null = null) => ({
    hole_type,
    class: cls,
    size,
  });

  test("lists the known type, class and size in plain text", () => {
    expect(rowKnown(row("H296", "C5", "XL"))).toBe("H296 → C5 · XL");
    expect(rowKnown(row("K162", null))).toBe("K162");
    expect(rowKnown(row(null, null, "L"))).toBe("L");
  });

  test("never says type ? for a type that isn't known", () => {
    expect(rowKnown(row(null, "C3", "M"))).toBe("→ C3 · M");
  });

  test("says nothing when nothing is known", () => {
    expect(rowKnown(row(null, null))).toBeNull();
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
    expect(connectionLabel(u, T0 + 15 * H)).toBe("reduced");
    expect(lineLabel(u, T0 + 19 * H)?.rest).toBe("reduced");
    expect(connectionLabel(u, T0 + 19 * H)).toBe("reduced");
  });

  test("on the map, starts with its signature's size", () => {
    const xl = { text: "XL", inferred: false };
    const u = unknown({ hole_type: "H296", size: "XL" });
    expect(lineLabel(u, T0)).toEqual({ mark: "", size: xl, rest: "" });
    const reduced = unknown({
      size: "XL",
      reported: { eol: null, mass: { mass: "Reduced", at: T0 } },
    });
    expect(lineLabel(reduced, T0)).toEqual({ mark: "", size: xl, rest: "reduced" });
  });

  test("on the map, shows an inferred size in the inferred style (#258)", () => {
    const u = unknown({
      size: "L",
      size_inferred: true,
      reported: { eol: null, mass: { mass: "Reduced", at: T0 } },
    });
    expect(lineLabel(u, T0)).toEqual({
      mark: "",
      size: { text: "L", inferred: true },
      rest: "reduced",
    });
    expect(lineLabel(unknown({ size: "XL", hole_type: "H296" }), T0)?.size).toEqual({
      text: "XL",
      inferred: false,
    });
  });

  test("on the map, leads with a ⚠ for a warning (#261)", () => {
    expect(lineLabel(unknown({ warning: true }), T0)).toEqual({ mark: "⚠", size: null, rest: "" });
  });

  test("has no label with nothing to go on", () => {
    expect(lifeState(unknown(), T0)).toBe("unknown");
    expect(connectionLabel(unknown(), T0)).toBe("");
    expect(lineLabel(unknown(), T0)).toBeNull();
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
