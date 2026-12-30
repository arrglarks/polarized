/** Adds a tidy up to a map's steps, and its undo after one more step (#688 D46 to D48, D52). */
import type { Step, TestMap } from "./model";

/** More changes than this in a step are a large sync, which would take longest and say no more. */
const MANY = 20;

/**
 * `map` with one of its steps between a tidy up and the undo of that: the first
 * that folds a hub, so that this is seen after a tidy up, or else the last but
 * a large sync. No more than that, as drawing from scratch takes long.
 */
export function withTidyUp(map: TestMap): TestMap {
  // A step that brings back the map of `sameAs` steps ago needs those to stay as they are.
  const isFree = (_: Step, i: number) =>
    map.steps.every(({ sameAs = 0 }, k) => sameAs === 0 || i > k || i <= k - sameAs);
  const free = map.steps.map((step, i) => ({ step, i })).filter(({ step, i }) => isFree(step, i));
  const folds = free.filter(({ step }) => step.changes.some((c) => c.do === "fold"));
  const at = (folds[0] ?? free.filter(({ step }) => step.changes.length <= MANY).at(-1))?.i;
  if (at === undefined) throw new Error(`no step of ${map.name} can come after a tidy up`);
  const { follow } = map.steps[at];
  return {
    ...map,
    steps: [
      ...map.steps.slice(0, at),
      { name: "The map is tidied up", follow, changes: [], tidyUp: true },
      map.steps[at],
      { name: "The tidy up is undone", follow, changes: [], undoTidyUp: 3 },
      ...map.steps.slice(at + 1),
    ],
  };
}
