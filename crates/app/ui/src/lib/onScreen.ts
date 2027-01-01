// Tells Rust what a map has on screen that keeps a chain on the view which
// nothing anchors: the open panel and the picked route (D8 and D9 of #745).
// Rust keeps what it heard last of each map while another map is active.
import type { MapId, OnScreen } from "./bindings";

export class OnScreenReport {
  readonly #tell: (mapId: MapId, onScreen: OnScreen) => Promise<unknown>;
  readonly #onError: (e: unknown) => void;
  /** What was last sent, or waits to be. `null` before the first. */
  #last: string | null = null;
  /** Settles once Rust has answered everything so far. */
  #answered: Promise<unknown> = Promise.resolve();

  constructor(
    tell: (mapId: MapId, onScreen: OnScreen) => Promise<unknown>,
    onError: (e: unknown) => void,
  ) {
    this.#tell = tell;
    this.#onError = onError;
  }

  /** `mapId` has `onScreen` now. Sent if that is new, once Rust has answered
   * what was sent before: it can finish commands sent together in any order,
   * and the last must win. */
  now(mapId: MapId, onScreen: OnScreen): void {
    const now = JSON.stringify([mapId, onScreen]);
    if (now === this.#last) return;
    this.#last = now;
    this.#answered = this.#answered.then(() => this.#tell(mapId, onScreen)).catch(this.#onError);
  }
}
