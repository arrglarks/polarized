import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { holdTimer, isUndoShortcut, UNDO_MS, undoText } from "./undo";

describe("undoText", () => {
  test("a cascade removal names the systems it took", () => {
    expect(undoText({ kind: "Removed", systems: 4, connections: 5 })).toBe("Removed 4 systems");
    expect(undoText({ kind: "Removed", systems: 1, connections: 2 })).toBe("Removed 1 system");
  });

  test("a removal that took no system names the connections", () => {
    expect(undoText({ kind: "Removed", systems: 0, connections: 1 })).toBe(
      "Removed the connection",
    );
    expect(undoText({ kind: "Removed", systems: 0, connections: 2 })).toBe(
      "Removed 2 connections",
    );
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

  test("a founding signature set back to unknown names it", () => {
    expect(undoText({ kind: "SetUnknown", sig_id: "ABC-123" })).toBe(
      "Set ABC-123 back to unknown",
    );
  });

  test("an Unpin that took the system off the view names it", () => {
    expect(undoText({ kind: "Unpinned", system: "Jita" })).toBe("Unpinned Jita");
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

describe("holdTimer", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  test("the toast shows for about 15 s", () => {
    expect(UNDO_MS).toBe(15_000);
    const expired = vi.fn();
    holdTimer(UNDO_MS, expired);
    vi.advanceTimersByTime(14_999);
    expect(expired).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(expired).toHaveBeenCalledOnce();
  });

  test("it stays while held, then runs out what was left", () => {
    const expired = vi.fn();
    const timer = holdTimer(UNDO_MS, expired);
    vi.advanceTimersByTime(10_000);
    timer.hold("pointer");
    vi.advanceTimersByTime(60_000);
    expect(expired).not.toHaveBeenCalled();
    timer.release("pointer");
    vi.advanceTimersByTime(4_999);
    expect(expired).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(expired).toHaveBeenCalledOnce();
  });

  test("it stays until both the pointer and focus have left", () => {
    const expired = vi.fn();
    const timer = holdTimer(UNDO_MS, expired);
    timer.hold("pointer");
    timer.hold("focus");
    timer.release("pointer");
    vi.advanceTimersByTime(60_000);
    expect(expired).not.toHaveBeenCalled();
    timer.release("focus");
    vi.advanceTimersByTime(UNDO_MS);
    expect(expired).toHaveBeenCalledOnce();
  });

  test("holding twice for the same reason needs one release", () => {
    const expired = vi.fn();
    const timer = holdTimer(UNDO_MS, expired);
    timer.hold("focus");
    timer.hold("focus");
    timer.release("focus");
    vi.advanceTimersByTime(UNDO_MS);
    expect(expired).toHaveBeenCalledOnce();
  });

  test("a stopped timer never runs out", () => {
    const expired = vi.fn();
    const timer = holdTimer(UNDO_MS, expired);
    timer.stop();
    timer.release("pointer");
    vi.advanceTimersByTime(60_000);
    expect(expired).not.toHaveBeenCalled();
  });
});
