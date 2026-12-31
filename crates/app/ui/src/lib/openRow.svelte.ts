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

import { ConnectionClaims, type Claim } from "./connectionClaims.svelte";
import type { ListedWormhole } from "./systemWormholes";

/** Where focus goes when a row closes. */
export type RowFocus =
  /** A row's button. */
  | { kind: "row"; slot: string }
  /** The section's heading. */
  | { kind: "heading" };

/** The section, as its open row needs it. */
export interface RowHost {
  /** The system's wormholes as last pushed, in order. */
  rows(): readonly ListedWormhole[];
  /** Commits a field being edited in the row; whether nothing uncommitted is
   * left. */
  commit(slot: string): Promise<boolean>;
  /** Whether focus is in the row, or would be but for WebKit, which doesn't
   * focus a clicked button. */
  holdsFocus(slot: string): boolean;
  /** Focuses `to` once it is on the page. */
  moveFocus(to: RowFocus): void;
}

export class OpenRow {
  readonly #host: RowHost;
  #slot = $state<string | null>(null);
  /** The slots that aren't their row's own key, by that key. Two rows swap,
   * so no slot is ever used twice, even by a signature that has become
   * another section's. */
  #slots = $state.raw<ReadonlyMap<string, string>>(new Map());
  /** What the open row goes on with when a signature and a connection part. */
  #follows: "connection" | "signature" = "connection";
  /** The claims last sent, until the rows show what came of them. */
  #claims: ConnectionClaims | null = null;
  /** The rows before the latest push, to tell what one was and a gone one's
   * neighbours. */
  #before: readonly ListedWormhole[] = [];
  /** Those rows, shown until Rust's answer says where the open one went. */
  #held = $state.raw<readonly ListedWormhole[] | null>(null);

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

  /** Opens the row in `slot`, or leaves it open, in place of any other.
   * Whether it is open now: not if there is no such row. */
  async open(slot: string): Promise<boolean> {
    if (this.#slot !== slot && this.#in(slot, this.rows)) await this.#change(slot);
    return this.#slot === slot;
  }

  /** Esc in the open row: closes it, with focus on its button. */
  async close(): Promise<void> {
    const slot = this.#slot;
    if (slot === null || !(await this.#change(null))) return;
    this.#host.moveFocus({ kind: "row", slot });
  }

  /** Sends `claim`: a signature claimed for either end of the open connection,
   * or un-claimed there. If another connection takes its place, the row stays
   * with that one. */
  async claim(claim: Claim): Promise<void> {
    const onMap = this.#in(this.#slot, this.rows)?.onMap;
    if (onMap?.kind !== "connection") return;
    this.#follows = "connection";
    if (!this.#claims?.has(onMap.line.id)) this.#claims = new ConnectionClaims(onMap.line.id);
    const claims = this.#claims;
    try {
      await claims.send(claim);
    } finally {
      // Another connection's, sent since, are the ones to follow.
      if (this.#claims === claims) this.rowsChanged();
    }
  }

  /** Call before "Leads to" is changed in the open row: that says where its
   * signature leads, so the row stays with the signature. */
  followSignature(): void {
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
    const claims = this.#claims;
    const present = rows.flatMap(({ onMap }) => (onMap.kind === "connection" ? [onMap.line.id] : []));
    const replaced = this.#before.find(
      ({ onMap }) =>
        onMap.kind === "connection" && claims?.has(onMap.line.id) && !present.includes(onMap.line.id),
    );
    const replacedBy = claims?.among(present);
    // The push and Rust's answer come in either order, and only the answer
    // says which connection took the old one's place.
    if (replaced && !replacedBy && claims?.waiting) {
      this.#held ??= this.#before;
      return;
    }
    this.#held = null;

    const now = (row: ListedWormhole) =>
      row === replaced ? rows.find((r) => isOf(r, replacedBy)) : this.#sameWormhole(row, rows);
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
    if (claims?.shownIn(present)) this.#claims = null;
    this.#before = rows;
  }

  /** Where focus goes once the row in `slot` has gone: the next row, the
   * previous one, or the section's heading (rule 21). Ask while it is there. */
  after(slot: string): RowFocus {
    const row = this.#in(slot, this.#before);
    return row ? this.#beside(row.key, this.#host.rows()) : { kind: "heading" };
  }

  #beside(key: string, left: readonly ListedWormhole[]): RowFocus {
    const before = this.#before.map((r) => r.key);
    const at = before.indexOf(key);
    const stays = (k: string) => k !== key && left.some((r) => r.key === k);
    const to = before.slice(at + 1).find(stays) ?? before.slice(0, at).filter(stays).at(-1);
    return to === undefined ? { kind: "heading" } : { kind: "row", slot: this.slotOf(to) };
  }

  /** The row in `slot`, of `rows`. */
  #in(slot: string | null, rows: readonly ListedWormhole[]): ListedWormhole | undefined {
    return rows.find((r) => this.slotOf(r.key) === slot);
  }

  /** The open row's wormhole in `rows`: by its connection or its signature,
   * whichever the row follows, or by the other once that has gone. */
  #sameWormhole(row: ListedWormhole, rows: readonly ListedWormhole[]): ListedWormhole | undefined {
    const { onMap, sigId } = row;
    const byConnection =
      onMap.kind === "connection" ? rows.find((r) => isOf(r, onMap.line.id)) : undefined;
    const bySignature = sigId === null ? undefined : rows.find((r) => r.sigId === sigId);
    return this.#follows === "connection"
      ? (byConnection ?? bySignature)
      : (bySignature ?? byConnection);
  }

  /** Lists `row` in `slot`, and what was there in the row's. */
  #keepSlot(slot: string, row: ListedWormhole | undefined): void {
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
function isOf({ onMap }: ListedWormhole, connection: string | null | undefined): boolean {
  return onMap.kind === "connection" && onMap.line.id === connection;
}

/** Whether every side of its wormhole that `row` has fields for, `next` still
 * has. */
function keepsSides({ onMap: was }: ListedWormhole, { onMap: is }: ListedWormhole): boolean {
  if (was.kind === "connection") {
    return is.kind === "connection" && is.far.system === was.far.system;
  }
  return was.kind !== "unknown" || is.kind === "unknown" || is.kind === "connection";
}
