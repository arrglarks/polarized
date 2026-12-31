// The Settings panel's groups (#766), and what its list says under each.
import { mapLayout, treeDirection } from "./arrangement";
import type { EveLogs, KillSettings, RouteSettings } from "./bindings";
import { optionLabel } from "./choice.svelte";
import { logTrouble } from "./eveLogs";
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

/** What the groups' values are made of, besides the settings read here. */
export interface SettingsShown {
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
export function groupValue(
  group: GroupId,
  { textSize, routes, kills, eveLogs }: SettingsShown,
): GroupValue | null {
  const fine = (text: string) => ({ text, trouble: false });
  switch (group) {
    case "appearance":
      return fine(`${optionLabel(theme.setting, theme.value)}, ${textSize}%`);
    case "map": {
      const layout = optionLabel(mapLayout.setting, mapLayout.value);
      if (mapLayout.value !== "tree") return fine(layout);
      const direction = optionLabel(treeDirection.setting, treeDirection.value);
      return fine(`${layout}, ${direction.toLowerCase()}`);
    }
    case "routes":
      return fine(preferenceText(routes.preference));
    case "kills":
      return fine(
        kills.choice === "ShowAndWarn"
          ? `Warn: ${rangeText(kills.warning_range).toLowerCase()}`
          : optionLabel(KILLS, kills.choice),
      );
    case "logs": {
      const trouble = logTrouble(eveLogs.status);
      return trouble ? { text: trouble, trouble: true } : fine(eveLogs.read ? "On" : "Off");
    }
    case "app":
      return null;
  }
}
