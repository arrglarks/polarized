import { describe, expect, test } from "vitest";
import type { Claimant, ScanGroup, SignatureGroup, SignatureLine } from "./bindings";
import { signatureTable } from "./signatureTable";
import type { Column, Order } from "./sortOrder.svelte";
import type { ListedWormhole } from "./systemWormholes";

const sig = (
  sig_id: string,
  group: SignatureGroup = "Unknown",
  name: string | null = null,
  scan_group: ScanGroup = "Signature",
) => ({ sig_id, scan_group, group, name }) as SignatureLine;
const anomaly = (sig_id: string, group: SignatureGroup = "Unknown", name: string | null = null) =>
  sig(sig_id, group, name, "Anomaly");

/** The wormhole of this signature, or of a connection with none. */
const wormhole = (sigId: string | null, to: string | null = null, key = sigId ?? "1:2") =>
  ({ key, sigId, onMap: { kind: "connection" }, far: to === null ? null : { name: to } }) as ListedWormhole;

const up = (column: Column): Order => ({ column, descending: false });
const down = (column: Column): Order => ({ column, descending: true });

/** The keys of each group's rows, in order, both sorted the same way. */
function keys(order: Order, signatures: SignatureLine[], wormholes: ListedWormhole[] = []) {
  const table = signatureTable(signatures, wormholes, { signatures: order, anomalies: order });
  return { signatures: table.signatures.map((r) => r.key), anomalies: table.anomalies.map((r) => r.key) };
}

describe("the two groups", () => {
  test("a wormhole is among the signatures, also with no signature here", () => {
    const table = signatureTable([sig("AAA-001", "Gas")], [wormhole("AAA-002"), wormhole(null)], {
      signatures: up("id"),
      anomalies: up("id"),
    });
    expect(table.signatures).toMatchObject([
      { key: "AAA-001", wormhole: null, sig: { sig_id: "AAA-001" } },
      { key: "AAA-002", wormhole: { sigId: "AAA-002" }, sig: null },
      { key: "1:2", wormhole: { sigId: null }, sig: null },
    ]);
    expect(table.anomalies).toEqual([]);
  });

  test("a signature with a wormhole's row has no other, whatever its kind", () => {
    const signatures = [sig("AAA-001", "Gas"), anomaly("AAA-002"), sig("AAA-003", "Gas")];
    expect(keys(up("kind"), signatures, [wormhole("AAA-001"), wormhole("AAA-002")])).toEqual({
      signatures: ["AAA-003", "AAA-001", "AAA-002"],
      anomalies: [],
    });
  });

  test("an anomaly is one whatever its group", () => {
    const anomalies = [anomaly("AAA-001"), anomaly("AAA-002", "Wormhole"), anomaly("AAA-003", "Gas")];
    expect(keys(up("id"), anomalies)).toEqual({ signatures: [], anomalies: ["AAA-001", "AAA-002", "AAA-003"] });
  });

  test("each is sorted by itself", () => {
    const signatures = [sig("AAA-001"), sig("AAA-002"), anomaly("AAA-003"), anomaly("AAA-004")];
    const table = signatureTable(signatures, [], { signatures: down("id"), anomalies: up("id") });
    expect(table.signatures.map((r) => r.key)).toEqual(["AAA-002", "AAA-001"]);
    expect(table.anomalies.map((r) => r.key)).toEqual(["AAA-003", "AAA-004"]);
  });
});

describe("by kind", () => {
  const signatures = [
    sig("AAA-001", "Unknown"),
    sig("AAA-002", "Relic"),
    sig("AAA-003", "Data"),
    sig("AAA-004", "Ore"),
    sig("AAA-005", "Gas"),
    sig("AAA-006", "Combat"),
    anomaly("AAA-007", "Ore"),
    anomaly("AAA-008", "Combat"),
    anomaly("AAA-009"),
  ];
  const kinds = ["AAA-006", "AAA-003", "AAA-005", "AAA-004", "AAA-002", "AAA-001", "AAA-010"];

  test("goes by the kind's name, in both directions", () => {
    const holes = [wormhole("AAA-010")];
    expect(keys(up("kind"), signatures, holes)).toEqual({
      signatures: kinds,
      anomalies: ["AAA-009", "AAA-008", "AAA-007"],
    });
    expect(keys(down("kind"), signatures, holes)).toEqual({
      signatures: [...kinds].reverse(),
      anomalies: ["AAA-007", "AAA-008", "AAA-009"],
    });
  });

  test("rows of one kind go by sig ID, A to Z in both directions, and those without one last", () => {
    const data = [sig("AAA-002", "Data"), sig("AAA-001", "Data")];
    const holes = [wormhole(null), wormhole("AAA-004"), wormhole("AAA-003")];
    expect(keys(up("kind"), data, holes).signatures).toEqual(["AAA-001", "AAA-002", "AAA-003", "AAA-004", "1:2"]);
    expect(keys(down("kind"), data, holes).signatures).toEqual(["AAA-003", "AAA-004", "1:2", "AAA-001", "AAA-002"]);
  });
});

test("by ID, a wormhole with no signature here goes last in both directions", () => {
  const signatures = [sig("AAA-003"), sig("AAA-001", "Data")];
  const holes = [wormhole(null), wormhole("AAA-002")];
  expect(keys(up("id"), signatures, holes).signatures).toEqual(["AAA-001", "AAA-002", "AAA-003", "1:2"]);
  expect(keys(down("id"), signatures, holes).signatures).toEqual(["AAA-003", "AAA-002", "AAA-001", "1:2"]);
});

describe("by name", () => {
  test("a wormhole goes by the system it leads to, among the signatures' names", () => {
    const signatures = [sig("AAA-001", "Gas", "Vital Core"), sig("AAA-002", "Data", "Central")];
    const holes = [wormhole("AAA-003", "Jita"), wormhole(null, "Amarr")];
    expect(keys(up("name"), signatures, holes).signatures).toEqual(["1:2", "AAA-002", "AAA-003", "AAA-001"]);
    expect(keys(down("name"), signatures, holes).signatures).toEqual(["AAA-001", "AAA-003", "AAA-002", "1:2"]);
  });

  test("a conflicting claim goes by the systems its row names", () => {
    const claimants = ["Dodixie", "Hek"].map((name) => ({ system: { name } }) as Claimant);
    const conflict = { ...wormhole("AAA-001"), onMap: { kind: "conflict", claimants } } as ListedWormhole;
    const holes = [conflict, wormhole("AAA-002", "Amarr"), wormhole("AAA-003", "Jita")];
    expect(keys(up("name"), [], holes).signatures).toEqual(["AAA-002", "AAA-001", "AAA-003"]);
  });

  test("rows with none go last in both directions, by sig ID", () => {
    const signatures = [sig("AAA-004", "Gas", ""), sig("AAA-002"), sig("AAA-005", "Gas", "Vital Core"), sig("AAA-001", "Data", "Central")];
    const holes = [wormhole("AAA-003")];
    const none = ["AAA-002", "AAA-003", "AAA-004"];
    expect(keys(up("name"), signatures, holes).signatures).toEqual(["AAA-001", "AAA-005", ...none]);
    expect(keys(down("name"), signatures, holes).signatures).toEqual(["AAA-005", "AAA-001", ...none]);
  });

  test("rows with the same one go by sig ID, A to Z in both directions", () => {
    const camps = [anomaly("AAA-002", "Combat", "Camp"), anomaly("AAA-001", "Combat", "Camp")];
    expect(keys(up("name"), camps).anomalies).toEqual(["AAA-001", "AAA-002"]);
    expect(keys(down("name"), camps).anomalies).toEqual(["AAA-001", "AAA-002"]);
  });
});
