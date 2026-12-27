/**
 * Presses that each take a value Rust keeps on from the press before, also
 * while Rust is still saving that one: counted from the last push, presses
 * quicker than the disk would be lost. They are written one at a time, so
 * they stay in order.
 */
export function pressesInOrder<T>(
  /** The latest pushed value. */
  pushed: () => T,
  write: (value: T) => Promise<unknown>,
  /** Shows a refusal in the notices. */
  onError: (e: unknown) => void,
): {
  /** Takes the value on to what `next` makes of it; the same is no change. */
  press(next: (from: T) => T): Promise<void>;
  /** To be called after each push of a value that something else changes too:
   * once a push has what the presses come to, the next one counts from what
   * is pushed. */
  pushCame(): void;
} {
  /** What the presses so far come to; null before the first, after a refusal
   * and once it was pushed. */
  let wanted: { value: T } | null = null;
  let writing = false;

  function pushCame() {
    if (!writing && wanted?.value === pushed()) wanted = null;
  }

  async function press(next: (from: T) => T) {
    const from = wanted === null ? pushed() : wanted.value;
    const value = next(from);
    if (value === from) return;
    wanted = { value };
    // The write under way goes on with it.
    if (writing) return;
    writing = true;
    try {
      let written: T;
      do {
        written = wanted.value;
        await write(written);
      } while (written !== wanted.value);
    } catch (e) {
      wanted = null;
      onError(e);
    } finally {
      writing = false;
    }
    // Its push can have come before the write was over, or there is none.
    pushCame();
  }

  return { press, pushCame };
}

/**
 * − and + for a number that Rust keeps and only they change.
 */
export function pressSteps(
  /** The number's latest pushed value. */
  pushed: () => number,
  /** The most it can be; the least is 0. */
  max: () => number,
  write: (value: number) => Promise<unknown>,
  /** Shows a refusal in the notices. */
  onError: (e: unknown) => void,
): (by: 1 | -1) => Promise<void> {
  const { press } = pressesInOrder(pushed, write, onError);
  return (by) => press((from) => Math.min(Math.max(from + by, 0), max()));
}
