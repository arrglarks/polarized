// Which row of the System panel's Wormholes section is open, and every rule
// for changing it (spec #585 W14, W16 to W19; ADR 0016 rules 5, 16 and 21).
// SignaturePanel reports what happens, draws the fields under the row `key`
// names, and finds the elements focus goes to.
//
// No `$effect` here, as in `OpenPanel`: effects don't run in the unit tests.
// SignaturePanel calls `rowsChanged` from one of its own.

/** Where focus goes when a row closes. */
export type RowFocus =
  /** A row's button. */
  | { kind: "row"; key: string }
  /** The section's heading. */
  | { kind: "heading" };

/** The section, as its open row needs it. */
export interface RowHost {
  /** The rows' keys as last pushed, in order. */
  keys(): readonly string[];
  /** Commits a field being edited in the row; whether nothing uncommitted is
   * left. */
  commit(key: string): Promise<boolean>;
  /** Whether focus is in the row, or would be but for WebKit, which doesn't
   * focus a clicked button. */
  holdsFocus(key: string): boolean;
  /** Focuses `to` once it is on the page. */
  moveFocus(to: RowFocus): void;
}

export class OpenRow {
  readonly #host: RowHost;
  #key = $state<string | null>(null);
  /** The rows before the latest push, to tell a gone one's neighbours. */
  #before: readonly string[] = [];

  constructor(host: RowHost) {
    this.#host = host;
  }

  /** The key of the row that is open, if one is: at most one. */
  get key(): string | null {
    return this.#key;
  }

  /** A press on a row's button: opens the row in place of the one open, or
   * closes it. */
  async press(key: string): Promise<void> {
    await this.#change(this.#key === key ? null : key);
  }

  /** Esc in the open row: closes it, with focus on its button. */
  async close(): Promise<void> {
    const key = this.#key;
    if (key === null || !(await this.#change(null))) return;
    this.#host.moveFocus({ kind: "row", key });
  }

  /**
   * Call before the page is updated for changed rows. The open row closes
   * for good once its wormhole has left the section: a field being edited in
   * it commits, as its signature may still be there under another kind
   * (rule 5), and focus in it moves on (W17).
   */
  rowsChanged(): void {
    const key = this.#key;
    const keys = this.#host.keys();
    if (key !== null && !keys.includes(key)) {
      const moves = this.#host.holdsFocus(key);
      const to = this.#after(key, keys);
      void this.#host.commit(key);
      this.#key = null;
      if (moves) this.#host.moveFocus(to);
    }
    this.#before = keys;
  }

  /** Where focus goes once the row `key` has gone: the next row, the
   * previous one, or the section's heading (rule 21). Ask while it is there. */
  after(key: string): RowFocus {
    return this.#after(key, this.#host.keys());
  }

  #after(key: string, left: readonly string[]): RowFocus {
    const at = this.#before.indexOf(key);
    const stays = (k: string) => k !== key && left.includes(k);
    const next = this.#before.slice(at + 1).find(stays);
    const to = next ?? this.#before.slice(0, Math.max(at, 0)).filter(stays).at(-1);
    return to === undefined ? { kind: "heading" } : { kind: "row", key: to };
  }

  /** Opens `next`, or none, once a field being edited in the open row has
   * committed (rule 5). Whether it did: a failed commit keeps the row, with
   * what you typed, unless the row has gone meanwhile. */
  async #change(next: string | null): Promise<boolean> {
    const open = this.#key;
    if (open !== null && !(await this.#host.commit(open)) && this.#key === open) return false;
    this.#key = next !== null && this.#host.keys().includes(next) ? next : null;
    return true;
  }
}
