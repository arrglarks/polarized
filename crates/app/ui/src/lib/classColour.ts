// Each class's colour (#351), as one of the custom properties in `app.css`.
// Whatever shows a class (a card's badge and statics, a panel's facts) sets
// `--class-colour` to this, and draws with it.

/** The CSS colour for `cls`: unknown when there is none, or app.css has none for it. */
export function classColour(cls: string | null): string {
  if (cls === null) return "var(--class-unknown)";
  return `var(--class-${cls.toLowerCase()}, var(--class-unknown))`;
}
