import { describe, expect, test } from "vitest";
import type { FarEnd } from "./bindings";
import { farEndText } from "./farEnd";

function far(extra: Partial<FarEnd> = {}, system: Partial<FarEnd["system"]> = {}): FarEnd {
  return {
    connection_id: "31000007:31000709",
    hole_type: "N062",
    system: {
      id: 31000007,
      name: "J105443",
      class: "C1",
      label: null,
      home: false,
      ...system,
    },
    size: null,
    collapsed: false,
    far_sig_id: "XYZ-987",
    founding: false,
    ...extra,
  };
}

describe("farEndText", () => {
  test("hole type, then the far system's name, class and label, then its sig", () => {
    expect(farEndText(far({}, { label: "Farm" }))).toBe(
      "N062 → J105443 C1 Farm · XYZ-987",
    );
  });

  test("a home gets ⌂, and a collapsed connection says so", () => {
    expect(
      farEndText(far({ collapsed: true }, { name: "J123555", class: "C2", home: true })),
    ).toBe("N062 → ⌂ J123555 C2 · collapsed · XYZ-987");
  });

  test("the connection's size follows where it leads", () => {
    expect(farEndText(far({ size: "L" }))).toBe("N062 → J105443 C1 · L · XYZ-987");
  });

  test("leaves out what isn't known", () => {
    expect(farEndText(far({ hole_type: null, far_sig_id: null }, { class: null }))).toBe(
      "→ J105443",
    );
  });
});
