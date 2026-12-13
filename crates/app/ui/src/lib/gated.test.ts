import { describe, expect, it } from "vitest";
import type { CharacterCheck, PolicyEntity } from "./bindings";
import {
  addToPolicy,
  canCreate,
  checkText,
  choiceText,
  lookedUp,
  policyCountText,
  policyIds,
  policyNameText,
  suggestionsToShow,
} from "./gated";
import { noticeText } from "./paste";

const CORP: PolicyEntity = { id: 109299958, kind: "Corporation", name: "Hard Knocks Inc." };
const ALLIANCE: PolicyEntity = {
  id: 434243723,
  kind: "Alliance",
  name: "Hard Knocks Citizens",
};

function corps(n: number): PolicyEntity[] {
  return Array.from({ length: n }, (_, i) => ({
    id: 98000000 + i,
    kind: "Corporation" as const,
    name: `Corp ${i}`,
  }));
}

describe("addToPolicy", () => {
  it("adds what isn't listed yet, in order", () => {
    expect(addToPolicy([CORP], [CORP, ALLIANCE])).toEqual([CORP, ALLIANCE]);
  });

  it("stops at 16", () => {
    expect(addToPolicy(corps(15), [CORP, ALLIANCE])).toEqual([...corps(15), CORP]);
  });
});

describe("lookedUp", () => {
  it("adds the one match to the policy", () => {
    expect(lookedUp([ALLIANCE], [CORP])).toEqual({ policy: [ALLIANCE, CORP], choices: [] });
  });

  it("offers several matches to choose from, adding none", () => {
    expect(lookedUp([], [CORP, ALLIANCE])).toEqual({ policy: [], choices: [CORP, ALLIANCE] });
  });

  it("offers only those of several matches not listed yet", () => {
    expect(lookedUp([CORP], [CORP, ALLIANCE])).toEqual({ policy: [CORP], choices: [ALLIANCE] });
  });
});

describe("choiceText", () => {
  it("names each match with its kind", () => {
    expect(choiceText(CORP)).toBe("corp Hard Knocks Inc.");
    expect(choiceText(ALLIANCE)).toBe("alliance Hard Knocks Citizens");
  });
});

describe("policyIds", () => {
  it("splits the policy into corps and alliances for Rust", () => {
    expect(policyIds([ALLIANCE, CORP])).toEqual({
      corp_ids: [109299958],
      alliance_ids: [434243723],
    });
  });
});

describe("canCreate", () => {
  it("needs a name", () => {
    expect(canCreate("", false, [])).toBe(false);
    expect(canCreate("Chain", false, [])).toBe(true);
  });

  it("needs 1 to 16 entries for a gated map", () => {
    expect(canCreate("Chain", true, [])).toBe(false);
    expect(canCreate("Chain", true, [CORP])).toBe(true);
    expect(canCreate("Chain", true, corps(16))).toBe(true);
    expect(canCreate("Chain", true, corps(17))).toBe(false);
  });
});

describe("policyCountText", () => {
  it("counts out of 16 and says who passes", () => {
    expect(policyCountText(2)).toBe(
      "2 of 16. A character passes if its corp, or its corp's alliance, is listed.",
    );
  });
});

describe("suggestionsToShow", () => {
  it("leaves out what is listed, and everything once 16 are", () => {
    expect(suggestionsToShow([CORP, ALLIANCE], [CORP])).toEqual([ALLIANCE]);
    expect(suggestionsToShow([CORP], corps(16))).toEqual([]);
  });
});

describe("policyNameText", () => {
  it("shows the name, or the raw ID when ESI couldn't say", () => {
    expect(policyNameText({ id: 1, kind: "Corporation", name: "Hard Knocks Inc." })).toBe(
      "Hard Knocks Inc.",
    );
    expect(policyNameText({ id: 109299958, kind: "Corporation", name: null })).toBe(
      "#109299958",
    );
  });
});

describe("checkText", () => {
  const check = (c: Partial<CharacterCheck>): CharacterCheck => ({
    character_id: 1,
    name: "Arr Glarks",
    verdict: "Passes",
    corporation: { id: 109299958, name: "Hard Knocks Inc." },
    alliance: { id: 434243723, name: "Hard Knocks Citizens" },
    ...c,
  });

  it("ticks a character that passes, with its corp and alliance", () => {
    expect(checkText(check({}))).toEqual({
      mark: "✓",
      text: "Hard Knocks Inc. · Hard Knocks Citizens",
    });
  });

  it("crosses one that isn't allowed", () => {
    expect(checkText(check({ verdict: "NotAllowed", alliance: null }))).toEqual({
      mark: "✗",
      text: "Hard Knocks Inc. · not in an allowed corp or alliance",
    });
  });

  it("marks one that can't be checked, with raw IDs for missing names", () => {
    expect(
      checkText(check({ verdict: "Unverifiable", corporation: null, alliance: null })),
    ).toEqual({ mark: "?", text: "can't be checked: the EVE servers are unreachable" });
    expect(
      checkText(check({ corporation: { id: 7, name: null }, alliance: null })).text,
    ).toBe("#7");
  });
});

describe("gated map notices", () => {
  it("says to switch a character on after creating", () => {
    expect(
      noticeText({ kind: "GatedMapCreated", map_id: "00", name: "Night Ops" }),
    ).toBe("Switch on a character for Night Ops in Characters to start syncing.");
  });

  it("says to switch on one that passes after joining", () => {
    expect(noticeText({ kind: "GatedMapJoined", map_id: "00", name: "Night Ops" })).toBe(
      "Switch on a character for Night Ops in Characters: the map can't arrive until one passes.",
    );
  });
});
