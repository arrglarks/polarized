import { expect, test } from "vitest";
import { MAP_NAME_MAX_BYTES, mapNameProblem } from "./mapName";

test("a map name is 1 to 64 UTF-8 bytes, counted in bytes not characters", () => {
  expect(MAP_NAME_MAX_BYTES).toBe(64);
  expect(mapNameProblem("Home chain")).toBeNull();
  expect(mapNameProblem("x".repeat(64))).toBeNull();
  expect(mapNameProblem("€".repeat(21))).toBeNull(); // 63 bytes
  expect(mapNameProblem("€".repeat(22))).toMatch(/66 bytes/); // 22 characters
  expect(mapNameProblem("")).toMatch(/empty/);
});
