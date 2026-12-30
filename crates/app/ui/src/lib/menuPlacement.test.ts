import { expect, test } from "vitest";
import { clearOfBar, placeMenu } from "./menuPlacement";

const WINDOW = { width: 640, height: 480 };

test("a menu opens under its toggle, level with its left edge", () => {
  expect(placeMenu({ left: 100, bottom: 50 }, 300, WINDOW)).toEqual({
    left: 100,
    top: 54,
    maxHeight: 418,
  });
});

test("a menu that would run past the right edge moves left, to stay in the window", () => {
  // 640 wide less the 8px margin less the menu's 300.
  expect(placeMenu({ left: 500, bottom: 50 }, 300, WINDOW).left).toBe(332);
});

test("a menu as wide as the window keeps its left edge in view", () => {
  expect(placeMenu({ left: 200, bottom: 50 }, 700, WINDOW).left).toBe(8);
});

test("a toggle at the very edge still gives its menu a margin", () => {
  expect(placeMenu({ left: 0, bottom: 50 }, 300, WINDOW).left).toBe(8);
});

test("a menu ends above the bottom of the window, however low its toggle", () => {
  expect(placeMenu({ left: 100, bottom: 200 }, 300, WINDOW).maxHeight).toBe(268);
  expect(placeMenu({ left: 100, bottom: 600 }, 300, WINDOW).maxHeight).toBe(0);
});

test("a menu opens right under a toggle in the bar's last row, though another control is taller", () => {
  expect(clearOfBar({ top: 12, bottom: 43 }, 48)).toBe(43);
});

test("a menu whose toggle has a row below it opens under that row", () => {
  expect(clearOfBar({ top: 12, bottom: 56 }, 113)).toBe(113);
});
