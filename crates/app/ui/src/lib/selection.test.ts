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

  // A paste right after a click goes where the click says, which Rust must
  // know by then.
  test("it is settled once Rust has answered every pick, refused or not", async () => {
    const { selection, select } = setUp(JITA);
    await selection.settled();

    const amarr = select(AMARR);
    const dodixie = select(DODIXIE);
    let settled = false;
    const waiting = selection.settled().then(() => (settled = true));
    await amarr.accept(1);
    await new Promise((resolve) => setTimeout(resolve));
    expect(settled).toBe(false);
    await expect(dodixie.refuse("no")).rejects.toBe("no");
    await waiting;
  });

  // #373: Rust runs commands at the same time, and one can overtake another.
  test("quick picks reach Rust in order, also after a refused one", async () => {
    const { selection } = setUp(JITA);
    let held: number | null = JITA;
    let picks = 0;
    /** Rust selecting `system` once `checked`, as it does after checking
     * that the system is on the map. */
    const rust = (system: number | null, checked: Promise<void>) => async () => {
      await checked;
      held = system;
      return ++picks;
    };
    let check!: () => void;
    const slow = new Promise<void>((resolve) => (check = resolve));
    const atOnce = Promise.resolve();

    const amarr = selection.pick(AMARR, rust(AMARR, slow));
    const refused = selection.pick(DODIXIE, rust(DODIXIE, slow.then(() => Promise.reject("no"))));
    const closed = selection.pick(null, rust(null, atOnce));
    expect(selection.current).toBe(null);
    // Time for the last one to overtake the others.
    await new Promise((resolve) => setTimeout(resolve));
    check();

    await amarr;
    await expect(refused).rejects.toBe("no");
    await closed;
    expect(held).toBe(null);
    expect(selection.current).toBe(null);
  });
});
