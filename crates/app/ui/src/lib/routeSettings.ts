// The settings routes are chosen by (spec #614, L13), which Rust keeps: the
// `installation` topic has them for Settings, and the `destinations` topic
// the preference that its counts are for.
import type { RouteEol, RouteMass, RoutePreference, SmallestHole } from "./bindings";
import type { ChoiceSetting } from "./choice.svelte";

/** What Settings shows of a setting that Rust keeps. */
type KeptSetting<T extends string> = Pick<ChoiceSetting<T>, "label" | "options">;

/** In the order the link in the Destinations box's heading takes them. */
export const PREFERENCE: KeptSetting<RoutePreference> = {
  label: "Routes",
  options: [
    { value: "Shorter", label: "Shorter" },
    { value: "Safer", label: "Safer" },
    { value: "LessSecure", label: "Less secure" },
  ],
};

export const EOL: KeptSetting<RouteEol> = {
  label: "Routes use end-of-life connections",
  options: [
    { value: "None", label: "None" },
    { value: "Eol4h", label: "EOL 4h" },
    { value: "Eol1h", label: "EOL 4h and 1h" },
  ],
};

export const MASS: KeptSetting<RouteMass> = {
  label: "Routes use low-mass connections",
  options: [
    { value: "None", label: "None" },
    { value: "Reduced", label: "Reduced" },
    { value: "Critical", label: "Reduced and critical" },
  ],
};

export const SMALLEST_HOLE: KeptSetting<SmallestHole> = {
  label: "Smallest hole for routes",
  options: [
    { value: "Any", label: "Any" },
    { value: "M", label: "M" },
    { value: "L", label: "L" },
    { value: "XL", label: "XL" },
  ],
};

const place = (preference: RoutePreference) =>
  PREFERENCE.options.findIndex((o) => o.value === preference);

export function preferenceText(preference: RoutePreference): string {
  return PREFERENCE.options[place(preference)].label;
}

/** What a press of the link takes after `preference` (L7). */
export function nextPreference(preference: RoutePreference): RoutePreference {
  const { options } = PREFERENCE;
  return options[(place(preference) + 1) % options.length].value;
}
