import { describe, expect, test } from "vitest";
import { closesPanel, commitAll, shownSystem } from "./sidePanel";

/** A key press as the panel reads it. */
function key(name: string, more: Partial<KeyboardEvent> = {}) {
  return {
    key: name,
    defaultPrevented: false,
    isComposing: false,
    altKey: false,
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    ...more,
  };
}

describe("closesPanel", () => {
  test("Esc inside the panel closes it", () => {
    expect(closesPanel(key("Escape"))).toBe(true);
  });

  test("an Esc an inner layer handled doesn't", () => {
    expect(closesPanel(key("Escape", { defaultPrevented: true }))).toBe(false);
  });

  test("other keys, Esc with a modifier and Esc while composing text don't", () => {
    expect(closesPanel(key("Enter"))).toBe(false);
    expect(closesPanel(key("Escape", { shiftKey: true }))).toBe(false);
    expect(closesPanel(key("Escape", { isComposing: true }))).toBe(false);
  });
});

describe("shownSystem", () => {
  const present = [1, 2];

  test("the panel shows the selected system", () => {
    expect(shownSystem({ shown: 1, selected: 2, editing: false, present })).toBe(2);
    expect(shownSystem({ shown: 1, selected: null, editing: false, present })).toBe(null);
  });

  test("while a field is being edited, a jump leaves the panel where it is", () => {
    expect(shownSystem({ shown: 1, selected: 2, editing: true, present })).toBe(1);
  });

  test("a panel whose system has left the view holds nothing", () => {
    expect(shownSystem({ shown: 3, selected: 2, editing: true, present })).toBe(2);
  });
});

describe("commitAll", () => {
  const field = (left: boolean) => ({ commit: () => Promise.resolve(left) });

  test("commits every field, and says whether all hold nothing uncommitted", async () => {
    expect(await commitAll([field(true), field(true)])).toBe(true);
    expect(await commitAll([field(true), field(false)])).toBe(false);
  });

  test("fields not drawn are skipped", async () => {
    expect(await commitAll([undefined, field(true)])).toBe(true);
    expect(await commitAll([])).toBe(true);
  });
});
