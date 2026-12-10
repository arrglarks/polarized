import { describe, expect, test } from "vitest";
import type { UnknownSystem } from "./bindings";
import { ghostBadge, ghostType, isExpired } from "./unknown";
import { connectionLabel, lifeState } from "./wormhole";

const H = 60 * 60 * 1000;
const T0 = Date.UTC(2026, 11, 7, 12, 0, 0);

function unknown(over: Partial<UnknownSystem> = {}): UnknownSystem {
  return {
    system: 31000007,
    sig_id: "ABC-123",
    hole_type: null,
    leads_to: null,
    first_seen: T0,
    expires_at: T0 + 48 * H,
    reported: { eol: null, mass: null },
    estimate: null,
    ...over,
  };
}

describe("the ghost card", () => {
  test("shows the class its hole type leads to, or ? without one", () => {
    expect(ghostBadge(unknown({ hole_type: "H296", leads_to: "C5" }))).toBe("C5");
    expect(ghostBadge(unknown())).toBe("?");
    expect(ghostBadge(unknown({ hole_type: "K162" }))).toBe("?");
  });

  test("names the hole type and where it leads on its second line", () => {
    expect(ghostType(unknown({ hole_type: "H296", leads_to: "C5" }))).toBe("H296 → C5");
    expect(ghostType(unknown({ hole_type: "K162" }))).toBe("K162");
    expect(ghostType(unknown())).toBe("type ?");
  });
});

describe("the line to an unknown system", () => {
  test("counts down like a connection's", () => {
    const u = unknown({
      hole_type: "H296",
      leads_to: "C5",
      estimate: { eol_at: T0 + 20 * H, expires_at: T0 + 24 * H },
      reported: { eol: null, mass: { mass: "Critical", at: T0 } },
    });
    expect(lifeState(u, T0 + 21 * H)).toBe("eol");
    expect(connectionLabel(u, T0 + 21 * H)).toBe("EOL · 3h 00m · crit");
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
