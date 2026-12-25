/**
 * − and + for a number that Rust keeps and only they change. Each press
 * counts on from the one before, also while Rust is still saving that one:
 * counted from the last push, presses quicker than the disk would be lost.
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
  /** What the presses so far come to; null before the first, and after a
   * refusal. */
  let wanted: number | null = null;
  let writing = false;

  return async (by) => {
    const next = (wanted ?? pushed()) + by;
    if (next < 0 || next > max()) return;
    wanted = next;
    // The write under way goes on with it, so that they stay in order.
    if (writing) return;
    writing = true;
    try {
      let written: number | null = null;
      while (written !== wanted) {
        written = wanted;
        await write(written);
      }
    } catch (e) {
      wanted = null;
      onError(e);
    } finally {
      writing = false;
    }
  };
}
