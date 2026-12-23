import { expect, test } from "vitest";
import {
  clampWidth,
  DEFAULT_WIDTH,
  loadWidth,
  MIN_CANVAS,
  MIN_WIDTH,
  saveWidth,
  widenBy,
  widthTo,
} from "./panelWidth";
import type { UiStorage } from "./uiStorage";

function memory(): UiStorage {
  const items = new Map<string, string>();
  return {
    getItem: (k) => items.get(k) ?? null,
    setItem: (k, v) => void items.set(k, v),
  };
}

test("the panel never gets narrower than its minimum", () => {
  expect(clampWidth(50, 1200)).toBe(MIN_WIDTH);
});

test("the panel always leaves the map canvas its room", () => {
  expect(clampWidth(5000, 1200)).toBe(1200 - MIN_CANVAS);
});

test("in a tiny window the minimum wins over the canvas's room", () => {
  expect(clampWidth(400, 300)).toBe(MIN_WIDTH);
});

test("a width in range is kept, rounded to whole px", () => {
  expect(clampWidth(412.6, 1200)).toBe(413);
});

test("the inner edge follows the pointer on either side", () => {
  const mapView = { left: 0, right: 1200 };
  expect(widthTo("right", 800, mapView)).toBe(400);
  expect(widthTo("left", 400, mapView)).toBe(400);
});

test("the arrow towards the map widens the panel, the other narrows it", () => {
  expect(widenBy("right", "ArrowLeft")).toBe(16);
  expect(widenBy("right", "ArrowRight")).toBe(-16);
  expect(widenBy("left", "ArrowRight")).toBe(16);
  expect(widenBy("left", "ArrowLeft")).toBe(-16);
  expect(widenBy("left", "ArrowUp")).toBe(0);
});

test("the width is remembered", () => {
  const storage = memory();
  expect(loadWidth(storage)).toBe(DEFAULT_WIDTH);
  saveWidth(500, storage);
  expect(loadWidth(storage)).toBe(500);
});

test("a junk or missing stored width falls back to the default", () => {
  const storage = memory();
  storage.setItem("polarized.panelWidth", "wide");
  expect(loadWidth(storage)).toBe(DEFAULT_WIDTH);
  expect(loadWidth(null)).toBe(DEFAULT_WIDTH);
});

test("storage that throws doesn't break resizing", () => {
  const broken: UiStorage = {
    getItem: () => {
      throw new Error("blocked");
    },
    setItem: () => {
      throw new Error("blocked");
    },
  };
  expect(loadWidth(broken)).toBe(DEFAULT_WIDTH);
  expect(() => saveWidth(400, broken)).not.toThrow();
});
