import { describe, expect, test } from "vitest";
import type { ScanGroup, SignatureGroup } from "./bindings";
import { inSections } from "./kindSections";

const sig = (sig_id: string, scan_group: ScanGroup, group: SignatureGroup) => ({
  sig_id,
  scan_group,
  group,
});

/** Each section's name with the sig IDs in it. */
const listed = (signatures: ReturnType<typeof sig>[]) =>
  inSections(signatures).map((s) => [s.name, s.signatures.map((x) => x.sig_id)]);

describe("inSections", () => {
  test("sorts every kind into its section, sections in order and rows in theirs", () => {
    expect(
      listed([
        sig("AAA-001", "Anomaly", "Combat"),
        sig("AAA-002", "Signature", "Ore"),
        sig("AAA-003", "Signature", "Wormhole"),
        sig("AAA-004", "Signature", "Unknown"),
        sig("AAA-005", "Signature", "Data"),
        sig("AAA-006", "Anomaly", "Ore"),
        sig("AAA-007", "Signature", "Relic"),
        sig("AAA-008", "Signature", "Gas"),
        sig("AAA-009", "Signature", "Combat"),
        sig("AAA-010", "Signature", "Wormhole"),
      ]),
    ).toEqual([
      ["Unknown", ["AAA-004"]],
      ["Wormholes", ["AAA-003", "AAA-010"]],
      ["Other Signatures", ["AAA-002", "AAA-005", "AAA-007", "AAA-008", "AAA-009"]],
      ["Anomalies", ["AAA-001", "AAA-006"]],
    ]);
  });

  test("an anomaly is one whatever its group", () => {
    expect(
      listed([
        sig("AAA-001", "Anomaly", "Unknown"),
        sig("AAA-002", "Anomaly", "Wormhole"),
        sig("AAA-003", "Anomaly", "Gas"),
      ]),
    ).toEqual([["Anomalies", ["AAA-001", "AAA-002", "AAA-003"]]]);
  });

  test("leaves out empty sections", () => {
    expect(listed([])).toEqual([]);
    expect(listed([sig("AAA-001", "Signature", "Gas")])).toEqual([
      ["Other Signatures", ["AAA-001"]],
    ]);
  });
});
