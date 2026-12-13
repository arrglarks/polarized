import { expect, test } from "vitest";
import { isTextEntry, noticeText, offerText } from "./paste";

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
  expect(noticeText({ kind: "EsiUnreachableInGrace", ...map })).toBe(
    "EVE servers unreachable: members of Night Ops checked in the last 24 h keep syncing; new ones wait.",
  );
});

test("the removal offer counts the signatures", () => {
  expect(offerText(1)).toBe("1 signature wasn't in this scan — remove it?");
  expect(offerText(3)).toBe("3 signatures weren't in this scan — remove them?");
});

test("pastes into text fields are left to the field", () => {
  const el = (tagName: string, isContentEditable = false) => ({
    tagName,
    isContentEditable,
  });

  expect(isTextEntry(el("INPUT"))).toBe(true);
  expect(isTextEntry(el("TEXTAREA"))).toBe(true);
  expect(isTextEntry(el("DIV", true))).toBe(true);
  expect(isTextEntry(el("SELECT"))).toBe(false);
  expect(isTextEntry(el("DIV"))).toBe(false);
  expect(isTextEntry(el("BODY"))).toBe(false);
  expect(isTextEntry(null)).toBe(false);
});
