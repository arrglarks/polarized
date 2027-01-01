import { describe, expect, test } from "vitest";
import { isUndoShortcut, toastText, undoText } from "./undo";

describe("toastText", () => {
  test("says how many systems the action hid", () => {
    expect(toastText({ action: { kind: "RemovedSignature", sig_id: "ABC-123", to: ["J150401"] }, hidden: 5, until_panel_closes: false })).toBe(
      "Removed ABC-123 and its connection to J150401. 5 systems are now hidden.",
    );
    expect(toastText({ action: { kind: "Removed", connections: 1 }, hidden: 1, until_panel_closes: false })).toBe(
      "Removed the connection. 1 system is now hidden.",
    );
  });

  test("says of a chain with only online characters left when it shows", () => {
    const left = { system: "J150401", only_while_online: true };
    expect(toastText({ action: { kind: "Unpinned", ...left }, hidden: 0, until_panel_closes: false })).toBe(
      "Unpinned J150401. Its chain now shows only while a character is online in it.",
    );
    expect(toastText({ action: { kind: "RemovedHome", ...left }, hidden: 0, until_panel_closes: false })).toBe(
      "Removed home J150401. Its chain now shows only while a character is online in it.",
    );
  });

  test("counts what an Unpin and a removed home hid the same way", () => {
    const gone = { system: "J150401", only_while_online: false };
    expect(toastText({ action: { kind: "Unpinned", ...gone }, hidden: 12, until_panel_closes: false })).toBe(
      "Unpinned J150401. 12 systems are now hidden.",
    );
    expect(toastText({ action: { kind: "RemovedHome", ...gone }, hidden: 12, until_panel_closes: false })).toBe(
      "Removed home J150401. 12 systems are now hidden.",
    );
  });

  test("says that they hide once the panel is closed if that keeps all of them", () => {
    const kept = (hidden: number) => ({ hidden, until_panel_closes: true });
    const gone = { system: "J150401", only_while_online: false };
    expect(toastText({ action: { kind: "RemovedSignature", sig_id: "ABC-123", to: ["J150401"] }, ...kept(5) })).toBe(
      "Removed ABC-123 and its connection to J150401. 5 systems hide once you close the panel.",
    );
    expect(toastText({ action: { kind: "Unpinned", ...gone }, ...kept(12) })).toBe(
      "Unpinned J150401. 12 systems hide once you close the panel.",
    );
    expect(toastText({ action: { kind: "RemovedHome", ...gone }, ...kept(1) })).toBe(
      "Removed home J150401. 1 system hides once you close the panel.",
    );
  });

  test("says only what was done if it hid none", () => {
    expect(toastText({ action: { kind: "Removed", connections: 1 }, hidden: 0, until_panel_closes: false })).toBe(
      "Removed the connection",
    );
  });
});

describe("undoText", () => {
  test("a removal names the connections it took", () => {
    expect(undoText({ kind: "Removed", connections: 1 })).toBe(
      "Removed the connection",
    );
    expect(undoText({ kind: "Removed", connections: 2 })).toBe(
      "Removed 2 connections",
    );
  });

  test("a removed signature names its connection's far end, or each one's in a conflict", () => {
    expect(undoText({ kind: "RemovedSignature", sig_id: "ABC-123", to: ["J150401"] })).toBe(
      "Removed ABC-123 and its connection to J150401",
    );
    expect(
      undoText({ kind: "RemovedSignature", sig_id: "ABC-123", to: ["J150401", "J123456"] }),
    ).toBe("Removed ABC-123 and its connections to J150401 and J123456");
    expect(
      undoText({ kind: "RemovedSignature", sig_id: "ABC-123", to: ["J150401", "J123456", "Jita"] }),
    ).toBe("Removed ABC-123 and its connections to J150401, J123456 and Jita");
  });

  test("a founding signature pointed elsewhere names it and where it leads", () => {
    expect(undoText({ kind: "Pointed", sig_id: "ABC-123", to: "J123456" })).toBe(
      "Pointed ABC-123 at J123456",
    );
  });

  test("a conflict's Keep names the signature and the hole it kept", () => {
    expect(undoText({ kind: "Kept", sig_id: "ABC-123", to: "J123456" })).toBe(
      "Kept ABC-123 as the hole to J123456",
    );
  });

  test("a switched founding signature names the old one and the new", () => {
    expect(undoText({ kind: "Switched", from: "ABC-123", to: "XYZ-987" })).toBe(
      "Switched ABC-123 to XYZ-987",
    );
  });

  test("a tidy up names the map", () => {
    expect(undoText({ kind: "TidiedUp" })).toBe("Tidied up the map");
  });

  test("a founding signature set back to unknown names it", () => {
    expect(undoText({ kind: "SetUnknown", sig_id: "ABC-123" })).toBe(
      "Set ABC-123 back to unknown",
    );
  });

  test("an Unpin and a removed home name the system", () => {
    expect(undoText({ kind: "Unpinned", system: "Jita", only_while_online: false })).toBe(
      "Unpinned Jita",
    );
    expect(undoText({ kind: "RemovedHome", system: "J150401", only_while_online: false })).toBe(
      "Removed home J150401",
    );
  });

  test("one deleted signature is named, several are counted", () => {
    expect(undoText({ kind: "DeletedSignatures", sig_ids: ["ABC-123"] })).toBe(
      "Deleted signature ABC-123",
    );
    expect(
      undoText({ kind: "DeletedSignatures", sig_ids: ["AAA-111", "BBB-222", "CCC-333"] }),
    ).toBe("Deleted 3 signatures");
  });

  test("a mass report names what it was on and the mass seen", () => {
    expect(undoText({ kind: "ReportedMass", reported_on: "Jita → J123456", mass: "Critical" })).toBe(
      "Reported Jita → J123456 mass critical",
    );
    expect(undoText({ kind: "ReportedMass", reported_on: "ABC-123", mass: "Reduced" })).toBe(
      "Reported ABC-123 mass reduced",
    );
  });

  test("a collapse names the connection", () => {
    expect(undoText({ kind: "MarkedCollapsed", connection: "Jita → J123456" })).toBe(
      "Marked Jita → J123456 collapsed",
    );
  });

  test("a private destination taken off the list is named", () => {
    expect(undoText({ kind: "RemovedPrivateDestination", system: "Jita" })).toBe(
      "Removed private destination Jita",
    );
  });

  test("a map-wide destination taken off the list is named", () => {
    expect(undoText({ kind: "RemovedMapDestination", system: "Jita" })).toBe(
      "Removed map-wide destination Jita",
    );
  });
});

describe("isUndoShortcut", () => {
  const key = (over: Partial<KeyboardEvent>) => ({
    key: "z",
    metaKey: false,
    ctrlKey: false,
    shiftKey: false,
    altKey: false,
    ...over,
  });

  test("Cmd+Z on macOS, Ctrl+Z elsewhere", () => {
    expect(isUndoShortcut(key({ metaKey: true }), true)).toBe(true);
    expect(isUndoShortcut(key({ ctrlKey: true }), false)).toBe(true);
    expect(isUndoShortcut(key({ ctrlKey: true }), true)).toBe(false);
    expect(isUndoShortcut(key({ metaKey: true }), false)).toBe(false);
  });

  test("Caps Lock doesn't stop it", () => {
    expect(isUndoShortcut(key({ key: "Z", ctrlKey: true }), false)).toBe(true);
  });

  test("there is no redo, and other keys and plain Z do nothing", () => {
    expect(isUndoShortcut(key({ ctrlKey: true, shiftKey: true }), false)).toBe(false);
    expect(isUndoShortcut(key({ ctrlKey: true, altKey: true }), false)).toBe(false);
    expect(isUndoShortcut(key({ key: "y", ctrlKey: true }), false)).toBe(false);
    expect(isUndoShortcut(key({}), false)).toBe(false);
  });
});
