import { describe, expect, test } from "vitest";
import type { ConnectionLine, WormholeLine } from "./bindings";
import { connectionRows } from "./connectionRows";

const HERE = 10;
const NAMES: Record<number, string> = {
  10: "Here",
  20: "Amarr",
  30: "Jita",
  40: "Dodixie",
  50: "Elsewhere",
};
const nameOf = (id: number) => NAMES[id] ?? String(id);

function end(system: number, sig_id: string | null = null): WormholeLine {
  return {
    system,
    sig_id,
    hole_type: null,
    details: null,
    founding: false,
    claimable: [],
    inferred_hole_type: null,
    possible_hole_types: null,
    class: null,
    class_inferred: false,
    class_given: false,
    size: null,
    size_inferred: false,
    size_given: false,
    no_type_fits: false,
    overridden_class: null,
    overridden_size: null,
    conflict: false,
  };
}

/** A connection between `here` and `far`, with this end's and the far end's sig. */
function line(
  here: number,
  far: number,
  { sig = null, farSig = null, ...rest }: Partial<ConnectionLine> & {
    sig?: string | null;
    farSig?: string | null;
  } = {},
): ConnectionLine {
  const [a, b] = here < far ? [here, far] : [far, here];
  const ends = { [here]: end(here, sig), [far]: end(far, farSig) };
  return {
    id: `${a}:${b}${sig ? `@${here}/${sig}` : ""}`,
    a,
    b,
    collapsed: false,
    a_wormhole: ends[a],
    b_wormhole: ends[b],
    first_seen: 0,
    reported: { eol: null, mass: null, collapsed: null },
    estimate: null,
    size: null,
    size_inferred: false,
    size_given: false,
    overridden_size: null,
    warning: false,
    eve_scout_entry: null,
    ...rest,
  };
}

describe("connectionRows", () => {
  test("lists only the connections at the system, by far system name", () => {
    const rows = connectionRows(
      HERE,
      [line(HERE, 30), line(HERE, 20), line(40, 50), line(HERE, 40)],
      nameOf,
      0,
    );

    expect(rows.map((r) => [r.far, r.name])).toEqual([
      [20, "Amarr"],
      [40, "Dodixie"],
      [30, "Jita"],
    ]);
  });

  test("a row keeps its connection's ID, to open its panel", () => {
    const [row] = connectionRows(HERE, [line(HERE, 20, { sig: "ABC-123" })], nameOf, 0);

    expect(row.id).toBe("10:20@10/ABC-123");
  });

  test("two connections to the same system are told apart by this end's sig ID, or jumped", () => {
    const rows = connectionRows(
      HERE,
      [
        line(HERE, 30, { sig: "XYZ-999" }),
        line(HERE, 20, { sig: "QQQ-111" }),
        line(HERE, 30, { farSig: "FAR-000" }),
        line(HERE, 30, { sig: "ABC-123" }),
      ],
      nameOf,
      0,
    );

    expect(rows.map((r) => [r.name, r.which])).toEqual([
      ["Amarr", null],
      ["Jita", "jumped"],
      ["Jita", "ABC-123"],
      ["Jita", "XYZ-999"],
    ]);
  });

  test("a row carries the line's own label: conflict mark, size, then life and mass", () => {
    const conflicted = line(HERE, 20, { size: "L", reported: {
      eol: null,
      mass: { mass: "Reduced", at: 0 },
      collapsed: null,
    } });
    conflicted.b_wormhole.conflict = true;

    const [row] = connectionRows(HERE, [conflicted], nameOf, 0);

    expect(row.label).toEqual({
      mark: "⚠",
      size: { text: "L", inferred: false },
      rest: "reduced",
    });
  });

  test("a line with nothing on its label has none on its row", () => {
    const [row] = connectionRows(HERE, [line(HERE, 20)], nameOf, 0);

    expect(row.label).toBeNull();
  });

  test("a collapsed or imported connection is marked so, as its line is drawn", () => {
    const rows = connectionRows(
      HERE,
      [
        line(HERE, 20, { collapsed: true }),
        line(HERE, 30, { eve_scout_entry: "80341" }),
        line(HERE, 40),
      ],
      nameOf,
      0,
    );

    expect(rows.map((r) => [r.name, r.collapsed, r.imported])).toEqual([
      ["Amarr", true, false],
      ["Dodixie", false, false],
      ["Jita", false, true],
    ]);
  });
});
