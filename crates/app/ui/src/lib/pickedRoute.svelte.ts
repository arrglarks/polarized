// The picked destination's route as this screen shows it (spec #614 §7):
// which of its two routes, and the system pointed at. Rust keeps the pick and
// pushes its routes; the rest is this screen's own. The ribbon and the map both
// draw it.
import type {
  Destination,
  Destinations,
  FullRoute,
  RouteChoice,
  RouteCounts,
  RouteSystem,
} from "./bindings";

export interface RouteHost {
  /** The Destinations list of the map shown. */
  topic(): Destinations | null;
  /** Tells Rust what is picked. */
  pick(system: number | null): Promise<unknown>;
  onError(e: unknown): void;
}

/** The route to switch to. */
export interface OtherRoute {
  counts: RouteCounts;
  doubtful: boolean;
}

export class PickedRoute {
  readonly #host: RouteHost;
  /** The destination whose doubtful route was switched to. For another one
   * the main route shows first (B2). */
  #switched = $state.raw<number | null>(null);
  #hovered = $state.raw<number | null>(null);
  #focused = $state.raw<number | null>(null);

  constructor(host: RouteHost) {
    this.#host = host;
  }

  /** The picked destination's line in the list, or `null` with none picked. */
  get line(): Destination | null {
    const topic = this.#host.topic();
    const picked = topic?.picked ?? null;
    if (topic === null || picked === null) return null;
    return topic.list.find((d) => d.system_id === picked.system_id) ?? null;
  }

  /** Which of two routes shows. With only one left that shows, whichever it is.
   * Rust hears of the choice and goes by the same rule, as the route shown
   * keeps the hidden chains it goes through on the view (D9 of #745). */
  get choice(): RouteChoice {
    const picked = this.#host.topic()?.picked ?? null;
    return picked !== null && this.#switched === picked.system_id ? "Doubtful" : "Main";
  }

  /** Whether the route shown is the one through a doubtful connection. */
  get doubtful(): boolean {
    const picked = this.#host.topic()?.picked ?? null;
    if (picked === null || picked.doubtful === null) return false;
    return picked.main === null || this.choice === "Doubtful";
  }

  /** The route shown, or `null` with none picked or none left. */
  get shown(): FullRoute | null {
    const picked = this.#host.topic()?.picked ?? null;
    return (this.doubtful ? picked?.doubtful : picked?.main) ?? null;
  }

  /** The route `switch` shows, if there are two. */
  get other(): OtherRoute | null {
    const line = this.line;
    if (!line?.main || !line.doubtful) return null;
    return this.doubtful
      ? { counts: line.main, doubtful: false }
      : { counts: line.doubtful, doubtful: true };
  }

  /** The system on the route shown that is hovered, or else has focus. */
  get pointed(): RouteSystem | null {
    const system = this.#hovered ?? this.#focused;
    return this.shown?.systems.find((s) => s.system_id === system) ?? null;
  }

  /** A press on `system`'s line: picks it, or ends its pick (B1). */
  press(system: number): Promise<void> {
    return this.#pick(this.line?.system_id === system ? null : system);
  }

  close(): Promise<void> {
    return this.#pick(null);
  }

  switch() {
    this.#switched = this.doubtful ? null : (this.line?.system_id ?? null);
  }

  hover(system: number) {
    this.#hovered = system;
  }

  /** The pointer has left `system`, or its square has gone. */
  leave(system: number) {
    if (this.#hovered === system) this.#hovered = null;
  }

  focusOn(system: number) {
    this.#focused = system;
  }

  /** Focus has left `system`, or its square has gone. */
  blur(system: number) {
    if (this.#focused === system) this.#focused = null;
  }

  async #pick(system: number | null) {
    this.#switched = null;
    try {
      await this.#host.pick(system);
    } catch (e) {
      this.#host.onError(e);
    }
  }
}
