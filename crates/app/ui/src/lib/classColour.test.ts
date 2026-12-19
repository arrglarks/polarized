import { expect, test } from "vitest";
import { classColour } from "./classColour";

test("each known-space class has its own colour", () => {
  expect(classColour("HS")).toBe("var(--class-hs)");
  expect(classColour("LS")).toBe("var(--class-ls)");
  expect(classColour("NS")).toBe("var(--class-ns)");
  expect(classColour("Pochven")).toBe("var(--class-pochven)");
});

test("each J-space class has its own colour", () => {
  expect(classColour("Thera")).toBe("var(--class-thera)");
  expect(classColour("C1")).toBe("var(--class-c1)");
  expect(classColour("C6")).toBe("var(--class-c6)");
  expect(classColour("C13")).toBe("var(--class-c13)");
  expect(classColour("C14")).toBe("var(--class-c14)");
  expect(classColour("C18")).toBe("var(--class-c18)");
});

test("no class, or one the palette doesn't know, gets the unknown colour", () => {
  expect(classColour(null)).toBe("var(--class-unknown)");
  expect(classColour("C7")).toBe("var(--class-unknown)");
  expect(classColour("C19")).toBe("var(--class-unknown)");
  expect(classColour("Jove")).toBe("var(--class-unknown)");
});
