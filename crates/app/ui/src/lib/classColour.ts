// Each class's colour (#351), as one of the custom properties in `app.css`.
// Whatever shows a class (a card's badge and statics, a panel's facts) sets
// `--class-colour` to this, and draws with it.

/** The CSS colour for `cls`: unknown when there is none, or app.css has none for it. */
export function classColour(cls: string | null): string {
  if (cls === null) return "var(--class-unknown)";
  return `var(--class-${cls.toLowerCase()}, var(--class-unknown))`;
}

/**
 * How much of its class's colour an inferred class (#258) keeps, in percent;
 * the rest is the unknown colour, so a guess looks less certain than a known
 * class (#424).
 */
export const INFERRED_STRENGTH = 50;

/** `cls`'s colour toned down for an inferred class: mixed with the unknown one. */
export function inferredClassColour(cls: string): string {
  return `color-mix(in srgb, ${classColour(cls)} ${INFERRED_STRENGTH}%, var(--class-unknown))`;
}
