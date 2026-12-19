import { expect, test } from "vitest";
import { menuMove } from "./menuKeys";

test("the arrows step through the items and wrap at the ends", () => {
  expect(menuMove({ key: "ArrowDown" }, 0, 3)).toBe(1);
  expect(menuMove({ key: "ArrowDown" }, 2, 3)).toBe(0);
  expect(menuMove({ key: "ArrowUp" }, 1, 3)).toBe(0);
  expect(menuMove({ key: "ArrowUp" }, 0, 3)).toBe(2);
});

test("Home and End go to the first and last item", () => {
  expect(menuMove({ key: "Home" }, 1, 3)).toBe(0);
  expect(menuMove({ key: "End" }, 1, 3)).toBe(2);
});

test("other keys, and arrows with a modifier, move nothing", () => {
  for (const key of ["Enter", " ", "Escape", "Tab", "a"]) {
    expect(menuMove({ key }, 1, 3)).toBeNull();
  }
  expect(menuMove({ key: "ArrowDown", metaKey: true }, 1, 3)).toBeNull();
});
