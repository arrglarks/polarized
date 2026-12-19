import { describe, expect, test } from "vitest";
import { Selection } from "./selection.svelte";

const JITA = 30000142;
const AMARR = 30002187;
const DODIXIE = 30002659;

/** A selection in a map whose latest view the test pushes, and a `select`
 * whose command the test answers. */
function setUp(selected: number | null) {
  let view = { selected, picks: 0 };
  const selection = new Selection(() => view);
  return {
    selection,
    push: (selected: number | null, picks: number) => (view = { selected, picks }),
    select(system: number | null) {
      let accept!: (picks: number) => void;
      let refuse!: (reason: unknown) => void;
      const command = new Promise<number>((resolve, reject) => {
        accept = resolve;
        refuse = reject;
      });
      const done = selection.pick(system, () => command);
      return {
        accept: (picks: number) => (accept(picks), done),
        refuse: (reason: unknown) => (refuse(reason), done),
      };
    },
  };
}

describe("Selection", () => {
  test("a pick shows at once, and an older view doesn't undo it", async () => {
    const { selection, push, select } = setUp(JITA);
    const amarr = select(AMARR);
    expect(selection.current).toBe(AMARR);

    push(JITA, 0);
    expect(selection.current).toBe(AMARR);

    // The older view can also come after Rust's answer.
    await amarr.accept(1);
    push(JITA, 0);
    expect(selection.current).toBe(AMARR);
    push(AMARR, 1);
    expect(selection.current).toBe(AMARR);
  });

  test("an older view doesn't bring back a closed panel's system", async () => {
    const { selection, push, select } = setUp(JITA);
    await select(null).accept(1);
    push(JITA, 0);
    expect(selection.current).toBe(null);
  });

  test("a selection made by Rust shows", () => {
    const { selection, push } = setUp(JITA);
    push(AMARR, 0);
    expect(selection.current).toBe(AMARR);
  });

  test("a jump right after a pick shows, even back to the system before it", async () => {
    const { selection, push, select } = setUp(JITA);
    const amarr = select(AMARR);
    push(JITA, 1);
    await amarr.accept(1);
    expect(selection.current).toBe(JITA);
  });

  test("a view with only the first of two picks doesn't undo the second", async () => {
    const { selection, push, select } = setUp(JITA);
    const amarr = select(AMARR);
    const dodixie = select(DODIXIE);
    await amarr.accept(1);
    push(AMARR, 1);
    expect(selection.current).toBe(DODIXIE);
    await dodixie.accept(2);
    expect(selection.current).toBe(DODIXIE);
  });

  test("a refused pick goes back to what Rust holds", async () => {
    const { selection, push, select } = setUp(JITA);
    const amarr = select(AMARR);
    push(DODIXIE, 0);
    const refusal = new Error("not on the map");
    await expect(amarr.refuse(refusal)).rejects.toBe(refusal);
    expect(selection.current).toBe(DODIXIE);
  });

  test("a refused pick goes back to an accepted one no view has yet", async () => {
    const { selection, select } = setUp(JITA);
    await select(AMARR).accept(1);
    await expect(select(DODIXIE).refuse("no")).rejects.toBe("no");
    expect(selection.current).toBe(AMARR);
  });

  test("a refusal of an earlier pick leaves the later one", async () => {
    const { selection, select } = setUp(JITA);
    const amarr = select(AMARR);
    select(DODIXIE);
    await expect(amarr.refuse("no")).rejects.toBe("no");
    expect(selection.current).toBe(DODIXIE);
  });
});
