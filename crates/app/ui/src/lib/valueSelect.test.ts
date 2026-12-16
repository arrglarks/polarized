import { describe, expect, test } from "vitest";
import { valueSelect } from "./valueSelect";

describe("a class or size select (#258)", () => {
  test("shows a value set by hand or given as itself, with 'not known' as the default", () => {
    expect(valueSelect("C3", false)).toEqual({
      value: "C3",
      defaultLabel: "not known",
      inferredDefault: false,
    });
    expect(valueSelect(null, false)).toEqual({
      value: "",
      defaultLabel: "not known",
      inferredDefault: false,
    });
  });

  test("makes an inferred value the default option, so choosing one overrides it", () => {
    expect(valueSelect("L", true)).toEqual({
      value: "",
      defaultLabel: "L",
      inferredDefault: true,
    });
  });
});
