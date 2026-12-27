import { describe, expect, test } from "vitest";
import type { Claimant, ConnectionLine, WormholeLine } from "./bindings";
import { claimantsText, claimedTooText, conflictText, isConflicted, keepArgument, NEITHER } from "./conflict";

function claimant(id: number, name: string, label: string | null = null): Claimant {
  return {
    connection_id: `31000007:${id}`,
    system: { id, name, class: null, label, home: false },
  };
}

test("a conflicting claim's row asks which system it is (#588)", () => {
  expect(claimantsText([claimant(1, "J211936"), claimant(2, "J105934")])).toBe("J211936 or J105934?");
});

test("an end of a connection says that its sig is claimed twice", () => {
  expect(claimedTooText("ABC-123")).toBe("ABC-123 is claimed by another connection too.");
});

describe("conflictText", () => {
  test("asks which of two systems the sig leads to", () => {
    expect(conflictText([claimant(31000023, "J1"), claimant(31000010, "J2")])).toBe(
      "Conflict: leads to J1 or J2?",
    );
  });

  test("lists three or more, with labels", () => {
    expect(
      conflictText([
        claimant(1, "J1"),
        claimant(2, "J2", "Farm"),
        claimant(3, "J3"),
      ]),
    ).toBe("Conflict: leads to J1, J2 Farm or J3?");
  });
});

function end(conflict: boolean): WormholeLine {
  return {
    system: 1,
    sig_id: "ABC-123",
    hole_type: null,
    details: null,
    claimable: [],
    inferred_hole_type: null,
    possible_hole_types: null,
    class: null,
    no_type_fits: false,
    overridden_class: null,
    conflict,
  };
}

function line(a: boolean, b: boolean): ConnectionLine {
  return {
    id: "1:2",
    a: 1,
    b: 2,
    collapsed: false,
    a_wormhole: end(a),
    b_wormhole: end(b),
    first_seen: 0,
    reported: { eol: null, mass: null, collapsed: null },
    estimate: null,
    size: null,
    size_inferred: false,
    size_given: false,
    overridden_size: null,
    warning: false,
    eve_scout_entry: null,
  };
}

describe("isConflicted", () => {
  test("a line is marked when either side holds a conflicted sig", () => {
    expect(isConflicted(line(false, false))).toBe(false);
    expect(isConflicted(line(true, false))).toBe(true);
    expect(isConflicted(line(false, true))).toBe(true);
  });
});

describe("keepArgument", () => {
  /** The fix's argument over `claimants`, recording what Keep sent. */
  function fix(claimants: () => Claimant[]) {
    const kept: (string | null)[] = [];
    const arg = keepArgument(claimants, async (connection) => {
      kept.push(connection);
    });
    return { arg, kept };
  }

  test("Keep can't be pressed until a hole is chosen", async () => {
    const { arg, kept } = fix(() => [claimant(1, "J1"), claimant(2, "J2")]);
    expect(arg.empty).toBe(true);
    await arg.press();
    expect(kept).toEqual([]);
  });

  test("Keep sends the chosen claimant's connection", async () => {
    const { arg, kept } = fix(() => [claimant(1, "J1"), claimant(2, "J2")]);
    arg.value = "31000007:2";
    await arg.press();
    expect(kept).toEqual(["31000007:2"]);
  });

  test("Neither is a choice, sent as none", async () => {
    const { arg, kept } = fix(() => [claimant(1, "J1"), claimant(2, "J2")]);
    arg.value = NEITHER;
    expect(arg.empty).toBe(false);
    await arg.press();
    expect(kept).toEqual([null]);
  });

  test("a new push of the same claimants keeps the choice", () => {
    let claimants = [claimant(1, "J1"), claimant(2, "J2")];
    const { arg } = fix(() => claimants);
    arg.value = "31000007:2";
    claimants = [claimant(1, "J1"), claimant(2, "J2")];
    expect(arg.value).toBe("31000007:2");
  });

  test("a change in claimants clears the choice", () => {
    let claimants = [claimant(1, "J1"), claimant(2, "J2")];
    const { arg } = fix(() => claimants);
    arg.value = "31000007:2";
    claimants = [claimant(1, "J1"), claimant(3, "J3")];
    expect(arg.value).toBeNull();
    expect(arg.empty).toBe(true);
  });
});
