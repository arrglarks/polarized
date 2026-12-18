import { describe, expect, test, vi } from "vitest";
import { MAP_NAME_MAX_BYTES, mapNameProblem, renameWith } from "./mapName";

test("a map name is 1 to 64 UTF-8 bytes, counted in bytes not characters", () => {
  expect(MAP_NAME_MAX_BYTES).toBe(64);
  expect(mapNameProblem("Home chain")).toBeNull();
  expect(mapNameProblem("x".repeat(64))).toBeNull();
  expect(mapNameProblem("€".repeat(21))).toBeNull(); // 63 bytes
  expect(mapNameProblem("€".repeat(22))).toMatch(/66 bytes/); // 22 characters
  expect(mapNameProblem("")).toMatch(/empty/);
});

describe("renameWith", () => {
  test("a name that fails the check is refused with why, and nothing is written", async () => {
    const write = vi.fn(() => Promise.resolve());
    await expect(renameWith(write)("   ")).rejects.toThrow("The name can't be empty.");
    await expect(renameWith(write)("€".repeat(22))).rejects.toThrow(/66 bytes/);
    expect(write).not.toHaveBeenCalled();
  });

  test("a good name is written without the spaces around it", async () => {
    const write = vi.fn(() => Promise.resolve());
    await renameWith(write)("  Home chain ");
    expect(write).toHaveBeenCalledWith("Home chain");
  });
});
