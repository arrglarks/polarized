// Each class's colour (#351), as one of the custom properties in `app.css`.
// Whatever shows a class (a card's badge and statics, a panel's facts) sets
// `--class-colour` to this, and draws with it.

/** The classes with a colour of their own, as the view names them. */
const COLOURED = /^(HS|LS|NS|Pochven|Thera|C[1-6]|C1[3-8])$/;

/** The CSS colour for `cls`: unknown when there is none or it has no colour. */
export function classColour(cls: string | null): string {
  if (cls === null || !COLOURED.test(cls)) return "var(--class-unknown)";
  return `var(--class-${cls.toLowerCase()})`;
}
