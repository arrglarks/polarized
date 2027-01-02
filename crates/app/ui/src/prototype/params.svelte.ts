// PROTOTYPE, throwaway: what the page shows, kept in the URL.
export const VARIANTS = [
  { key: "A", name: "A character at a time" },
  { key: "B", name: "A map at a time" },
  { key: "C", name: "One compact list" },
] as const;

/** Each parameter's values, the first being the default. */
export const OPTIONS = {
  variant: ["A", "B", "C"],
  scenario: ["few", "brief", "down", "unused", "expired", "trouble", "none", "one", "many"],
  /** The button's icon. */
  icon: ["users", "rocket", "id-card"],
  /** Which maps make it orange while no character is on for them. */
  unused: ["active", "any", "gated"],
  /** How bad an expired login is. */
  expired: ["failed", "trouble"],
  /** What A's list says under each name. */
  summary: ["maps", "status"],
  /** Where A's "Log in a character" is. */
  login: ["below", "above"],
  /** What A shows with a single character. */
  single: ["nolist", "list"],
  /** What A and B open on. */
  opens: ["last", "trouble"],
} as const;
export type IconName = (typeof OPTIONS)["icon"][number];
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
