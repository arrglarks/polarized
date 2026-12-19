import type { MapView } from "./bindings";

/**
 * The selected system of one map. It lives in Rust: the paste target, which
 * follows your character's jumps. One you pick shows at once, and holds
 * until a view that includes it arrives. An edit made just before the pick
 * pushes a view of its own, which can still have the older selection (#371).
 */
export class Selection {
  readonly #view: () => Pick<MapView, "selected" | "picks">;
  /** The latest pick, until Rust answers. */
  #asked = $state.raw<{ system: number | null } | null>(null);
  /** The latest pick Rust took, and the count of picks with it. */
  #taken = $state.raw<{ system: number | null; picks: number } | null>(null);

  /** `view` returns the map's latest view. */
  constructor(view: () => Pick<MapView, "selected" | "picks">) {
    this.#view = view;
  }

  /** The selected system, or `null` for none. */
  get current(): number | null {
    if (this.#asked) return this.#asked.system;
    const view = this.#view();
    if (this.#taken && view.picks < this.#taken.picks) return this.#taken.system;
    return view.selected;
  }

  /** Selects `system`, or none. `command` tells Rust, and returns the count
   * of picks with this one. If it fails, the selection goes back to the one
   * Rust holds, and the error is thrown. */
  async pick(system: number | null, command: () => Promise<number>): Promise<void> {
    const asked = { system };
    this.#asked = asked;
    try {
      const picks = await command();
      // Answers can arrive out of order: Rust holds the highest count.
      if (!this.#taken || picks > this.#taken.picks) this.#taken = { system, picks };
    } finally {
      if (this.#asked === asked) this.#asked = null;
    }
  }
}
