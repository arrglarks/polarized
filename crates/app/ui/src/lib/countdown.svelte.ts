// The countdown of a popup that goes by itself (ADR 0016 rule 14): the undo
// toast and a paste's offer to remove signatures.

import { holdTimer, type HoldReason, type HoldTimer } from "./undo";

export class Countdown {
  readonly #holds = new Set<HoldReason>();
  #timer: HoldTimer | null = null;
  #held = $state(false);

  /** Whether anything holds it now, so its time left can show as paused. */
  get held(): boolean {
    return this.#held;
  }

  /** Counts down `ms` from the start, then calls `expired`. What holds it
   * already goes on holding it. */
  start(ms: number, expired: () => void) {
    this.stop();
    this.#timer = holdTimer(ms, expired);
    for (const reason of this.#holds) this.#timer.hold(reason);
  }

  /** Holds it for `reason`, or ends that hold. */
  hold(reason: HoldReason, on: boolean) {
    if (on) {
      this.#holds.add(reason);
      this.#timer?.hold(reason);
    } else {
      this.#holds.delete(reason);
      this.#timer?.release(reason);
    }
    this.#held = this.#holds.size > 0;
  }

  stop() {
    this.#timer?.stop();
    this.#timer = null;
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
}
