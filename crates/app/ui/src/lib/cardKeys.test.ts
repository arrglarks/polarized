import { describe, expect, test } from "vitest";
import { cardKey } from "./cardKeys";

/** A Svelte Flow node wrapper with `id`, as the key's target. */
function card(id: string) {
  return {
    classList: { contains: (name: string) => name === "svelte-flow__node" },
    getAttribute: (name: string) => (name === "data-id" ? id : null),
  };
}

/** Something inside a card, or elsewhere on the canvas. */
const other = {
  classList: { contains: () => false },
  getAttribute: () => null,
};

function key(
  key: string,
  target: unknown = card("30000142"),
  extra: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; defaultPrevented: boolean }> = {},
) {
  return {
    key,
    target,
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    defaultPrevented: false,
    ...extra,
  } as unknown as KeyboardEvent;
}

describe("a key on a focused card", () => {
  test("Enter does what a click does", () => {
    expect(cardKey(key("Enter"))).toEqual({ id: "30000142", action: "open" });
  });

  test("Space does what a click does", () => {
    expect(cardKey(key(" "))).toEqual({ id: "30000142", action: "open" });
  });

  test("Esc closes the card's panel", () => {
    expect(cardKey(key("Escape", card("group:30000142")))).toEqual({
      id: "group:30000142",
      action: "close",
    });
  });

  test("other keys are left alone", () => {
    expect(cardKey(key("a"))).toBeNull();
    expect(cardKey(key("ArrowLeft"))).toBeNull();
  });

  test("a key with a modifier is someone else's shortcut", () => {
    expect(cardKey(key("Enter", card("1"), { ctrlKey: true }))).toBeNull();
    expect(cardKey(key(" ", card("1"), { metaKey: true }))).toBeNull();
    expect(cardKey(key("Enter", card("1"), { altKey: true }))).toBeNull();
  });

  test("a key a nearer layer handled is skipped", () => {
    expect(cardKey(key("Escape", card("1"), { defaultPrevented: true }))).toBeNull();
  });
});

test("a key on anything but a card itself is left alone", () => {
  expect(cardKey(key("Enter", other))).toBeNull();
  expect(cardKey(key("Enter", null))).toBeNull();
});
