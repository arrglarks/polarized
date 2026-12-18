import { describe, expect, test } from "vitest";
import { isSubmitChord } from "./keys";

const key = (key: string, mods: { metaKey?: boolean; ctrlKey?: boolean; shiftKey?: boolean; altKey?: boolean; isComposing?: boolean } = {}) => ({
  key,
  metaKey: false,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  isComposing: false,
  ...mods,
});

describe("isSubmitChord", () => {
  test("Cmd+Enter and Ctrl+Enter submit a multi-line field", () => {
    expect(isSubmitChord(key("Enter", { metaKey: true }))).toBe(true);
    expect(isSubmitChord(key("Enter", { ctrlKey: true }))).toBe(true);
  });

  test("Enter alone adds a line", () => {
    expect(isSubmitChord(key("Enter"))).toBe(false);
    expect(isSubmitChord(key("Enter", { shiftKey: true }))).toBe(false);
  });

  test("other keys with Cmd or Ctrl don't submit", () => {
    expect(isSubmitChord(key("v", { metaKey: true }))).toBe(false);
  });

  test("Enter that ends an input method's composition doesn't submit", () => {
    expect(isSubmitChord(key("Enter", { metaKey: true, isComposing: true }))).toBe(false);
  });
});
