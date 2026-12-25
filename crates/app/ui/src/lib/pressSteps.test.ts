import { describe, expect, test, vi } from "vitest";
import { pressSteps } from "./pressSteps";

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
