import { describe, expect, it } from "vitest";
import { logStatusText } from "./eveLogs";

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
