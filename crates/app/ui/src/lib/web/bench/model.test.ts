import { describe, expect, test } from "vitest";
import { generate } from "./generate";
import { TEST_MAPS } from "./maps";
import { cutOff, play, type Shape, type TestMap } from "./model";
import { RECIPES } from "./recipes";

describe("changes", () => {
  const link = (id: string, a: number, b: number) => ({ id, a, b, collapsed: false, imported: false });
  const start: Shape = {
    homes: [1], pins: [4], hubs: [], unfolded: [], systems: [1, 2, 3, 4],
    connections: [link("x", 1, 2), link("y", 2, 3), link("z", 3, 4)], unknowns: [{ system: 3, sig_id: "u" }],
  };

  test("a cut takes what no home reaches but pins, and undo brings it back", () => {
    expect([...cutOff(start, "y")]).toEqual([3]);
    const map: TestMap = { name: "", about: "", start, steps: [
      { name: "", follow: 1, changes: [{ do: "cut", connection: "y" }] },
      { name: "", follow: 1, changes: [{ do: "undo" }] },
    ] };
    const [, cut, back] = play(map);
    expect(cut).toMatchObject({ systems: [1, 2, 4], unknowns: [] });
    expect(cut.connections.map((c) => c.id)).toEqual(["x"]);
    expect(back).toEqual(start);
  });
});

test("the generator still makes the test maps, steps included, so its random maps are the same too", () => {
  // The eighth is a real map's shape.
  expect(TEST_MAPS).toHaveLength(8);
  for (const recipe of RECIPES) expect(generate(recipe)).toEqual(TEST_MAPS.find((m) => m.name === recipe.name));
});
