import { describe, expect, it } from "vitest";
import type { CharacterCheck, PeersAcl, RoleMember } from "./bindings";
import { aclCountText, aclStateText, addWarning, characterText, managersText } from "./acl";

function holder(characters: string[], you = false): RoleMember {
  return { key: "ab".repeat(32), characters, short_address: null, you };
}

const ACL: PeersAcl = {
  owner: holder(["Arr Glarks"], true),
  managers: null,
  on: false,
  characters: [],
  max: 1000,
  full: false,
  can_edit: true,
};

const BEE: CharacterCheck = {
  character_id: 2112000001,
  name: "Bee Joiner",
  verdict: "Passes",
  corporation: { id: 109299958, name: "Night Owls" },
  alliance: null,
};

describe("managersText", () => {
  it("says there are none", () => {
    expect(managersText([])).toBe("none");
  });

  it("lists each manager", () => {
    const managers = [holder(["Bee Joiner"]), holder(["Cee"], true)];
    expect(managersText(managers)).toBe("Bee Joiner; Cee (you)");
  });
});

describe("aclStateText", () => {
  it("says what the ACL does on and off", () => {
    expect(aclStateText(ACL)).toBe("Off: everyone in the access policy gets in");
    expect(aclStateText({ ...ACL, on: true })).toBe("On: only the characters below get in, if in the access policy");
  });
});

describe("aclCountText", () => {
  it("counts out of the most it holds", () => {
    const characters = [{ character_id: 1, name: null }];
    expect(aclCountText({ ...ACL, characters })).toBe("1 of 1,000 characters");
  });
});

describe("characterText", () => {
  it("is the name, or the ID until it is known", () => {
    expect(characterText({ character_id: 7, name: "Arr Glarks" })).toBe("Arr Glarks");
    expect(characterText({ character_id: 7, name: null })).toBe("#7");
  });
});

describe("addWarning", () => {
  it("warns only about a character outside the access policy", () => {
    expect(addWarning(BEE)).toBeNull();
    expect(addWarning({ ...BEE, verdict: "NotAllowed" })).toBe(
      "Bee Joiner is not in an allowed corp or alliance, so the ACL alone won't let them in.",
    );
    expect(addWarning({ ...BEE, verdict: "Unverifiable" })).toBe(
      "Bee Joiner can't be checked: the EVE servers gave no answer for it.",
    );
  });
});
