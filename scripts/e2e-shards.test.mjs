import assert from "node:assert/strict";
import { test } from "node:test";
import { durationsIn, longestFirst, medians, split } from "./e2e-shards.mjs";

test("the parts take about as long as each other", () => {
  const durations = { a: 50, b: 30, c: 20, d: 10, e: 10 };
  assert.deepEqual(split(["a", "b", "c", "d", "e"], durations, 2), [["a", "d"], ["b", "c", "e"]]);
});

test("every file is in one part, also with fewer files than parts", () => {
  const files = ["c", "a", "b"];
  assert.deepEqual(split(files, {}, 2).flat().sort(), ["a", "b", "c"]);
  assert.deepEqual(split(files, {}, 4), [["a"], ["b"], ["c"], []]);
});

test("the split doesn't depend on the files' order", () => {
  const durations = { a: 5, b: 5, c: 5, d: 1 };
  assert.deepEqual(split(["d", "b", "a", "c"], durations, 3), split(["a", "b", "c", "d"], durations, 3));
});

test("a file without a duration counts as an average one", () => {
  assert.deepEqual(split(["long", "new", "short"], { long: 30, short: 10 }, 2), [["long"], ["new", "short"]]);
});

test("the longest files come first, and a file without a duration counts as an average one", () => {
  const durations = { short: 10, long: 30, b: 10 };
  assert.deepEqual(longestFirst(["b", "short", "new", "long"], durations), ["long", "new", "b", "short"]);
});

test("part 1 gets less when it has something else to do first", () => {
  assert.deepEqual(split(["a", "b", "c"], { a: 10, b: 10, c: 10 }, 2, 15), [["c"], ["a", "b"]]);
});

test("reads the files' durations from a log", () => {
  const log = [
    "2026-12-25T12:50:01.1Z ✔ a map is created (120.5ms)",
    "2026-12-25T12:50:01.1Z E2E_FILE maps.test.js 1250ms",
    "2026-12-25T12:50:01.1Z E2E_FILE leave-map.test.js 900ms\r",
  ].join("\n");
  assert.deepEqual(durationsIn(log), { "maps.test.js": 1.25, "leave-map.test.js": 0.9 });
});

test("takes the median of the runs a file was in", () => {
  assert.deepEqual(medians([{ b: 1.04, a: 2 }, { a: 9 }, { a: 3 }]), { a: 3, b: 1 });
});
