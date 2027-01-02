// PROTOTYPE, throwaway: what the page shows, kept in the URL.
export const VARIANTS = [
  { key: "A", name: "Before the system's name" },
  { key: "B", name: "In the class badge" },
  { key: "C", name: "Tab on the card's edge" },
  { key: "D", name: "On the line's label" },
  { key: "E", name: "On the line, in front of the card" },
  { key: "today", name: "As it is today" },
] as const;

/** Each parameter's values, the first being the default. */
export const OPTIONS = {
  variant: ["A", "B", "C", "D", "E", "today"],
  map: ["small", "real", "loops"],
  /** How much of the sig ID. */
  length: ["short", "full"],
  /** With `short`: the full ID where two signatures of a system start alike. */
  alike: ["full", "short"],
  /** Lines that aren't part of the tree: no signature, that of the end drawn first, or of both. */
  loops: ["none", "one", "both"],
  /** The other information on a line: `XL · 3h · <50%`, or `XL · EOL · 3h 07m · reduced`. */
  labels: ["short", "long"],
  /** Whether the far side's signature, which leads back, shows too. */
  back: ["no", "yes"],
} as const;
type Key = keyof typeof OPTIONS;
type Values = { [K in Key]: (typeof OPTIONS)[K][number] };

const url = new URLSearchParams(location.search);
const start = Object.fromEntries(
  Object.entries(OPTIONS).map(([key, values]) => {
    const asked = url.get(key);
    return [key, (values as readonly string[]).includes(asked ?? "") ? asked : values[0]];
  }),
) as Values;

export const params = $state<Values>(start);

export function setParam<K extends Key>(key: K, value: Values[K]) {
  params[key] = value;
  const next = new URL(location.href);
  next.searchParams.set(key, value);
  history.replaceState(null, "", next);
}

export function stepVariant(by: number) {
  const i = VARIANTS.findIndex((v) => v.key === params.variant);
  setParam("variant", VARIANTS[(i + by + VARIANTS.length) % VARIANTS.length].key);
}
