/** What a top bar button says of what its menu is about: `HealthButton.svelte`
 * draws it. */
export interface Health {
  /** Green, yellow or orange, and red. */
  level: "ok" | "trouble" | "failed";
  /** Everything that isn't as it should be, worst first, for the button's
   * name and tooltip. */
  text: string;
}
