import { describe, expect, test } from "vitest";
import type { OpenConnection } from "./bindings";
import { openConnectionText } from "./leadsTo";

const HOUR = 60 * 60 * 1000;

function hole(extra: Partial<OpenConnection> = {}): OpenConnection {
  return {
    connection_id: "31000007:31000709",
    first_seen: 0,
    hole_type: "N062",
    far_sig_id: "XYZ-987",
    ...extra,
  };
}

describe("openConnectionText", () => {
  test("hole type, the sig on the far side, and when it was first seen", () => {
    expect(openConnectionText(hole(), 3 * HOUR)).toBe("N062 · far side XYZ-987 · first seen 3 h ago");
  });

  test("leaves out what isn't known", () => {
    expect(openConnectionText(hole({ hole_type: null, far_sig_id: null }), 30 * 60 * 1000)).toBe(
      "first seen 30 min ago",
    );
  });
});
