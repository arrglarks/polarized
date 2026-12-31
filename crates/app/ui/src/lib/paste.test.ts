import { expect, test } from "vitest";
import { noticeText, offerText } from "./paste";

test("an accepted paste names the system and counts what changed", () => {
  expect(
    noticeText({
      kind: "PasteAccepted",
      map_id: "00",
      system_id: 31000709,
      system_name: "J123555",
      added: 3,
      updated: 0,
      missing: [],
    }),
  ).toBe("Scan pasted into J123555: 3 added");
  expect(
    noticeText({
      kind: "PasteAccepted",
      map_id: "00",
      system_id: 31000709,
      system_name: "J123555",
      added: 0,
      updated: 1,
      missing: ["GHI-789", "JKL-012"],
    }),
  ).toBe("Scan pasted into J123555: 1 updated, 2 not in the scan");
  expect(
    noticeText({
      kind: "PasteAccepted",
      map_id: "00",
      system_id: 31000709,
      system_name: "J123555",
      added: 0,
      updated: 0,
      missing: [],
    }),
  ).toBe("Scan pasted into J123555: nothing new");
});

test("a paste during a held jump says what it waits for", () => {
  expect(
    noticeText({ kind: "PasteWaiting", character: "Arr", system_name: "Jita" }),
  ).toBe("Scan waiting: checking how Arr got to Jita.");
});

test("an ignored paste says why", () => {
  expect(
    noticeText({ kind: "PasteIgnored", reason: "select a system first" }),
  ).toBe("Scan ignored: select a system first");
  expect(noticeText({ kind: "BackgroundFailure", message: "disk full" })).toBe(
    "disk full",
  );
});

test("a gated map's re-check says who was dropped or switched off", () => {
  const map = { map_id: "m", map: "Night Ops" };
  expect(
    noticeText({
      kind: "PeerDropped",
      ...map,
      peer: "abcdefghij…",
      gate: "NotAllowed",
    }),
  ).toBe(
    "Dropped abcdefghij… from Night Ops: none of its characters is in an allowed corp or alliance any more.",
  );
  expect(
    noticeText({
      kind: "PeerDropped",
      ...map,
      peer: "abcdefghij…",
      gate: "Unverifiable",
    }),
  ).toBe(
    "Dropped abcdefghij… from Night Ops: its characters couldn't be checked with the EVE servers for over 24 h.",
  );
  expect(
    noticeText({ kind: "CharacterSwitchedOff", ...map, character: "Bee" }),
  ).toBe(
    "Bee left the allowed corps, so it's switched off in Night Ops. Members no longer see its jumps or where it is.",
  );
  expect(
    noticeText({ kind: "LastCharacterGone", ...map, character: "Arr" }),
  ).toBe(
    "Arr left the allowed corps. With no character in them, you're disconnected from Night Ops: you keep your copy, but get no new updates.",
  );
  expect(
    noticeText({ kind: "RemovedFromAcl", ...map, character: "Bee", last: false }),
  ).toBe(
    "Removed from this map's ACL: Bee is switched off in Night Ops. Members no longer see its jumps or where it is.",
  );
  expect(
    noticeText({ kind: "RemovedFromAcl", ...map, character: "Arr", last: true }),
  ).toBe(
    "Removed from this map's ACL: Arr is switched off. With no character left, you're disconnected from Night Ops: you keep your copy, but get no new updates.",
  );
  expect(noticeText({ kind: "EsiUnreachableInGrace", ...map })).toBe(
    "EVE servers unreachable: members of Night Ops checked in the last 24 h keep syncing; new ones wait.",
  );
});

test("the removal offer counts the signatures", () => {
  expect(offerText("J123555", 1)).toBe(
    "1 signature in J123555 wasn't in this scan — remove it?",
  );
  expect(offerText("J123555", 3)).toBe(
    "3 signatures in J123555 weren't in this scan — remove them?",
  );
});

test("an invite to a map you're in says how many addresses it added", () => {
  const text = (added: number) =>
    noticeText({ kind: "AddressesAdded", map_id: "m", name: "Chain", added });
  expect(text(3)).toBe("Added 3 addresses to Chain.");
  expect(text(1)).toBe("Added 1 address to Chain.");
  expect(text(0)).toBe("You already had every address in this invite; trying them again.");
});
