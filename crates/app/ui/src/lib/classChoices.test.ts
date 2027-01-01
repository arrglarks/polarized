import { expect, test } from "vitest";
import { classChoices } from "./classChoices";

// As Rust sends them (`MapView.classes`).
const CLASSES = ["HS", "LS", "NS", "Pochven", "Thera", "C1", "C2", "C3", "C4", "C5", "C6"].concat(
  ["C13", "C14", "C15", "C16", "C17", "C18"],
);

test("C1 to C6 and high, low and null-sec are always in reach, in that order", () => {
  expect(classChoices(CLASSES).common).toEqual(["C1", "C2", "C3", "C4", "C5", "C6", "HS", "LS", "NS"]);
});

test("every other class is offered too, in the view's order", () => {
  expect(classChoices(CLASSES).other).toEqual(["Pochven", "Thera", "C13", "C14", "C15", "C16", "C17", "C18"]);
});

test("a class the view doesn't offer isn't there", () => {
  expect(classChoices(["NS", "C2", "C13"])).toEqual({ common: ["C2", "NS"], other: ["C13"] });
});
