import { expect, test } from "vitest";
import { DestinationsState } from "./destinationsState.svelte";
import type { UiStorage } from "./uiStorage";

function memory(): UiStorage {
  const items = new Map<string, string>();
  return {
    getItem: (k) => items.get(k) ?? null,
    setItem: (k, v) => void items.set(k, v),
  };
}

test("the box is unfolded at first", () => {
  expect(new DestinationsState(memory()).folded).toBe(false);
});

test("folded is kept on this installation", () => {
  const storage = memory();
  const box = new DestinationsState(storage);
  box.toggleFolded();
  expect(new DestinationsState(storage).folded).toBe(true);
  box.toggleFolded();
  expect(new DestinationsState(storage).folded).toBe(false);
});

test("junk in the storage gives an unfolded box", () => {
  const box = new DestinationsState({ getItem: () => "maybe", setItem: () => {} });
  expect(box.folded).toBe(false);
});

test("without a working storage the box still folds", () => {
  const blocked = () => {
    throw new Error("blocked");
  };
  for (const storage of [null, { getItem: blocked, setItem: blocked }]) {
    const box = new DestinationsState(storage);
    expect(box.folded).toBe(false);
    box.toggleFolded();
    expect(box.folded).toBe(true);
  }
});
