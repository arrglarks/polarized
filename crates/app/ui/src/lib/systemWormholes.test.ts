import { describe, expect, test } from "vitest";
import type {
  Claimant,
  ConnectionLine,
  SignatureLine,
  SystemCard,
  UnknownSystem,
  WormholeLine,
} from "./bindings";
import { missingFrom, systemWormholes } from "./systemWormholes";

const JITA = 30000142;
const J1 = 31000001;
const J2 = 31000002;

const system = (id: number, name: string, over: Partial<SystemCard> = {}) =>
  ({ id, name, class: null, label: null, home: false, signatures: [], ...over }) as unknown as SystemCard;

function sig(sig_id: string, over: Partial<SignatureLine> = {}): SignatureLine {
  return {
    sig_id,
    scan_group: "Signature",
    group: "Wormhole",
    name: null,
    far_end: null,
    unknown: false,
    can_lead_to: false,
    expires_at: null,
    eol_reported: null,
    hole_type: null,
    class: null,
    size: null,
    warning: false,
    conflict: [],
    ...over,
  };
}

const end = (system: number, over: Partial<WormholeLine> = {}) =>
  ({
    system,
    sig_id: null,
    hole_type: null,
    inferred_hole_type: null,
    class: null,
    no_type_fits: false,
    overridden_class: null,
    claimable: [],
    conflict: false,
    ...over,
  }) as unknown as WormholeLine;

const connection = (a: WormholeLine, b: WormholeLine, over: Partial<ConnectionLine> = {}) =>
  ({
    id: `${a.system}:${b.system}`,
    a: a.system,
    b: b.system,
    collapsed: false,
    a_wormhole: a,
    b_wormhole: b,
    reported: { eol: null, mass: null, collapsed: null },
    estimate: null,
    size: null,
    size_inferred: false,
    overridden_size: null,
    ...over,
  }) as ConnectionLine;

const unknown = (sig_id: string, over: Partial<UnknownSystem> = {}) =>
  ({
    system: JITA,
    sig_id,
    hole_type: null,
    inferred_hole_type: null,
    class: null,
    class_inferred: false,
    expires_at: 10_000,
    reported: { eol: null, mass: null },
    estimate: null,
    size: null,
    size_inferred: false,
    no_type_fits: false,
    overridden_class: null,
    overridden_size: null,
    ...over,
  }) as UnknownSystem;

/** A signature's claim as Rust sends it with the signature. */
const claimedFor = (id: number, name: string) =>
  ({
    connection_id: `${JITA}:${id}`,
    system: { id, name, class: null, label: null, home: false },
  }) as SignatureLine["far_end"] & Claimant;

/** Jita's rows, on a map with J1 and J2 too. */
function rowsOf(
  signatures: SignatureLine[],
  { connections = [] as ConnectionLine[], unknowns = [] as UnknownSystem[] } = {},
) {
  const jita = system(JITA, "Jita", { signatures });
  const systems = [
    jita,
    system(J1, "J211936", { class: "C3", label: "Farm", home: true }),
    system(J2, "J105934"),
  ];
  return systemWormholes(jita, { systems, connections, unknowns });
}

describe("which wormholes have a row", () => {
  test("an unclaimed Wormhole-group signature has one, expired or not", () => {
    const rows = rowsOf([sig("ABC-123", { unknown: true }), sig("DEF-456", { unknown: true, expires_at: 1 })], {
      unknowns: [unknown("ABC-123"), unknown("DEF-456")],
    });
    expect(rows.map((r) => [r.key, r.onMap.kind])).toEqual([
      ["ABC-123", "unknown"],
      ["DEF-456", "unknown"],
    ]);
  });

  test("a claimed signature has one, collapsed or not, whichever end is here", () => {
    const rows = rowsOf(
      [
        sig("ABC-123", { far_end: claimedFor(J1, "J211936") }),
        sig("DEF-456", { far_end: claimedFor(J2, "J105934") }),
      ],
      {
        connections: [
          connection(end(J2, { sig_id: "ABC-123" }), end(JITA, { sig_id: "DEF-456" }), { collapsed: true }),
          connection(end(JITA, { sig_id: "ABC-123" }), end(J1)),
        ],
      },
    );
    expect(rows.map((r) => [r.key, r.onMap.kind, r.far?.name])).toEqual([
      ["ABC-123", "connection", "J211936"],
      ["DEF-456", "connection", "J105934"],
    ]);
  });

  test("a conflicting claim has one, in place of its connections'", () => {
    const claimants = [claimedFor(J1, "J211936"), claimedFor(J2, "J105934")];
    const rows = rowsOf([sig("ABC-123", { far_end: claimants[0], conflict: claimants })], {
      connections: [
        connection(end(JITA, { sig_id: "ABC-123" }), end(J1)),
        connection(end(JITA, { sig_id: "ABC-123" }), end(J2)),
      ],
    });
    expect(rows).toHaveLength(1);
    expect(rows[0]).toMatchObject({
      key: "ABC-123",
      onMap: { kind: "conflict", claimants },
      holeType: null,
      class: null,
      far: null,
      warnings: ["Conflict: leads to J211936 or J105934?"],
    });
  });

  test("a claimed Gas signature has one, and none once unclaimed", () => {
    const gas = sig("ABC-123", { group: "Gas" });
    const connections = [connection(end(JITA, { sig_id: "ABC-123" }), end(J1))];
    expect(rowsOf([{ ...gas, far_end: claimedFor(J1, "J211936") }], { connections })).toHaveLength(1);
    expect(rowsOf([gas])).toEqual([]);
  });

  test("a wormhole signature that only a removed connection claims keeps its row", () => {
    expect(rowsOf([sig("ABC-123")])).toMatchObject([
      { key: "ABC-123", onMap: { kind: "removed" }, holeType: null, far: null, lifeline: null },
    ]);
  });

  test("a connection with no signature here has one, whichever end is here", () => {
    const jumped = connection(end(JITA, { inferred_hole_type: "K162" }), end(J1, { sig_id: "ZZZ-999" }));
    const other = connection(end(J2, { sig_id: "ZZZ-998" }), end(JITA));
    expect(rowsOf([], { connections: [jumped, other] })).toMatchObject([
      {
        key: jumped.id,
        sigId: null,
        sig: null,
        onMap: { kind: "connection", near: { system: JITA }, far: { system: J1 } },
        holeType: { text: "K162", inferred: true },
        class: { text: "C3", inferred: false },
        far: { id: J1, name: "J211936", home: true },
        lifeline: jumped,
        outline: { connection: jumped.id, system: J1 },
      },
      { key: other.id, far: { name: "J105934" }, outline: { system: J2 } },
    ]);
  });

  test("so has one whose claimed signature isn't in the system", () => {
    const connections = [
      connection(end(JITA, { sig_id: "DEF-456" }), end(J1)),
      connection(end(JITA, { sig_id: "DEF-456" }), end(J2)),
    ];
    expect(rowsOf([sig("ABC-123", { unknown: true })], { connections, unknowns: [unknown("ABC-123")] })).toMatchObject([
      { key: "ABC-123", sigId: "ABC-123" },
      { key: connections[0].id, sigId: "DEF-456", sig: null, far: { name: "J211936" } },
      { key: connections[1].id, sigId: "DEF-456", sig: null, far: { name: "J105934" } },
    ]);
  });

  test("open connections with no signature come first, then rows with one, then collapsed ones with none", () => {
    const to = (system: number, near: Partial<WormholeLine>, over: Partial<ConnectionLine> = {}) =>
      connection(end(JITA, near), end(system), over);
    const connections = [
      to(J1, {}, { id: "1:collapsed", collapsed: true }),
      to(J1, {}, { id: "2:open" }),
      to(J1, { sig_id: "ABC-123" }, { id: "3:claimed", collapsed: true }),
      to(J2, {}, { id: "4:open" }),
      to(J2, { sig_id: "BBB-222" }, { id: "5:deleted" }),
      to(J2, {}, { id: "6:collapsed", collapsed: true }),
    ];
    const signatures = [
      sig("ABC-123", { far_end: claimedFor(J1, "J211936") }),
      sig("DEF-456", { unknown: true, expires_at: 1 }),
    ];
    expect(rowsOf(signatures, { connections, unknowns: [unknown("DEF-456")] }).map((r) => r.key)).toEqual([
      "2:open",
      "4:open",
      "ABC-123",
      "5:deleted",
      "DEF-456",
      "1:collapsed",
      "6:collapsed",
    ]);
  });

  test("other signatures and connections elsewhere have none", () => {
    expect(
      rowsOf([sig("ABC-123", { group: "Data" }), sig("DEF-456", { group: "Unknown" })], {
        connections: [connection(end(J1, { sig_id: "ABC-123" }), end(J2))],
      }),
    ).toEqual([]);
  });
});

describe("what a row knows of its wormhole", () => {
  test("a connection's: this side's type, and the far system", () => {
    const line = connection(
      end(JITA, { sig_id: "ABC-123", inferred_hole_type: "K162" }),
      end(J1, { hole_type: "H296" }),
    );
    const [row] = rowsOf([sig("ABC-123", { far_end: claimedFor(J1, "J211936") })], { connections: [line] });
    expect(row).toMatchObject({
      holeType: { text: "K162", inferred: true },
      class: { text: "C3", inferred: false },
      far: { id: J1, name: "J211936", class: "C3", label: "Farm", home: true },
      outline: { connection: line.id, system: J1 },
    });
    expect(row.lifeline).toBe(line);
    expect(row.onMap).toMatchObject({ near: { system: JITA }, far: { system: J1 } });
  });

  test("an entered type counts before an inferred one", () => {
    const [row] = rowsOf([sig("ABC-123", { far_end: claimedFor(J1, "J211936") })], {
      connections: [
        connection(end(JITA, { sig_id: "ABC-123", hole_type: "H296", inferred_hole_type: "K162" }), end(J1)),
      ],
    });
    expect(row.holeType).toEqual({ text: "H296", inferred: false });
  });

  test("an unknown system's: its type and class, and nothing to outline", () => {
    const rows = rowsOf([sig("ABC-123", { unknown: true }), sig("DEF-456", { unknown: true })], {
      unknowns: [
        unknown("ABC-123", { hole_type: "H296", class: "C5" }),
        unknown("DEF-456", { class: "C2", class_inferred: true }),
      ],
    });
    expect(rows[0]).toMatchObject({
      holeType: { text: "H296", inferred: false },
      class: { text: "C5", inferred: false },
      far: null,
      outline: null,
    });
    expect(rows[1]).toMatchObject({ holeType: null, class: { text: "C2", inferred: true } });
  });
});

describe("what a wormhole's row still misses", () => {
  const NOW = 5_000;
  const estimate = { eol4h_at: 1_000, eol1h_at: 2_000, expires_at: 9_000 };

  /** What is missing from Jita's hole to J211936, scanned at both ends and
   * fully filled in but for what is given. */
  function missingFromHole(
    near: Partial<WormholeLine> = {},
    far: Partial<WormholeLine> = {},
    over: Partial<ConnectionLine> = {},
    now = NOW,
  ) {
    const line = connection(
      end(JITA, { sig_id: "ABC-123", hole_type: "H296", ...near }),
      end(J1, { sig_id: "ZZZ-999", ...far }),
      { size: "XL", estimate, ...over },
    );
    const claimed = sig("ABC-123", { far_end: claimedFor(J1, "J211936") });
    const rows = rowsOf(line.a_wormhole.sig_id === null ? [] : [claimed], { connections: [line] });
    expect(rows).toHaveLength(1);
    return missingFrom(rows[0], now);
  }

  const missingFromUnknown = (over: Partial<UnknownSystem>, now = NOW) =>
    missingFrom(rowsOf([sig("ABC-123", { unknown: true })], { unknowns: [unknown("ABC-123", over)] })[0], now);

  test("nothing once all of it is known", () => {
    expect(missingFromHole()).toEqual([]);
  });

  test("its signature on this side", () => {
    expect(missingFromHole({ sig_id: null })).toEqual(["signature"]);
    // It has one, though someone removed it from the system's list.
    const [row] = rowsOf([], {
      connections: [connection(end(JITA, { sig_id: "DEF-456", hole_type: "H296" }), end(J1), { size: "XL" })],
    });
    expect(missingFrom(row, NOW)).toEqual([]);
  });

  test("its hole type on this side, unless one is inferred", () => {
    expect(missingFromHole({ hole_type: null })).toEqual(["type"]);
    expect(missingFromHole({ hole_type: null, inferred_hole_type: "K162" })).toEqual([]);
    expect(missingFromHole({}, { hole_type: null })).toEqual([]);
  });

  test("its size, unless one is inferred", () => {
    expect(missingFromHole({}, {}, { size: null })).toEqual(["size"]);
    expect(missingFromHole({}, {}, { size: "M", size_inferred: true })).toEqual([]);
  });

  test("its signature on the far side, only with one there to pick", () => {
    expect(missingFromHole({}, { sig_id: null })).toEqual([]);
    expect(missingFromHole({}, { sig_id: null, claimable: ["YYY-888"] })).toEqual(["far signature"]);
    expect(missingFromHole({}, { claimable: ["YYY-888"] })).toEqual([]);
    // One to pick on this side says nothing of the far one.
    expect(missingFromHole({ claimable: ["DEF-456"] }, { sig_id: null })).toEqual([]);
  });

  test("the system an unknown system's leads to", () => {
    expect(missingFromUnknown({ hole_type: "H296", size: "XL" })).toEqual(["system"]);
  });

  test("all of it, this side first", () => {
    expect(missingFromUnknown({})).toEqual(["type", "system", "size"]);
    expect(
      missingFromHole({ sig_id: null, hole_type: null }, { sig_id: null, claimable: ["YYY-888"] }, { size: null }),
    ).toEqual(["signature", "type", "far signature", "size"]);
  });

  test("nothing from a collapsed or an expired one", () => {
    const bare: [Partial<WormholeLine>, Partial<WormholeLine>] = [
      { sig_id: null, hole_type: null },
      { sig_id: null, claimable: ["YYY-888"] },
    ];
    expect(missingFromHole(...bare, { size: null, collapsed: true, estimate: null })).toEqual([]);
    expect(missingFromHole(...bare, { size: null }, 8_999)).not.toEqual([]);
    expect(missingFromHole(...bare, { size: null }, 9_000)).toEqual([]);
    expect(missingFromUnknown({ expires_at: 9_000 }, 8_999)).not.toEqual([]);
    expect(missingFromUnknown({ expires_at: 9_000 }, 9_000)).toEqual([]);
  });

  test("nothing from a conflicting claim, nor from one only a removed connection claims", () => {
    const claimants = [claimedFor(J1, "J211936"), claimedFor(J2, "J105934")];
    const rows = rowsOf([sig("ABC-123", { conflict: claimants }), sig("DEF-456")]);
    expect(rows.map((r) => [r.onMap.kind, missingFrom(r, NOW)])).toEqual([
      ["conflict", []],
      ["removed", []],
    ]);
  });
});

describe("what a row warns of", () => {
  /** The warnings of Jita's hole to J211936, scanned as `over` at Jita. */
  function rowOfHole(
    { near = {}, far = {}, line = {} }: {
      near?: Partial<WormholeLine>;
      far?: Partial<WormholeLine>;
      line?: Partial<ConnectionLine>;
    },
    over: Partial<SignatureLine> = {},
  ) {
    return rowsOf([sig("ABC-123", { far_end: claimedFor(J1, "J211936"), ...over })], {
      connections: [connection(end(JITA, { sig_id: "ABC-123", ...near }), end(J1, far), line)],
    })[0];
  }

  test("nothing while its facts can all be true", () => {
    expect(rowOfHole({})).toMatchObject({ warnings: [], kindWarning: null });
    expect(rowsOf([sig("ABC-123", { unknown: true })], { unknowns: [unknown("ABC-123")] })[0].warnings).toEqual([]);
  });

  test("no hole type that fits, once for both ends", () => {
    expect(rowOfHole({ near: { no_type_fits: true }, far: { no_type_fits: true } }).warnings).toEqual([
      "No hole type fits what is known.",
    ]);
  });

  test("a class or size set by hand that doesn't count, at either end", () => {
    const row = rowOfHole({
      near: { overridden_class: "C5", class: "C3" },
      far: { overridden_class: "C2", class: "HS" },
      line: { overridden_size: "S", size: "XL" },
    });
    expect(row.warnings).toEqual([
      "Class was set to C5 by hand, but it is C3.",
      "Class was set to C2 by hand, but it is HS.",
      "Size was set to S by hand, but it is XL.",
    ]);
  });

  test("the same of an unknown system", () => {
    const facts = { no_type_fits: true, overridden_class: "C5", class: "C3", overridden_size: "S", size: "XL" } as const;
    const rows = rowsOf([sig("ABC-123", { unknown: true })], { unknowns: [unknown("ABC-123", facts)] });
    expect(rows[0].warnings).toEqual([
      "No hole type fits what is known.",
      "Class was set to C5 by hand, but it is C3.",
      "Size was set to S by hand, but it is XL.",
    ]);
  });

  test("a far signature that another connection claims too", () => {
    expect(rowOfHole({ far: { sig_id: "ZZZ-999", conflict: true } }).warnings).toEqual([
      "ZZZ-999 is claimed by another connection too.",
    ]);
  });

  test("so does one on this side that isn't in the system's list", () => {
    const near = end(JITA, { sig_id: "DEF-456", conflict: true });
    const rows = rowsOf([], { connections: [connection(near, end(J1)), connection(near, end(J2))] });
    const warning = "DEF-456 is claimed by another connection too.";
    expect(rows.map((r) => r.warnings)).toEqual([[warning], [warning]]);
  });

  test("a claimed signature whose kind isn't Wormhole", () => {
    const gas = "Its kind is Gas, but it leads to J211936.";
    expect(rowOfHole({}, { group: "Gas" })).toMatchObject({ warnings: [gas], kindWarning: gas });
    expect(rowOfHole({}, { scan_group: "Anomaly", group: "Combat" }).kindWarning).toBe(
      "Its kind is Combat anomaly, but it leads to J211936.",
    );
  });
});
