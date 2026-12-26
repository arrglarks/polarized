import { describe, expect, it } from "vitest";
import type { EsiReason } from "./bindings";
import { jumpSourceText, logStatusText } from "./eveLogs";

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
