// The settings routes are chosen by (spec #614, L13), which Rust keeps: the
// `installation` topic has them for Settings, and the `destinations` topic
// the preference that its counts are for.
import type { RouteEol, RouteMass, RoutePreference, SmallestHole } from "./bindings";
import { optionLabel, type ShownSetting } from "./choice.svelte";

/** In the order the link in the Destinations box's heading takes them. */
export const PREFERENCE: ShownSetting<RoutePreference> = {
  label: "Prefer",
  name: "Prefer routes that are",
  options: [
    { value: "Shorter", label: "Shorter" },
    { value: "Safer", label: "Safer" },
    { value: "LessSecure", label: "Less secure" },
  ],
};

export const EOL: ShownSetting<RouteEol> = {
  label: "End-of-life connections",
  name: "End-of-life connections that routes use",
  options: [
    { value: "None", label: "None" },
    { value: "Eol4h", label: "EOL 4h" },
    { value: "Eol1h", label: "EOL 4h and 1h" },
  ],
};

export const MASS: ShownSetting<RouteMass> = {
  label: "Low-mass connections",
  name: "Low-mass connections that routes use",
  options: [
    { value: "None", label: "None" },
    { value: "Reduced", label: "Reduced" },
    { value: "Critical", label: "Reduced and critical" },
  ],
};

export const SMALLEST_HOLE: ShownSetting<SmallestHole> = {
  label: "Smallest hole",
  name: "Smallest hole for routes",
  options: [
    { value: "Any", label: "Any" },
    { value: "M", label: "M" },
    { value: "L", label: "L" },
    { value: "XL", label: "XL" },
  ],
};

export function preferenceText(preference: RoutePreference): string {
  return optionLabel(PREFERENCE, preference);
}

/** What a press of the link takes after `preference` (L7). */
export function nextPreference(preference: RoutePreference): RoutePreference {
  const { options } = PREFERENCE;
  const place = options.findIndex((o) => o.value === preference);
  return options[(place + 1) % options.length].value;
}
