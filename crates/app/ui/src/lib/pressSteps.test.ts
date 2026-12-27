import { describe, expect, test, vi } from "vitest";
import { pressesInOrder, pressSteps } from "./pressSteps";

/** Writes that finish, or are refused, when the test says so. */
function slowWrites() {
  const written: number[] = [];
  const answers: { resolve: () => void; reject: (e: unknown) => void }[] = [];
  const write = (value: number) => {
    written.push(value);
    return new Promise<void>((resolve, reject) => answers.push({ resolve, reject }));
  };
  return { written, answers, write };
}

describe("pressesInOrder", () => {
  const ORDER = "abc";
  const next = (letter: string) => ORDER[(ORDER.indexOf(letter) + 1) % ORDER.length];

  test("a press goes on from the ones before it, whose push is still to come", async () => {
    const write = vi.fn((_: string) => Promise.resolve());
    const presses = pressesInOrder(() => "a", write, vi.fn());
    await presses.press(next);
    await presses.press(next);
    expect(write.mock.calls).toEqual([["b"], ["c"]]);
  });

  test("a push on the way to what was pressed doesn't hold the next press back", async () => {
    let pushed = "a";
    const write = vi.fn((_: string) => Promise.resolve());
    const presses = pressesInOrder(() => pushed, write, vi.fn());
    await presses.press(next);
    await presses.press(next);
    pushed = "b";
    presses.pushCame();
    await presses.press(next);
    expect(write.mock.calls).toEqual([["b"], ["c"], ["a"]]);
  });

  test("once its push came, a press goes on from what was changed elsewhere", async () => {
    let pushed = "a";
    const write = vi.fn((_: string) => Promise.resolve());
    const presses = pressesInOrder(() => pushed, write, vi.fn());
    await presses.press(next);
    pushed = "b";
    presses.pushCame();
    pushed = "a";
    presses.pushCame();
    await presses.press(next);
    expect(write.mock.calls).toEqual([["b"], ["b"]]);
  });

  test("presses back to where they began wait for no push", async () => {
    let pushed = "a";
    const write = vi.fn((_: string) => Promise.resolve());
    const presses = pressesInOrder(() => pushed, write, vi.fn());
    await Promise.all([presses.press(next), presses.press(next), presses.press(next)]);
    expect(write.mock.calls).toEqual([["b"], ["a"]]);
    // Changed elsewhere.
    pushed = "c";
    presses.pushCame();
    await presses.press(next);
    expect(write.mock.calls.at(-1)).toEqual(["a"]);
  });
});

describe("pressSteps", () => {
  test("a press writes one more or less than was pushed", async () => {
    const write = vi.fn(() => Promise.resolve());
    await pressSteps(() => 3, () => 10, write, vi.fn())(-1);
    expect(write).toHaveBeenCalledExactlyOnceWith(2);
  });

  test("presses made before Rust answers all count, one write at a time", async () => {
    const { written, answers, write } = slowWrites();
    const press = pressSteps(() => 3, () => 10, write, vi.fn());

    const done = press(-1);
    void press(-1);
    void press(-1);
    expect(written).toEqual([2]);
    answers[0].resolve();
    await vi.waitFor(() => expect(written).toEqual([2, 0]));
    answers[1].resolve();
    await done;
  });

  test("a press between the write and its push counts too", async () => {
    const write = vi.fn(() => Promise.resolve());
    const press = pressSteps(() => 3, () => 10, write, vi.fn());
    await press(1);
    await press(1);
    expect(write.mock.calls).toEqual([[4], [5]]);
  });

  test("it stops at 0 and at the most", async () => {
    const write = vi.fn(() => Promise.resolve());
    await pressSteps(() => 0, () => 10, write, vi.fn())(-1);
    await pressSteps(() => 10, () => 10, write, vi.fn())(1);
    expect(write).not.toHaveBeenCalled();
  });

  test("after a refusal, presses count from what was pushed again", async () => {
    const { written, answers, write } = slowWrites();
    const onError = vi.fn();
    const press = pressSteps(() => 3, () => 10, write, onError);

    const refused = press(1);
    void press(1);
    answers[0].reject("no");
    await refused;
    expect(onError).toHaveBeenCalledExactlyOnceWith("no");
    void press(1);
    expect(written).toEqual([4, 4]);
  });
});
