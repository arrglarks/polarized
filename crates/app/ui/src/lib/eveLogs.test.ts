import { describe, expect, it } from "vitest";
import type { EsiReason, EveLogs } from "./bindings";
import { jumpSourceText, logNoticeText, logStatusText, permissionText } from "./eveLogs";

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
      can_use_defaults: false,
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

/** S108 and S109 of #541. */
describe("what the Characters menu says a character's jumps come from", () => {
  it("names the logs without a word more", () => {
    expect(jumpSourceText({ kind: "Log" })).toEqual({
      text: "Jumps from EVE's logs",
      reason: null,
    });
  });

  /** The table in N3. */
  const reasons: [EsiReason, string][] = [
    [
      "NoLog",
      "No current chat log on this computer. If EVE runs here, check that it logs chat.",
    ],
    ["MissedJump", "The chat log missed a jump."],
    ["Mismatch", "The chat log didn't match EVE's servers."],
    ["Unreadable", "The chat log can't be read."],
    [
      "NotUnderstood",
      "Polarized can't read system changes in this chat log. The game's language may not be supported.",
    ],
  ];
  it.each(reasons)("names EVE's servers with the reason: %s", (reason, text) => {
    expect(jumpSourceText({ kind: "Esi", reason })).toEqual({
      text: "Jumps from EVE's servers",
      reason: text,
    });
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
