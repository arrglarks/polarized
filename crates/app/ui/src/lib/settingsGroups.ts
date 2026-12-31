// The Settings panel's groups (#766), and what its list says under each.
// Settings that the UI keeps are read here; `Kept` has the others.
import { mapLayout, treeDirection } from "./arrangement";
import type { EveLogs, KillSettings, RouteSettings } from "./bindings";
import { optionLabel } from "./choice.svelte";
import { isLogTrouble } from "./eveLogs";
import { KILLS, rangeText } from "./kills";
import { preferenceText } from "./routeSettings";
import { theme } from "./theme";

export type GroupId = "appearance" | "map" | "routes" | "kills" | "logs" | "app";

export const SETTINGS_GROUPS: readonly { readonly id: GroupId; readonly title: string }[] = [
  { id: "appearance", title: "Appearance" },
  { id: "map", title: "Map view" },
  { id: "routes", title: "Routes" },
  { id: "kills", title: "Kills" },
  { id: "logs", title: "EVE's logs" },
  { id: "app", title: "Polarized" },
];

export interface Kept {
  /** In percent. */
  textSize: number;
  /** These three as last pushed. */
  routes: RouteSettings;
  kills: KillSettings;
  eveLogs: EveLogs;
}

/** A group's current values, in a few words. */
export interface GroupValue {
  text: string;
  /** Whether something is wrong, which the user should see at once. */
  trouble: boolean;
}

/** What `group` is set to, or `null` if the list says nothing of it. */
export function groupValue(group: GroupId, kept: Kept): GroupValue | null {
  const text = valueText(group, kept);
  return text === null
    ? null
    : { text, trouble: group === "logs" && isLogTrouble(kept.eveLogs.status) };
}

function valueText(group: GroupId, { textSize, routes, kills, eveLogs }: Kept): string | null {
  switch (group) {
    case "appearance":
      return `${optionLabel(theme.setting, theme.value)}, ${textSize}%`;
    case "map": {
      const layout = optionLabel(mapLayout.setting, mapLayout.value);
      if (mapLayout.value !== "tree") return layout;
      return `${layout}, ${optionLabel(treeDirection.setting, treeDirection.value).toLowerCase()}`;
    }
    case "routes":
      return preferenceText(routes.preference);
    case "kills":
      return kills.choice === "ShowAndWarn"
        ? `Warn: ${rangeText(kills.warning_range).toLowerCase()}`
        : optionLabel(KILLS, kills.choice);
    case "logs":
      return logsText(eveLogs);
    case "app":
      return null;
  }
}

function logsText({ read, status }: EveLogs): string {
  if (!read) return "Off";
  if (status?.kind === "CantRead") return "Can't read";
  if (status?.kind === "NotFound") return "Not found";
  return "On";
}
