import { describe, expect, test } from "vitest";
import type { ScanGroup, SignatureGroup } from "./bindings";
import { KINDS, kindOf } from "./signatureKind";

const GROUPS: SignatureGroup[] = ["Unknown", "Wormhole", "Data", "Relic", "Gas", "Combat", "Ore"];

describe("kindOf", () => {
  test("the picker offers ten kinds, and each shows as itself once written", () => {
    expect(KINDS.map((k) => k.name)).toEqual([...GROUPS, "Combat anomaly", "Ore anomaly", "Anomaly"]);
    for (const kind of KINDS) expect(kindOf(kind.scanGroup, kind.group)).toBe(kind);
  });

  test("a signature's kind is its group", () => {
    for (const group of GROUPS) expect(kindOf("Signature", group).name).toBe(group);
  });

  test.each<[ScanGroup, SignatureGroup, string]>([
    ["Anomaly", "Combat", "Combat anomaly"],
    ["Anomaly", "Ore", "Ore anomaly"],
    ["Anomaly", "Unknown", "Anomaly"],
    ["Anomaly", "Gas", "Anomaly"],
    ["Anomaly", "Data", "Anomaly"],
    ["Anomaly", "Relic", "Anomaly"],
    ["Anomaly", "Wormhole", "Anomaly"],
  ])("%s + %s shows as %s", (scanGroup, group, name) => {
    expect(kindOf(scanGroup, group).name).toBe(name);
  });
});
