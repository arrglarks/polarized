import { describe, expect, it } from "vitest";
import type { RoleMember } from "./bindings";
import { leaveAnywayQuestion, roleMemberText } from "./ownership";

function member(characters: string[], short_address: string | null = "abcdefghij…", you = false): RoleMember {
  return { key: "ab".repeat(32), characters, short_address, you };
}

describe("roleMemberText", () => {
  it("names a member by its characters on the roster, and says when it is you", () => {
    expect(roleMemberText(member(["Arr Glarks", "Bee Joiner"]))).toBe("Arr Glarks, Bee Joiner");
    expect(roleMemberText(member(["Arr Glarks"], null, true))).toBe("Arr Glarks (you)");
  });

  it("falls back to its address while it has no characters there", () => {
    expect(roleMemberText(member([]))).toBe("abcdefghij…");
    expect(roleMemberText(member([], null))).toBe("a member not on the roster yet");
    expect(roleMemberText(member([], null, true))).toBe("you");
  });
});

describe("leaveAnywayQuestion", () => {
  it("asks the owner again, saying nobody will be able to change the managers", () => {
    expect(leaveAnywayQuestion({ kind: "NeedsOwnerConfirmation", map: "Night Ops" })).toEqual({
      message: "Leave Night Ops anyway?",
      detail:
        "You own it and haven't handed ownership over. Leave anyway: nobody will be able to change the managers.",
    });
  });

  it("asks nothing once the map is left", () => {
    expect(leaveAnywayQuestion({ kind: "Left" })).toBeNull();
  });
});
