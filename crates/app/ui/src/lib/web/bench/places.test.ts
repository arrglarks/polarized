import { expect, test } from "vitest";
import { SLOW } from "./maps";
import { places } from "./places";

const saved = import.meta.glob("./places/*.txt", { query: "?raw", import: "default", eager: true }) as Record<string, string>;

test("the web puts every card of the test maps where it was saved", { timeout: SLOW }, () => {
  const { files, moved } = places();
  expect(files.size).toBe(8);
  expect(Object.keys(saved).sort()).toEqual([...files.keys()].map((name) => `./places/${name}.txt`).sort());
  for (const [name, text] of files) {
    expect(text, name).toBe(saved[`./places/${name}.txt`]);
  }
  // R6. The other half of it, the crossings, is counted with lines as drawn (#698).
  expect(moved).toBeLessThanOrEqual(0.05);
});
