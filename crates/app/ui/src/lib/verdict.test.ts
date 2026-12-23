import { describe, expect, it } from "vitest";
import { nameOrId, verdictMark, verdictText, verdictTitle } from "./verdict";

describe("a check against a gated map's policy", () => {
  it("has one mark per verdict", () => {
    expect(verdictMark("Passes")).toBe("✓");
    expect(verdictMark("NotAllowed")).toBe("✗");
    expect(verdictMark("Unverifiable")).toBe("?");
  });

  it("has one wording per verdict, as a phrase or a tooltip", () => {
    expect(verdictText("NotAllowed")).toBe(
      "not in an allowed corp or alliance",
    );
    expect(verdictText("Unverifiable")).toBe(
      "can't be checked: the EVE servers gave no answer for it",
    );
    expect(verdictTitle("Passes")).toBe("In an allowed corp or alliance");
  });
});

describe("nameOrId", () => {
  it("shows the name, or the raw ID when ESI couldn't say", () => {
    expect(nameOrId({ id: 7, name: "Night Owls" })).toBe("Night Owls");
    expect(nameOrId({ id: 7, name: null })).toBe("#7");
  });
});
