import { expect, test } from "vitest";
import { SortOrder } from "./sortOrder.svelte";
import type { UiStorage } from "./uiStorage";

function memory(): UiStorage {
  const items = new Map<string, string>();
  return {
    getItem: (k) => items.get(k) ?? null,
    setItem: (k, v) => void items.set(k, v),
  };
}

const INITIAL = { column: "kind", descending: true };

test("at first it is by kind, descending", () => {
  expect(new SortOrder("a", memory()).current).toEqual(INITIAL);
});

test("pressing a column sorts by it, ascending, and pressing it again turns it round", () => {
  const order = new SortOrder("a", memory());
  order.press("id");
  expect(order.current).toEqual({ column: "id", descending: false });
  order.press("id");
  expect(order.current).toEqual({ column: "id", descending: true });
  order.press("id");
  expect(order.current).toEqual({ column: "id", descending: false });
  order.press("name");
  expect(order.current).toEqual({ column: "name", descending: false });
});

test("the first order turns round too", () => {
  const order = new SortOrder("a", memory());
  order.press("kind");
  expect(order.current).toEqual({ column: "kind", descending: false });
});

test("it is remembered, each under its own key", () => {
  const storage = memory();
  const order = new SortOrder("a", storage);
  order.press("name");
  expect(new SortOrder("a", storage).current).toEqual({ column: "name", descending: false });
  order.press("name");
  expect(new SortOrder("a", storage).current).toEqual({ column: "name", descending: true });
  expect(new SortOrder("b", storage).current).toEqual(INITIAL);
});

test("junk in the storage gives the first order", () => {
  for (const junk of ["", "kind", "size ascending", "id sideways"]) {
    expect(new SortOrder("a", { getItem: () => junk, setItem: () => {} }).current).toEqual(INITIAL);
  }
});

test("without a working storage it still sorts", () => {
  const broken: UiStorage = {
    getItem: () => {
      throw new Error("blocked");
    },
    setItem: () => {
      throw new Error("blocked");
    },
  };
  for (const storage of [null, broken]) {
    const order = new SortOrder("a", storage);
    order.press("id");
    expect(order.current).toEqual({ column: "id", descending: false });
  }
});
