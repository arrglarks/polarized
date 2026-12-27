// Which side panel is open, and every rule for changing it (ADR 0016 rules
// 5, 6, 17, 21 and 34). MapView reports what happens, draws the panel
// `showing` names, and finds the elements focus goes to.
//
// No `$effect` here: effects don't run in the unit tests. MapView calls
// `viewChanged` from one of its own.

import { untrack } from "svelte";
import type { ConnectionLine, MapId, MapView, SystemCard, UnknownSystem } from "./bindings";
import { unknownKey } from "./layout";
import { Selection } from "./selection.svelte";

/** What the open panel's state reads of the map's view. */
export type PanelView = Pick<
  MapView,
  "map_id" | "selected" | "picks" | "systems" | "connections" | "unknowns"
>;

/** The panel to draw. */
export type Showing =
  | { kind: "system"; card: SystemCard }
  | {
      kind: "connection";
      line: ConnectionLine;
      /** Another number for each panel opened. A panel that follows its
       * connection to the one replacing it stays the same panel, so it
       * keeps its focus. */
      opening: number;
    }
  | { kind: "unknown"; unknown: UnknownSystem };

/** Where focus is: in the side panel, on nothing or `body` (as a pointer
 * press on a button in WebKit leaves it), or somewhere else. */
export type FocusIn = "panel" | "nowhere" | "elsewhere";

/** Where focus goes when a panel closes or gives way to another. */
export type FocusTarget =
  /** A system's card; with `orCanvas`, the canvas if it has none. */
  | { kind: "system"; id: number; orCanvas?: true }
  /** An unknown system's ghost card. */
  | { kind: "unknown"; unknown: UnknownSystem }
  /** The heading of the System panel, or else the canvas. */
  | { kind: "heading" };

/** The map view, as its open panel needs it. */
export interface PanelHost {
  /** The map's latest view. */
  view(): PanelView;
  /** Commits a field being edited in the panel drawn now; whether nothing
   * uncommitted is left. */
  commit(): Promise<boolean>;
  /** Tells Rust to select a system; the count of picks with this one. */
  selectSystem(mapId: MapId, system: number | null): Promise<number>;
  /** Claims a signature for a connection's end; the ID of the connection
   * that replaces it, if one does. */
  claimSignature(
    mapId: MapId,
    connection: string,
    system: number,
    sigId: string | null,
  ): Promise<string | null>;
  focusIn(): FocusIn;
  /** Focuses `to` once it is on the page. */
  moveFocus(to: FocusTarget): void;
  onError(e: unknown): void;
}

/** A connection whose founding signature is being switched (#397): another
 * connection, with another ID, takes its place. */
type Switching = {
  /** The connection being switched. */
  from: string;
  /** The one that takes its place, once Rust has answered with it. */
  to: string | null;
  /** The old one, shown until the new one is in the view. */
  line: ConnectionLine;
};

/** The panel open over the System panel. */
type Over =
  | { kind: "connection"; id: string; opening: number }
  | { kind: "unknown"; key: string; system: number };

export class OpenPanel {
  readonly #host: PanelHost;
  /** The selected system. Only systems are selected in Rust, since only
   * they take pastes; what is open over their panel is local. */
  readonly #selection: Selection;
  #over = $state.raw<Over | null>(null);
  /** Kept apart from `#over`, so a panel closed and opened again meanwhile
   * still follows. */
  #switching = $state.raw<Switching | null>(null);
  #openings = 0;
  #editing = $state(false);
  /** While `#editing`, the system whose panel the edit holds, though a jump
   * may have moved the selection (rule 6). */
  #held = $state<number | null>(null);

  /** The system whose panel shows, or would with nothing over it. */
  readonly #system = $derived.by(() =>
    this.#editing && this.#held !== null ? this.#held : this.selected,
  );
  readonly #line = $derived.by(() => {
    const over = this.#over;
    if (over?.kind !== "connection") return null;
    const line = this.#host.view().connections.find((c) => c.id === over.id);
    if (line) return line;
    return this.#switching?.from === over.id ? this.#switching.line : null;
  });
  readonly #unknown = $derived.by(() => {
    const over = this.#over;
    if (over?.kind !== "unknown") return null;
    return this.#host.view().unknowns.find((u) => unknownKey(u) === over.key) ?? null;
  });

  /** The system whose panel shows, or lies under the one that does. */
  readonly card = $derived.by(
    () => this.#host.view().systems.find((s) => s.id === this.#system) ?? null,
  );

  /** The panel to draw, if any. */
  readonly showing = $derived.by((): Showing | null => {
    const over = this.#over;
    if (over?.kind === "connection" && this.#line) {
      return { kind: "connection", line: this.#line, opening: over.opening };
    }
    if (this.#unknown) return { kind: "unknown", unknown: this.#unknown };
    return this.card && { kind: "system", card: this.card };
  });

  constructor(host: PanelHost) {
    this.#host = host;
    this.#selection = new Selection(() => host.view());
  }

  /** The selected system, where a paste goes. While a field is edited it
   * can differ from the one whose panel shows. */
  get selected(): number | null {
    return this.#selection.current;
  }

  /** Resolves once Rust knows every selection made so far. */
  selectionSettled(): Promise<void> {
    return this.#selection.settled();
  }

  /** Whether a field in the System panel is being edited. */
  get editing(): boolean {
    return this.#editing;
  }

  set editing(editing: boolean) {
    // Set from the panel's effect, which shouldn't depend on this.
    untrack(() => {
      if (editing && !this.#editing) this.#held = this.#system;
      this.#editing = editing;
    });
  }

  /**
   * Call before the page is updated for a changed view, or for a change
   * here; `expired` has the unknown systems expired by now, by
   * `unknownKey`. A panel whose item left the view (removed, claimed or
   * expired) closes for good: if undo or a peer brings the item back, the
   * panel stays closed until it's opened again (#297). Writes only when
   * something changes, so an effect calling it settles.
   */
  viewChanged(expired: readonly string[]): void {
    const view = this.#host.view();
    if (this.#held !== null && !view.systems.some((s) => s.id === this.#held)) {
      this.#held = null;
    }
    this.#connectionsChanged(view.connections.map((c) => c.id));

    const over = this.#over;
    if (over?.kind !== "unknown") return;
    if (this.#unknown && !expired.includes(over.key)) return;
    this.#over = null;
    // The panel goes, maybe with focus in it (spec #316 §19.3).
    if (this.#host.focusIn() !== "panel") return;
    this.#host.moveFocus({ kind: "system", id: over.system, orCanvas: true });
  }

  /** Closes a Connection panel whose connection isn't one of `present`, or
   * moves it to the one that replaced it. */
  #connectionsChanged(present: readonly string[]): void {
    const over = this.#over;
    const switching = this.#switching;
    if (over?.kind === "connection") {
      const own = switching?.from === over.id ? switching : null;
      // The push and Rust's answer come in either order, so until the
      // answer the panel stays, even with its connection gone.
      const waits = own !== null && own.to === null;
      if (own?.to && present.includes(own.to)) this.#over = { ...over, id: own.to };
      else if (!waits && !present.includes(over.id)) this.#over = null;
    }
    // Replaced, so done with: an undo may bring the old one back as itself.
    if (switching?.to && !present.includes(switching.from)) this.#switching = null;
  }

  /** Selects a system, or none, and shows its panel. Whether a field being
   * edited could commit; if Rust refuses the system, that is reported and
   * the selection goes back. */
  async select(system: number | null): Promise<boolean> {
    let picked: Promise<void> | undefined;
    const changed = await this.#change(() => {
      this.#over = null;
      // Read now: the command may be sent only after an earlier one's answer.
      const mapId = this.#host.view().map_id;
      picked = this.#selection.pick(system, () => this.#host.selectSystem(mapId, system));
    });
    try {
      await picked;
    } catch (e) {
      this.#host.onError(e);
    }
    return changed;
  }

  /** Opens a connection's panel. Focus stays where it is (rule 34). */
  async openConnection(id: string): Promise<void> {
    await this.#change(() => {
      if (this.#over?.kind === "connection" && this.#over.id === id) return;
      this.#over = { kind: "connection", id, opening: ++this.#openings };
    });
  }

  /** Opens an unknown system's panel. The selected system stays, so pastes
   * still go there. */
  async openUnknown(unknown: UnknownSystem): Promise<void> {
    await this.#change(() => {
      this.#over = { kind: "unknown", key: unknownKey(unknown), system: unknown.system };
    });
  }

  /** "In X" in a Connection panel, or the link to a conflicting claim's row in
   * X: selects X, focus on its panel's heading (rule 34). */
  async follow(system: number): Promise<void> {
    const moves = this.#focusMovesOn();
    if ((await this.select(system)) && moves) this.#host.moveFocus({ kind: "heading" });
  }

  /** Claims `sigId` for the open connection's end in `system`. On its
   * founding side that replaces the connection, and its panel follows. */
  async claimOnOpen(system: number, sigId: string | null): Promise<void> {
    const over = this.#over;
    const line = this.#line;
    if (over?.kind !== "connection" || line === null) return;
    const asked: Switching = { from: over.id, to: null, line };
    this.#switching = asked;
    let to: string | null = null;
    try {
      const mapId = this.#host.view().map_id;
      to = await this.#host.claimSignature(mapId, over.id, system, sigId);
    } finally {
      // A later claim has its own.
      if (this.#switching === asked) this.#switching = to === null ? null : { ...asked, to };
    }
  }

  /**
   * The panel's × or Esc. Closing a System panel deselects. Closing one
   * over it brings the System panel back, with the selection kept. Focus
   * goes to the closed item's card, or from a Connection panel to the
   * System panel's heading (rules 17, 21 and 34).
   */
  async close(): Promise<void> {
    const closing = this.showing;
    if (closing === null) return;
    const moves = this.#focusMovesOn();
    const closed =
      closing.kind === "system"
        ? await this.select(null)
        : await this.#change(() => {
            if (this.#over?.kind === closing.kind) this.#over = null;
          });
    if (!closed || !moves) return;
    if (closing.kind === "system") {
      this.#host.moveFocus({ kind: "system", id: closing.card.id });
    } else if (closing.kind === "unknown") {
      this.#host.moveFocus({ kind: "unknown", unknown: closing.unknown });
    } else {
      this.#host.moveFocus({ kind: "heading" });
    }
  }

  /** Esc on the card of a system, by ID, or of an unknown system: closes
   * the card's own panel, if that is the one showing. Whether it was. */
  closeOwn(item: number | UnknownSystem): boolean {
    const showing = this.showing;
    const own =
      typeof item === "number"
        ? showing?.kind === "system" && showing.card.id === item
        : showing?.kind === "unknown" && unknownKey(showing.unknown) === unknownKey(item);
    if (own) void this.close();
    return own;
  }

  /** Changes which panel is open once a field being edited in the open one
   * has committed (rule 5). Whether it did: a failed commit keeps the
   * panel, with what you typed. */
  async #change(change: () => void): Promise<boolean> {
    if (!(await this.#host.commit())) return false;
    this.#held = null;
    change();
    return true;
  }

  /** Whether closing the panel should move focus on (rule 21). */
  #focusMovesOn(): boolean {
    return this.#host.focusIn() !== "elsewhere";
  }
}
