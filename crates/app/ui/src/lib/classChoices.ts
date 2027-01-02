// Which of the classes a member can set by hand are always in reach
// (`ClassToggles.svelte`): most wormholes lead to one of these.

const COMMON = ["C1", "C2", "C3", "C4", "C5", "C6", "HS", "LS", "NS"];

/** The view's `classes` (`MapView.classes`) as the two strips offer them. */
export function classChoices(classes: readonly string[]): { common: string[]; other: string[] } {
  return {
    common: COMMON.filter((cls) => classes.includes(cls)),
    other: classes.filter((cls) => !COMMON.includes(cls)),
  };
}
