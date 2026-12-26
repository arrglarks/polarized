// The countdown of a popup that goes by itself (ADR 0016 rule 14): the undo
// toast and a paste's offer to remove signatures.

/** How long such a popup shows, not counting time it is held. */
export const POPUP_MS = 15_000;

/** Why a popup is held: the pointer is over it, focus is inside it, the
 * window doesn't have focus, or a follow-up question in it is open. */
export type HoldReason = "pointer" | "focus" | "window" | "question";

export class Countdown {
  readonly #holds = new Set<HoldReason>();
  #held = $state(false);
  /** What to call when it runs out, while it counts down or is held. */
  #expired: (() => void) | null = null;
  #left = 0;
  #startedAt = 0;
  #handle: ReturnType<typeof setTimeout> | null = null;

  /** Whether anything holds it now, so its time left can show as paused. */
  get held(): boolean {
    return this.#held;
  }

  /** Counts down `POPUP_MS` from the start, then calls `expired`, not
   * counting time spent held. What holds it already goes on holding it. */
  start(expired: () => void) {
    this.stop();
    this.#expired = expired;
    this.#left = POPUP_MS;
    this.#run();
  }

  /** Holds it for `reason`, or ends that hold; with no hold left it goes on
   * with the time that was left. */
  hold(reason: HoldReason, on: boolean) {
    if (on) {
      this.#holds.add(reason);
      this.#pause();
    } else {
      this.#holds.delete(reason);
      this.#run();
    }
    this.#held = this.#holds.size > 0;
  }

  /** Cancels it; `start` begins another. */
  stop() {
    this.#pause();
    this.#expired = null;
  }

  /** Attached to the popup: holds it while the pointer is over it or focus
   * is inside it. */
  readonly heldInside = (popup: HTMLElement) => {
    const listening = new AbortController();
    const on = <K extends keyof HTMLElementEventMap>(
      type: K,
      heard: (event: HTMLElementEventMap[K]) => void,
    ) => popup.addEventListener(type, heard, { signal: listening.signal });
    on("mouseenter", () => this.hold("pointer", true));
    on("mouseleave", () => this.hold("pointer", false));
    on("focusin", () => this.hold("focus", true));
    on("focusout", (e) => {
      if (!popup.contains(e.relatedTarget as Node | null)) this.hold("focus", false);
    });
    return () => {
      listening.abort();
      this.hold("pointer", false);
      this.hold("focus", false);
    };
  };

  #run() {
    if (this.#expired === null || this.#handle !== null || this.#holds.size > 0) return;
    this.#startedAt = Date.now();
    this.#handle = setTimeout(() => {
      const expired = this.#expired;
      this.#handle = null;
      this.#expired = null;
      expired?.();
    }, this.#left);
  }

  #pause() {
    if (this.#handle === null) return;
    clearTimeout(this.#handle);
    this.#handle = null;
    this.#left -= Date.now() - this.#startedAt;
  }
}
