import type { Recipe } from "./generate";

/** What the test maps in `testMaps/` were made from, but for the one from a real map. */
export const RECIPES: Recipe[] = [
  { name: "15-one-loop", about: "A small chain with one loop.", seed: 1, systems: 15, chains: [1], loops: 1, unknowns: 2 },
  {
    name: "15-three-loops", about: "A small chain with three loops and two connections between the same systems.",
    seed: 2, systems: 15, chains: [1], loops: 3, parallels: 1, collapsed: 1, unknowns: 1,
  },
  {
    name: "40-two-homes", about: "Two linked homes, two loops.",
    seed: 3, systems: 40, chains: [2], loops: 2, collapsed: 2, unknowns: 5,
  },
  {
    name: "40-twelve-connections", about: "A system with 12 connections, four loops, two connections between the same systems.",
    seed: 4, systems: 40, chains: [1], loops: 4, busiest: 12, parallels: 1, collapsed: 1, unknowns: 4,
  },
  { name: "40-eight-loops", about: "As many loops as we expect, in a middle-sized chain.", seed: 5, systems: 40, chains: [1], loops: 8, unknowns: 4 },
  {
    name: "100-three-homes", about: "Two linked homes and a chain of its own, an EVE-Scout hub with 18 dead ends, pinned systems, five loops.",
    seed: 6, systems: 100, chains: [2, 1], loops: 5, deadEnds: 18, parallels: 2, collapsed: 4, unknowns: 10, pins: 2,
  },
  {
    name: "100-eight-loops", about: "One home, a system with 15 connections, eight loops.",
    seed: 7, systems: 100, chains: [1], loops: 8, busiest: 15, parallels: 1, collapsed: 3, unknowns: 8,
  },
];

/** Many random maps, so that the web isn't tuned to the few in `testMaps/`. */
export function bulk(perKind: number): Recipe[] {
  return [15, 40, 100].flatMap((systems) =>
    [1, 2, 4, 8].flatMap((loops) =>
      Array.from({ length: perKind }, (_, i): Recipe => ({
        name: `${systems} systems, ${loops} loops`, about: "", seed: 1000 * systems + 100 * loops + i, systems, loops,
        // A second chain or home in every other map, a system with many connections in every third.
        chains: [[1], [2], [1, 1], [1]][i % 4],
        ...(i % 3 === 0 && { busiest: Math.max(5, Math.round(systems * 0.15)) }),
        joins: true,
        // Maps of more than 100 systems aren't what the web is measured on.
        largeSync: systems < 100,
        unknowns: Math.round(systems / 10), parallels: i % 2, collapsed: Math.round(systems / 20),
      }))));
}
