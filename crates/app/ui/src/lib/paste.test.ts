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
