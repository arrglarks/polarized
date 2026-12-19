import { expect, test } from "vitest";
import { DEFAULT_TEXT_SIZE, loadTextSize, saveTextSize, stepTextSize } from "./textSize";
import type { UiStorage } from "./uiStorage";

function memory(saved?: string): UiStorage {
  const items = new Map<string, string>();
  if (saved !== undefined) items.set("polarized.textSize", saved);
  return {
    getItem: (k) => items.get(k) ?? null,
    setItem: (k, v) => void items.set(k, v),
  };
}

test("text starts at 100%", () => {
  expect(DEFAULT_TEXT_SIZE).toBe(100);
  expect(loadTextSize(memory())).toBe(100);
});

test("a step is 10%, and stops at 50% and 200%", () => {
  expect(stepTextSize(100, 1)).toBe(110);
  expect(stepTextSize(100, -1)).toBe(90);
  expect(stepTextSize(200, 1)).toBe(200);
  expect(stepTextSize(50, -1)).toBe(50);
});

test("the size is remembered", () => {
  const storage = memory();
  saveTextSize(150, storage);
  expect(loadTextSize(storage)).toBe(150);
});

test("an invalid saved size falls back to 100%", () => {
  for (const junk of ["big", "", "40", "210", "105", "-100", "NaN", "Infinity"]) {
    expect(loadTextSize(memory(junk)), junk).toBe(100);
  }
});

test("storage that is missing or throws doesn't break text size", () => {
  const broken: UiStorage = {
    getItem: () => {
      throw new Error("blocked");
    },
    setItem: () => {
      throw new Error("blocked");
    },
  };
  expect(loadTextSize(null)).toBe(100);
  expect(loadTextSize(broken)).toBe(100);
  expect(() => saveTextSize(120, broken)).not.toThrow();
  expect(() => saveTextSize(120, null)).not.toThrow();
});
