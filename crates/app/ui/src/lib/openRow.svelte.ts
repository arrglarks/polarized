// Which row of the System panel's Wormholes section is open, and every rule
// for changing it (spec #585 W14, W16 to W19; ADR 0016 rules 5, 16 and 21).
// SignaturePanel reports what happens, lists `rows`, draws the fields under
// the row in `slot`, and finds the elements focus goes to.
//
// What identifies a row's wormhole can change while it is the same wormhole:
// a signature is claimed for its connection, or another connection takes the
// connection's place. So the panel lists a row not by its key but in a slot,
// which the open row keeps as it follows its wormhole. Its fields and the
// focus in them then stay on the page.
//
// No `$effect` here, as in `OpenPanel`: effects don't run in the unit tests.
// SignaturePanel calls `rowsChanged` from one of its own.

import type { WormholeRow } from "./systemWormholes";

/** Where focus goes when a row closes. */
export type RowFocus =
  /** A row's button. */
  | { kind: "row"; slot: string }
  /** The section's heading. */
  | { kind: "heading" };

/** The section, as its open row needs it. */
export interface RowHost {
  /** The system's wormholes as last pushed, in order. */
  rows(): readonly WormholeRow[];
  /** Commits a field being edited in the row; whether nothing uncommitted is
   * left. */
  commit(slot: string): Promise<boolean>;
  /** Whether focus is in the row, or would be but for WebKit, which doesn't
   * focus a clicked button. */
  holdsFocus(slot: string): boolean;
  /** Focuses `to` once it is on the page. */
  moveFocus(to: RowFocus): void;
  /** Claims a signature for a connection's end in `system`; the ID of the
   * connection that replaces it, if one does. */
  claimSignature(connection: string, system: number, sigId: string | null): Promise<string | null>;
}

/** A connection whose signature is being claimed. On its founding side that
 * makes another connection take its place (ADR 0010). */
type Switching = {
  from: string;
  /** The one that takes its place, once Rust has answered with it. */
  to: string | null;
};

export class OpenRow {
  readonly #host: RowHost;
  #slot = $state<string | null>(null);
  /** The slots that aren't their row's own key, by that key. Two rows swap,
   * so no slot is ever used twice, even by a signature that has become
   * another section's. */
  #slots = $state.raw<ReadonlyMap<string, string>>(new Map());
  /** What the open row goes on with when a signature and a connection part. */
  #follows: "connection" | "signature" = "connection";
  #switching: Switching | null = null;
  /** The rows before the latest push, to tell what one was and a gone one's
   * neighbours. */
  #before: readonly WormholeRow[] = [];
  /** Those rows, shown until Rust's answer says where the open one went. */
  #held = $state.raw<readonly WormholeRow[] | null>(null);

  /** The rows to list. */
  readonly rows = $derived.by(() => this.#held ?? this.#host.rows());

  constructor(host: RowHost) {
    this.#host = host;
  }

  /** The slot of the row that is open, if one is: at most one. */
  get slot(): string | null {
    return this.#slot;
  }

  /** What to list the row `key` by, a wormhole's or any other signature's. */
  slotOf(key: string): string {
    return this.#slots.get(key) ?? key;
  }

  /** A press on a row's button: opens the row in place of the one open, or
   * closes it. */
  async press(slot: string): Promise<void> {
    await this.#change(this.#slot === slot ? null : slot);
  }

  /** Esc in the open row: closes it, with focus on its button. */
  async close(): Promise<void> {
    const slot = this.#slot;
    if (slot === null || !(await this.#change(null))) return;
    this.#host.moveFocus({ kind: "row", slot });
  }

  /** Claims `sigId`, or none, for the open connection's end in `system`. The
   * row stays with the connection, or the one that takes its place. */
  async claim(system: number, sigId: string | null): Promise<void> {
    const hole = this.#in(this.#slot, this.rows)?.hole;
    if (hole?.kind !== "connection") return;
    this.#follows = "connection";
    const asked: Switching = { from: hole.line.id, to: null };
    this.#switching = asked;
    let to: string | null = null;
    try {
      to = await this.#host.claimSignature(asked.from, system, sigId);
    } finally {
      // A later claim has its own.
      if (this.#switching === asked) {
        this.#switching = to === null ? null : { ...asked, to };
        this.rowsChanged();
      }
    }
  }

  /** Call as "Leads to" is changed in the open row: that says where its
   * signature leads, so the row stays with the signature. */
  leading(): void {
    this.#follows = "signature";
  }

  /**
   * Call before the page is updated for changed rows. The open row follows
   * its wormhole, and closes for good once that has left the section (W17):
   * focus in it then moves on. Either way a field being edited in it commits
   * if what the field is about is no longer the row's: its signature, which
   * may still be there under another kind, or a side of its wormhole (rule 5).
   */
  rowsChanged(): void {
    const rows = this.#host.rows();
    const switched = this.#switching;
    const replaced =
      switched && !rows.some((r) => isOf(r, switched.from))
        ? this.#before.find((r) => isOf(r, switched.from))
        : undefined;
    // The push and Rust's answer come in either order, and only the answer
    // says which connection took the old one's place.
    if (replaced && switched?.to === null) {
      this.#held ??= this.#before;
      return;
    }
    this.#held = null;

    const now = (row: WormholeRow) =>
      row === replaced ? rows.find((r) => isOf(r, switched?.to)) : this.#sameWormhole(row, rows);
    const open = this.#in(this.#slot, this.#before);
    if (replaced) this.#keepSlot(this.slotOf(replaced.key), now(replaced));
    if (open && this.#slot !== null) {
      const slot = this.#slot;
      const still = now(open);
      if (still?.sigId !== open.sigId || !keepsSides(open, still)) void this.#host.commit(slot);
      if (still) {
        this.#keepSlot(slot, still);
      } else {
        const moves = this.#host.holdsFocus(slot);
        this.#slot = null;
        if (moves) this.#host.moveFocus(this.#beside(open.key, rows));
      }
    }
    // Done with: an undo may bring the old connection back as itself.
    if (switched?.to && !rows.some((r) => isOf(r, switched.from))) this.#switching = null;
    this.#before = rows;
  }

  /** Where focus goes once the row in `slot` has gone: the next row, the
   * previous one, or the section's heading (rule 21). Ask while it is there. */
  after(slot: string): RowFocus {
    const row = this.#in(slot, this.#before);
    return row ? this.#beside(row.key, this.#host.rows()) : { kind: "heading" };
  }

  #beside(key: string, left: readonly WormholeRow[]): RowFocus {
    const before = this.#before.map((r) => r.key);
    const at = before.indexOf(key);
    const stays = (k: string) => k !== key && left.some((r) => r.key === k);
    const to = before.slice(at + 1).find(stays) ?? before.slice(0, at).filter(stays).at(-1);
    return to === undefined ? { kind: "heading" } : { kind: "row", slot: this.slotOf(to) };
  }

  /** The row in `slot`, of `rows`. */
  #in(slot: string | null, rows: readonly WormholeRow[]): WormholeRow | undefined {
    return rows.find((r) => this.slotOf(r.key) === slot);
  }

  /** The open row's wormhole in `rows`: by its connection or its signature,
   * whichever the row follows, or by the other once that has gone. */
  #sameWormhole(row: WormholeRow, rows: readonly WormholeRow[]): WormholeRow | undefined {
    const { hole, sigId } = row;
    const byConnection =
      hole.kind === "connection" ? rows.find((r) => isOf(r, hole.line.id)) : undefined;
    const bySignature = sigId === null ? undefined : rows.find((r) => r.sigId === sigId);
    return this.#follows === "connection"
      ? (byConnection ?? bySignature)
      : (bySignature ?? byConnection);
  }

  /** Lists `row` in `slot`, and what was there in the row's. */
  #keepSlot(slot: string, row: WormholeRow | undefined): void {
    if (!row) return;
    const was = this.slotOf(row.key);
    if (was === slot) return;
    const slots = new Map(this.#slots);
    const there = [...slots].find(([, s]) => s === slot)?.[0] ?? slot;
    this.#slots = slots.set(there, was).set(row.key, slot);
  }

  /** Opens the row in `next`, or none, once a field being edited in the open
   * row has committed (rule 5). Whether it did: a failed commit keeps the
   * row, with what you typed, unless the row has gone meanwhile. */
  async #change(next: string | null): Promise<boolean> {
    const open = this.#slot;
    if (open !== null && !(await this.#host.commit(open)) && this.#slot === open) return false;
    this.#slot = next !== null && this.#in(next, this.rows) ? next : null;
    this.#follows = "connection";
    return true;
  }
}

/** Whether `row` is of the connection with this ID. */
function isOf({ hole }: WormholeRow, connection: string | null | undefined): boolean {
  return hole.kind === "connection" && hole.line.id === connection;
}

/** Whether every side of its wormhole that `row` has fields for, `next` still
 * has. */
function keepsSides({ hole: was }: WormholeRow, { hole: is }: WormholeRow): boolean {
  if (was.kind === "connection") {
    return is.kind === "connection" && is.far.system === was.far.system;
  }
  return was.kind !== "unknown" || is.kind === "unknown" || is.kind === "connection";
}
