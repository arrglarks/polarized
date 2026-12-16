import { describe, expect, test } from "vitest";
import { centreTarget } from "./follow";

const J123555 = 31000709;
const J105443 = 31000007;

describe("centreTarget", () => {
  const nodes = [{ id: String(J123555) }, { id: "-31000005" }];

  test("centres on the followed character's system when its card is drawn", () => {
    expect(centreTarget({ system: J123555, name: "Arr Glarks" }, nodes)).toEqual({
      node: String(J123555),
      title: "Centre on Arr Glarks",
    });
  });

  test("is off with no character to follow", () => {
    expect(centreTarget(null, nodes)).toEqual({
      node: null,
      title: "No character to follow on this map",
    });
  });

  test("is off while the character's system is folded away", () => {
    expect(centreTarget({ system: J105443, name: "Bee" }, nodes)).toEqual({
      node: null,
      title: "Bee's system is folded into a group",
    });
  });
});
