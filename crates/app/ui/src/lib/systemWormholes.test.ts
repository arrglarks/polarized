import { describe, expect, test } from "vitest";
import type {
  Claimant,
  ConnectionLine,
  SignatureLine,
  SystemCard,
  UnknownSystem,
  WormholeLine,
} from "./bindings";
import { systemWormholes } from "./systemWormholes";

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
  ({ system, sig_id: null, hole_type: null, inferred_hole_type: null, class: null, ...over }) as WormholeLine;

const connection = (a: WormholeLine, b: WormholeLine, over: Partial<ConnectionLine> = {}) =>
  ({
    id: `${a.system}:${b.system}`,
    a: a.system,
    b: b.system,
    collapsed: false,
    a_wormhole: a,
    b_wormhole: b,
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

describe("which signatures have a row", () => {
  test("an unclaimed Wormhole-group signature has one, expired or not", () => {
    const rows = rowsOf([sig("ABC-123", { unknown: true }), sig("DEF-456", { unknown: true, expires_at: 1 })], {
      unknowns: [unknown("ABC-123"), unknown("DEF-456")],
    });
    expect(rows.map((r) => [r.key, r.hole.kind])).toEqual([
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
    expect(rows.map((r) => [r.key, r.hole.kind, r.far?.name])).toEqual([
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
      hole: { kind: "conflict", claimants },
      holeType: null,
      class: null,
      far: null,
      warning: true,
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
      { key: "ABC-123", hole: { kind: "removed" }, holeType: null, far: null, line: null },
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
      warning: false,
    });
    expect(row.line).toBe(line);
    expect(row.hole).toMatchObject({ near: { system: JITA }, far: { system: J1 } });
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
    const rows = rowsOf([sig("ABC-123", { unknown: true, warning: true }), sig("DEF-456", { unknown: true })], {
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
      warning: true,
    });
    expect(rows[1]).toMatchObject({ holeType: null, class: { text: "C2", inferred: true }, warning: false });
  });
});
