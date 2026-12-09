/**
 * The undo toast after a cascade removal (#84 §7). Rust keeps what to undo
 * and decides whether the token still works; this only says what went and
 * times the toast.
 */
import { plural } from "./removal";

/** How long the undo toast shows, not counting time under the pointer. */
export const UNDO_MS = 15_000;

/** "Removed 5 systems and 6 connections", or "Removed the connection". */
export function removedText(n: { systems: number; connections: number }): string {
  if (n.systems === 0 && n.connections === 1) return "Removed the connection";
  return `Removed ${plural(n.systems, "system")} and ${plural(n.connections, "connection")}`;
}

export type HoldTimer = {
  /** Pauses the countdown (the pointer is over the toast). */
  hold(): void;
  /** Resumes it with the time that was left. */
  release(): void;
  /** Cancels it for good. */
  stop(): void;
};

/** Calls `expired` after `ms`, not counting time spent held. */
export function holdTimer(ms: number, expired: () => void): HoldTimer {
  let left = ms;
  let startedAt = 0;
  let handle: ReturnType<typeof setTimeout> | null = null;
  let stopped = false;

  const run = () => {
    if (stopped || handle !== null) return;
    startedAt = Date.now();
    handle = setTimeout(() => {
      handle = null;
      stopped = true;
      expired();
    }, left);
  };
  const pause = () => {
    if (handle === null) return;
    clearTimeout(handle);
    handle = null;
    left -= Date.now() - startedAt;
  };

  run();
  return {
    hold: pause,
    release: run,
    stop() {
      pause();
      stopped = true;
    },
  };
}
