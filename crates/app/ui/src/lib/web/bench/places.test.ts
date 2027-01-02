import { expect, test } from "vitest";
import { SLOW } from "./maps";
import { places } from "./places";

const saved = import.meta.glob("./places/*.txt", { query: "?raw", import: "default", eager: true }) as Record<string, string>;

test("the web puts every card of the test maps where it was saved", { timeout: SLOW }, () => {
  const { files, crossings, moved, covered, coveredSignatures } = places();
  expect(files.size).toBe(8);
  expect(Object.keys(saved).sort()).toEqual([...files.keys()].map((name) => `./places/${name}.txt`).sort());
  for (const [name, text] of files) {
    expect(text, name).toBe(saved[`./places/${name}.txt`]);
  }
  // R6, with lines as drawn.
  expect(crossings).toBeLessThanOrEqual(0.5);
  expect(moved).toBeLessThanOrEqual(0.05);
  // D22, with the widths made up in `labels.ts`.
  expect(covered).toBeLessThanOrEqual(0.25);
  // #806, with the signatures made up there.
  expect(coveredSignatures).toBeLessThanOrEqual(0.05);
});
