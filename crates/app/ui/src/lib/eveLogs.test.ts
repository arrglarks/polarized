import { describe, expect, it } from "vitest";
import type { EveLogs } from "./bindings";
import { logNoticeText, logStatusText, permissionText } from "./eveLogs";

/** N1 of #541. */
describe("what Settings says about EVE's logs", () => {
  it("names the folder that is read", () => {
    const path = "/home/arr/Documents/EVE/logs";
    expect(logStatusText({ kind: "Reading", path })).toBe(
      "Reading /home/arr/Documents/EVE/logs",
    );
  });

  it("says that it is looking, or that there is nothing to read", () => {
    expect(logStatusText({ kind: "Looking" })).toBe("Looking for EVE's logs…");
    expect(logStatusText({ kind: "NotFound" })).toBe("No EVE logs found on this computer");
  });

  it("names the folder that can't be read", () => {
    const path = "C:\\Users\\Arr\\Documents\\EVE\\logs";
    expect(logStatusText({ kind: "CantRead", path })).toBe(
      "Can't read C:\\Users\\Arr\\Documents\\EVE\\logs",
    );
  });

  it("points to the Mac's settings, where the user can allow reading the folder", () => {
    const logs: EveLogs = {
      read: true,
      status: { kind: "CantRead", path: "/Users/arr/Documents/EVE/logs" },
      folder_chosen: true,
      on_a_mac: true,
      notice: null,
    };
    expect(permissionText(logs)).toBe(
      "Check that Polarized may read it: System Settings > Privacy & Security > Files and Folders.",
    );
    expect(permissionText({ ...logs, on_a_mac: false })).toBeNull();
    expect(permissionText({ ...logs, status: { kind: "Looking" } })).toBeNull();
    expect(permissionText({ ...logs, read: false, status: null })).toBeNull();
  });
});

/** N4 of #541. */
describe("the notices about EVE's logs", () => {
  it("name the folder that can't be read, and what happens then", () => {
    expect(logNoticeText({ kind: "CantRead", path: "/mnt/games/EVE/logs" })).toBe(
      "Can't read EVE's logs in /mnt/games/EVE/logs. Jumps come from EVE's servers.",
    );
  });

  it("tell a Mac user what reading the logs is good for", () => {
    expect(logNoticeText({ kind: "MacHint" })).toBe(
      "Polarized can map jumps within a second by reading EVE's logs.",
    );
  });
});
