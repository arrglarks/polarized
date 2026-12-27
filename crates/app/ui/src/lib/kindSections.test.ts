import { describe, expect, test } from "vitest";
import type { ScanGroup, SignatureGroup, SignatureLine } from "./bindings";
import { inSections } from "./kindSections";
import type { ListedWormhole } from "./systemWormholes";

const sig = (sig_id: string, scan_group: ScanGroup, group: SignatureGroup) =>
  ({ sig_id, scan_group, group }) as SignatureLine;

const wormhole = (sig: SignatureLine) => ({ key: sig.sig_id, sigId: sig.sig_id, sig }) as ListedWormhole;

/** Each section's heading, then its rows, as the panel lists them. */
const listed = (signatures: SignatureLine[], wormholes: ListedWormhole[] = []) =>
  inSections(signatures, wormholes).flatMap(({ key, section, count }) =>
    count === null ? [key] : [`${section} (${count})`, key],
  );

describe("inSections", () => {
  test("sorts every kind into its section, sections in order and rows in theirs", () => {
    const holes = [sig("AAA-003", "Signature", "Wormhole"), sig("AAA-010", "Signature", "Wormhole")];
    expect(
      listed(
        [
          sig("AAA-001", "Anomaly", "Combat"),
          sig("AAA-002", "Signature", "Ore"),
          holes[0],
          sig("AAA-004", "Signature", "Unknown"),
          sig("AAA-005", "Signature", "Data"),
          sig("AAA-006", "Anomaly", "Ore"),
          sig("AAA-007", "Signature", "Relic"),
          sig("AAA-008", "Signature", "Gas"),
          sig("AAA-009", "Signature", "Combat"),
          holes[1],
        ],
        holes.map(wormhole),
      ),
    ).toEqual([
      "Unknown (1)",
      "AAA-004",
      "Wormholes (2)",
      "AAA-003",
      "AAA-010",
      "Other Signatures (5)",
      "AAA-002",
      "AAA-005",
      "AAA-007",
      "AAA-008",
      "AAA-009",
      "Anomalies (2)",
      "AAA-001",
      "AAA-006",
    ]);
  });

  test("a signature with a wormhole's row is listed there alone, whatever its kind", () => {
    const gas = sig("AAA-001", "Signature", "Gas");
    const site = sig("AAA-002", "Signature", "Gas");
    expect(listed([gas, site], [wormhole(gas)])).toEqual([
      "Wormholes (1)",
      "AAA-001",
      "Other Signatures (1)",
      "AAA-002",
    ]);
    expect(listed([gas, site])).toEqual(["Other Signatures (2)", "AAA-001", "AAA-002"]);
  });

  test("a wormhole with no signature counts among the wormholes", () => {
    const hole = sig("AAA-001", "Signature", "Wormhole");
    const unsigned = { key: "1:2", sigId: null, sig: null } as ListedWormhole;
    expect(listed([hole], [unsigned, wormhole(hole)])).toEqual(["Wormholes (2)", "1:2", "AAA-001"]);
    expect(listed([], [unsigned])).toEqual(["Wormholes (1)", "1:2"]);
  });

  test("an anomaly is one whatever its group", () => {
    expect(
      listed([
        sig("AAA-001", "Anomaly", "Unknown"),
        sig("AAA-002", "Anomaly", "Wormhole"),
        sig("AAA-003", "Anomaly", "Gas"),
      ]),
    ).toEqual(["Anomalies (3)", "AAA-001", "AAA-002", "AAA-003"]);
  });

  test("leaves out empty sections", () => {
    expect(listed([])).toEqual([]);
    expect(listed([sig("AAA-001", "Signature", "Gas")])).toEqual(["Other Signatures (1)", "AAA-001"]);
  });
});
