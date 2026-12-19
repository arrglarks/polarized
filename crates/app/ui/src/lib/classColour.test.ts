import { expect, test } from "vitest";
import { classColour } from "./classColour";

test("a class names its own colour, falling back to the unknown one", () => {
  expect(classColour("HS")).toBe("var(--class-hs, var(--class-unknown))");
  expect(classColour("Pochven")).toBe("var(--class-pochven, var(--class-unknown))");
  expect(classColour("C13")).toBe("var(--class-c13, var(--class-unknown))");
});

test("no class gets the unknown colour", () => {
  expect(classColour(null)).toBe("var(--class-unknown)");
});
