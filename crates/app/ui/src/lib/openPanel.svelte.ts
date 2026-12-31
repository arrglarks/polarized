// Which side panel is open, and every rule for changing it (ADR 0016 rules
// 5, 6, 17, 21, 34 and 35). MapView reports what happens, draws the panel
// `showing` names, and finds the elements focus goes to.
//
// No `$effect` here: effects don't run in the unit tests. MapView calls
// `viewChanged` from one of its own.

import { untrack } from "svelte";
import type {
  ConnectionLine,
  MapId,
  MapView,
  OnScreen,
  SystemCard,
  UnknownSystem,
} from "./bindings";
import { ConnectionClaims } from "./connectionClaims.svelte";
import { Selection } from "./selection.svelte";

/** What the open panel's state reads of the map's view. */
export type PanelView = Pick<
  MapView,
  "map_id" | "selected" | "picks" | "systems" | "connections"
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
    };

/** Where focus is: in the side panel, also if it is on nothing or `body` since
 * a pointer press on a button there, as in WebKit; on nothing or `body`
 * otherwise; or somewhere else. */
export type FocusIn = "panel" | "nowhere" | "elsewhere";

/** Where focus goes when a panel closes or gives way to another. */
export type FocusTarget =
  /** A system's card. */
  | { kind: "system"; id: number }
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
  /** Opens the row of the wormhole with this signature, once the System panel
   * now showing is drawn, and brings it into view. */
  openRow(sigId: string): void;
  focusIn(): FocusIn;
  /** Focuses `to` once it is on the page. */
  moveFocus(to: FocusTarget): void;
  onError(e: unknown): void;
}

/** A connection with claims sent from its panel. Switching its founding
 * signature (#397) makes another connection, with another ID, take its
 * place. */
type Claiming = {
  claims: ConnectionClaims;
  /** The connection, shown until the one that takes its place is in the
   * view. */
  line: ConnectionLine;
};

/** The Connection panel open over the System panel. */
type Over = { id: string; opening: number };

/** The connection whose panel each map has open, for when the map shows again
 * after another one. The selected system is in Rust. */
const openConnections = new Map<MapId, string>();

export class OpenPanel {
  readonly #host: PanelHost;
  readonly #openConnections: Map<MapId, string>;
  /** The selected system. Only systems are selected in Rust, since only
   * they take pastes; what is open over their panel is local. */
  readonly #selection: Selection;
  #over = $state.raw<Over | null>(null);
  /** Kept apart from `#over`, so a panel closed and opened again meanwhile
   * still follows. */
  #claiming = $state.raw<Claiming | null>(null);
  #openings = 0;
  #editing = $state(false);
  /** While `#editing`, the system whose panel the edit holds, though a jump
   * may have moved the selection (rule 6). */
  #held = $state<number | null>(null);
  /** The panel on the page, as `viewChanged` last left it. */
  #drawn: Showing | null = null;

  /** The system whose panel shows, or would with nothing over it. */
  readonly #system = $derived.by(() =>
    this.#editing && this.#held !== null ? this.#held : this.selected,
  );
  readonly #line = $derived.by(() => {
    const over = this.#over;
    if (over === null) return null;
    const line = this.#host.view().connections.find((c) => c.id === over.id);
    if (line) return line;
    return this.#claiming?.claims.has(over.id) ? this.#claiming.line : null;
  });

  /** The system whose panel shows, or lies under the one that does. */
  readonly card = $derived.by(
    () => this.#host.view().systems.find((s) => s.id === this.#system) ?? null,
  );

  /** The panel to draw, if any. */
  readonly showing = $derived.by((): Showing | null => {
    const over = this.#over;
    if (over && this.#line) {
      return { kind: "connection", line: this.#line, opening: over.opening };
    }
    return this.card && { kind: "system", card: this.card };
  });

  /** The same as Rust hears of it, since it keeps its chain on the view (D8 of
   * #745): of a panel over the System panel, only that one. */
  readonly onScreen = $derived.by((): OnScreen["panel"] => {
    const showing = this.showing;
    if (showing === null) return null;
    return showing.kind === "system"
      ? { kind: "System", system_id: showing.card.id }
      : { kind: "Connection", connection_id: showing.line.id };
  });

  /** `connections` is given in tests only. */
  constructor(host: PanelHost, connections = openConnections) {
    this.#host = host;
    this.#openConnections = connections;
    const left = connections.get(host.view().map_id);
    if (left !== undefined) this.#over = { id: left, opening: ++this.#openings };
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
   * here. A panel whose connection left the view closes for good: if undo or
   * a peer brings the connection back, the panel stays closed until it's
   * opened again (#297). Focus in a panel whose connection or system left the
   * view moves to the heading of the System panel, or else to the canvas
   * (rule 21). Writes only when something changes, so an effect calling it
   * settles.
   */
  viewChanged(): void {
    const view = this.#host.view();
    if (this.#held !== null && !view.systems.some((s) => s.id === this.#held)) {
      this.#held = null;
    }
    this.#connectionsChanged(view.connections);
    if (this.#drawnHasGone(view) && this.#host.focusIn() === "panel") {
      this.#host.moveFocus({ kind: "heading" });
    }
    this.#drawn = this.showing;
    if (this.#over) this.#openConnections.set(view.map_id, this.#over.id);
    else this.#openConnections.delete(view.map_id);
  }

  /** Whether the panel on the page goes because what it shows isn't in `view`
   * any more. A panel that follows its connection to another one stays. */
  #drawnHasGone(view: PanelView): boolean {
    const drawn = this.#drawn;
    if (drawn === null) return false;
    if (drawn.kind === "system") return !view.systems.some((s) => s.id === drawn.card.id);
    const showing = this.showing;
    const stays = showing?.kind === "connection" && showing.opening === drawn.opening;
    return !stays && !view.connections.some((c) => c.id === drawn.line.id);
  }

  /** Closes a Connection panel whose connection isn't one of `connections`,
   * or moves it to the one that replaced it. */
  #connectionsChanged(connections: readonly ConnectionLine[]): void {
    const over = this.#over;
    const claims = this.#claiming?.claims;
    const present = connections.map((c) => c.id);
    if (over && !present.includes(over.id)) {
      const own = claims?.has(over.id) ? claims : null;
      const to = own?.among(present);
      const line = connections.find((c) => c.id === to);
      if (own && line) {
        this.#over = { ...over, id: line.id };
        this.#claiming = { claims: own, line };
      } else if (!own?.waiting) {
        // The push and Rust's answer come in either order, so until the
        // answer the panel stays, even with its connection gone.
        this.#over = null;
      }
    }
    if (claims?.shownIn(present)) this.#claiming = null;
  }

  /** Selects a system, or none, and shows its panel. Whether a field being
   * edited could commit; if Rust refuses the system, that is reported and
   * the selection goes back. */
  async select(system: number | null): Promise<boolean> {
    return this.#select(system);
  }

  /** The same; `selected` runs as soon as its panel is the one to show. */
  async #select(system: number | null, selected = () => {}): Promise<boolean> {
    let picked: Promise<void> | undefined;
    const changed = await this.#change(() => {
      this.#over = null;
      // Read now: the command may be sent only after an earlier one's answer.
      const mapId = this.#host.view().map_id;
      picked = this.#selection.pick(system, () => this.#host.selectSystem(mapId, system));
      selected();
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
      if (this.#over?.id === id) return;
      this.#over = { id, opening: ++this.#openings };
    });
  }

  /** Opens the row of an unknown system's signature, in the panel of the
   * system it leads out of: that is where a wormhole is edited. Focus goes to
   * that system's card, as an unknown system's takes none (rule 35). */
  async openUnknown({ system, sig_id }: Pick<UnknownSystem, "system" | "sig_id">): Promise<void> {
    await this.#select(system, () => {
      this.#host.openRow(sig_id);
      this.#host.moveFocus({ kind: "system", id: system });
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
    if (over === null || line === null) return;
    const earlier = this.#claiming?.claims;
    const claims = earlier?.has(over.id) ? earlier : new ConnectionClaims(over.id);
    this.#claiming = { claims, line };
    const mapId = this.#host.view().map_id;
    await claims.send((connection) => this.#host.claimSignature(mapId, connection, system, sigId));
  }

  /**
   * The panel's × or Esc. Closing a System panel deselects, and focus goes
   * to the system's card. Closing a Connection panel brings the System panel
   * back, with the selection kept, and focus goes to its heading (rules 17,
   * 21 and 34).
   */
  async close(): Promise<void> {
    const closing = this.showing;
    if (closing === null) return;
    const moves = this.#focusMovesOn();
    const closed =
      closing.kind === "system"
        ? await this.select(null)
        : await this.#change(() => {
            if (this.#over?.opening === closing.opening) this.#over = null;
          });
    if (!closed || !moves) return;
    if (closing.kind === "system") {
      this.#host.moveFocus({ kind: "system", id: closing.card.id });
    } else {
      this.#host.moveFocus({ kind: "heading" });
    }
  }

  /** Esc on a system's card: closes the system's panel, if that is the one
   * showing. Whether it was. */
  closeOwn(system: number): boolean {
    const showing = this.showing;
    const own = showing?.kind === "system" && showing.card.id === system;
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
