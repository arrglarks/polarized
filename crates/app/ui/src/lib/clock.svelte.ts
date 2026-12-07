/**
 * One local 1 s tick for every countdown on the map. Rust never pushes
 * just because time passes (ADR 0008); countdowns read `clock.now`.
 */
export const clock = $state({ now: Date.now() });

let users = 0;
let timer: ReturnType<typeof setInterval> | undefined;

/** Starts the tick if it isn't running; call the returned stop when done. */
export function useClock(): () => void {
  if (users++ === 0) {
    clock.now = Date.now();
    timer = setInterval(() => (clock.now = Date.now()), 1000);
  }
  return () => {
    if (--users === 0) clearInterval(timer);
  };
}
