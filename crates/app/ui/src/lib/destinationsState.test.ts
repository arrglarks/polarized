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

test("the box is open and unfolded at first", () => {
  const box = new DestinationsState(memory());
  expect([box.open, box.folded]).toEqual([true, false]);
});

test("open and folded are each kept on this installation", () => {
  const storage = memory();
  const kept = () => {
    const box = new DestinationsState(storage);
    return [box.open, box.folded];
  };
  const box = new DestinationsState(storage);
  box.toggleFolded();
  expect(kept()).toEqual([true, true]);
  box.toggle();
  expect(kept()).toEqual([false, true]);
  box.toggleFolded();
  expect(kept()).toEqual([false, false]);
  box.toggle();
  expect(kept()).toEqual([true, false]);
});

test("junk in the storage gives an open, unfolded box", () => {
  const box = new DestinationsState({ getItem: () => "maybe", setItem: () => {} });
  expect([box.open, box.folded]).toEqual([true, false]);
});

test("without a working storage the box still opens and folds", () => {
  const blocked = () => {
    throw new Error("blocked");
  };
  for (const storage of [null, { getItem: blocked, setItem: blocked }]) {
    const box = new DestinationsState(storage);
    expect([box.open, box.folded]).toEqual([true, false]);
    box.toggle();
    box.toggleFolded();
    expect([box.open, box.folded]).toEqual([false, true]);
  }
});
