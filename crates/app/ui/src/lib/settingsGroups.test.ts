import { beforeEach, describe, expect, it, vi } from "vitest";
import { mapLayout, treeDirection } from "./arrangement";
import type { EveLogs, KillSettings, LogStatus, RouteSettings } from "./bindings";
import { type GroupId, groupValue, SETTINGS_GROUPS, type SettingsShown } from "./settingsGroups";
import { theme } from "./theme";

const kills: KillSettings = {
  choice: "ShowAndWarn",
  warning_range: 3,
  max_warning_range: 10,
  sound: true,
  desktop_notification: true,
};
const routes: RouteSettings = {
  preference: "Shorter",
  eol: "Eol4h",
  mass: "Reduced",
  smallest_hole: "Any",
};
const eveLogs: EveLogs = {
  read: true,
  status: { kind: "Reading", path: "/home/arr/Documents/EVE/logs" },
  can_use_defaults: false,
  on_a_mac: false,
  notice: null,
};

/** What the list says under `group`. */
const value = (group: GroupId, shown: Partial<SettingsShown> = {}) =>
  groupValue(group, { textSize: 100, kills, routes, eveLogs, ...shown });

beforeEach(() => {
  // Picking a theme sets it on the root element.
  vi.stubGlobal("document", { documentElement: { dataset: {} } });
  theme.pick("system");
  mapLayout.pick("tree");
  treeDirection.pick("left-to-right");
  return () => vi.unstubAllGlobals();
});

/** Decision 4 of #766. */
it("lists the groups in order", () => {
  expect(SETTINGS_GROUPS.map((g) => g.title)).toEqual([
    "Appearance",
    "Map view",
    "Routes",
    "Kills",
    "EVE's logs",
    "Polarized",
  ]);
});

/** Decisions 3 and 4 of #766. */
describe("a group's current values in the list", () => {
  it("are the theme and the text size for Appearance", () => {
    expect(value("appearance")).toEqual({ text: "System, 100%", trouble: false });
    theme.pick("dark");
    expect(value("appearance", { textSize: 150 })?.text).toBe("Dark, 150%");
  });

  it("are the layout, with the tree's direction, for Map view", () => {
    expect(value("map")?.text).toBe("Tree, left to right");
    treeDirection.pick("top-to-bottom");
    expect(value("map")?.text).toBe("Tree, top to bottom");
    mapLayout.pick("web");
    expect(value("map")?.text).toBe("Web");
  });

  it("are which routes are preferred for Routes", () => {
    expect(value("routes", { routes: { ...routes, preference: "Safer" } })?.text).toBe("Safer");
    expect(value("routes", { routes: { ...routes, preference: "LessSecure" } })?.text).toBe(
      "Less secure",
    );
  });

  it("say for Kills how near one warns, if any does", () => {
    expect(value("kills")?.text).toBe("Warn: 3 jumps");
    expect(value("kills", { kills: { ...kills, warning_range: 1 } })?.text).toBe("Warn: 1 jump");
    expect(value("kills", { kills: { ...kills, warning_range: 0 } })?.text).toBe(
      "Warn: own system",
    );
    expect(value("kills", { kills: { ...kills, choice: "Show" } })?.text).toBe("Show");
    expect(value("kills", { kills: { ...kills, choice: "Off" } })?.text).toBe("Off");
  });

  it("say whether EVE's logs are read, and that there is trouble with them", () => {
    const logs = (status: LogStatus | null, read = true) =>
      value("logs", { eveLogs: { ...eveLogs, read, status } });
    expect(logs({ kind: "Reading", path: "/logs" })).toEqual({ text: "On", trouble: false });
    expect(logs({ kind: "Looking" })).toEqual({ text: "On", trouble: false });
    expect(logs({ kind: "CantRead", path: "/logs" })).toEqual({
      text: "Can't read",
      trouble: true,
    });
    expect(logs({ kind: "NotFound" })).toEqual({ text: "Not found", trouble: true });
    expect(logs(null, false)).toEqual({ text: "Off", trouble: false });
  });

  it("are left out for Polarized", () => {
    expect(value("app")).toBeNull();
  });
});
