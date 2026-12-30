/** The maps the rules are checked on. */
import { generate } from "./generate";
import { withHubs } from "./hubs";
import type { Shape, TestMap } from "./model";
import { bulk } from "./recipes";

/** The eight test maps, small ones first. Their steps stay as they are, so that averages stay comparable. */
export const TEST_MAPS: TestMap[] = Object.values(
  import.meta.glob("../../testMaps/*.ts", { import: "default", eager: true }) as Record<string, TestMap>,
).sort((p, q) => parseInt(p.name) - parseInt(q.name) || (p.name < q.name ? -1 : 1));

/**
 * The test maps as they start, in the order and by the names that
 * `treePositions.txt` and `treeLines.txt` have them. Those files don't change,
 * so a map that was renamed keeps its first name there.
 */
export const SAVED_TREES: { name: string; start: Shape }[] = TEST_MAPS
  .map(({ name, start }) => ({ name: name === "40-twelve-connections" ? "40-hub" : name, start }))
  .sort((p, q) => (p.name < q.name ? -1 : 1));

const ALL = Boolean(import.meta.env.VITE_ALL_RANDOM_MAPS);

/** Every PR checks 12 random maps, releases and manual CI runs all 120 (`.github/workflows/ci.yml`). */
export const RANDOM_MAPS: TestMap[] = bulk(ALL ? 10 : 1)
  .map((recipe, i) => {
    const map = generate(recipe);
    // They take long to play, so every other map has them.
    return i % 2 === 0 || !ALL ? withHubs(map, recipe.seed) : map;
  });

/** Limit in ms for a test that draws pictures: a hung one must end, but a slow computer gets its time (D3). */
export const SLOW = 120_000;
