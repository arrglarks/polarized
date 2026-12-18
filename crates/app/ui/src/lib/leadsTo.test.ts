import { describe, expect, test } from "vitest";
import type { OpenConnection } from "./bindings";
import { holeChoices, openConnectionText, whichHoleQuestion } from "./leadsTo";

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

describe("the chooser (spec #316 §17.2)", () => {
  test("asks which hole leads to the named system", () => {
    expect(whichHoleQuestion("Amarr")).toBe("Which hole leads to Amarr?");
  });

  test("offers each open hole, then a new one, as list options", () => {
    const bare = hole({ connection_id: "30000142:30002187", hole_type: null, far_sig_id: "MNO-345" });
    const founded = hole({
      connection_id: "30000142:30002187@30002187/PQR-678",
      hole_type: null,
      far_sig_id: "PQR-678",
    });

    expect(holeChoices([bare, founded], 2 * HOUR)).toEqual([
      {
        label: "far side MNO-345 · first seen 2 h ago",
        pick: { kind: "Existing", connection_id: "30000142:30002187" },
      },
      {
        label: "far side PQR-678 · first seen 2 h ago",
        pick: { kind: "Existing", connection_id: "30000142:30002187@30002187/PQR-678" },
      },
      { label: "A new hole", pick: { kind: "New" } },
    ]);
  });
});
