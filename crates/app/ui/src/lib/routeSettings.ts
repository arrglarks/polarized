// The settings routes are chosen by (spec #614, L13), which Rust keeps: the
// `installation` topic has them for Settings, and the `destinations` topic
// the preference that its counts are for.
import type { RoutePreference } from "./bindings";
import type { ChoiceSetting } from "./choice.svelte";

/** In the order the link in the Destinations box's heading takes them. */
export const PREFERENCE: Pick<ChoiceSetting<RoutePreference>, "label" | "options"> = {
  label: "Routes",
  options: [
    { value: "Shorter", label: "Shorter" },
    { value: "Safer", label: "Safer" },
    { value: "LessSecure", label: "Less secure" },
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
