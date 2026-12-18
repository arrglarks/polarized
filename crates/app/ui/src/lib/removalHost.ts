// What a cascade removal question needs from the map it is in: Rust's
// preview and the places focus falls back to. MapView provides it; each
// `RemovalQuestion` reads it, wherever its control is.

import { getContext, setContext } from "svelte";
import type { MapId, PresenceEntry, RemovalPreview } from "./bindings";

export interface RemovalHost {
  readonly mapId: MapId;
  /** The map's previewed removal, as last pushed. */
  readonly removal: RemovalPreview | null;
  /** Characters on the map, to say who is inside what goes. */
  readonly characters: PresenceEntry[];
  nameOf(id: number): string;
  onError(e: unknown): void;
  /** The heading of the panel showing now, if any. */
  panel(): HTMLElement | null;
  /** The selected system's card, if it is on the map. */
  card(): HTMLElement | null;
}

const KEY = Symbol("removal host");

export function provideRemovalHost(host: RemovalHost): void {
  setContext(KEY, host);
}

export function removalHost(): RemovalHost {
  const host = getContext<RemovalHost | undefined>(KEY);
  if (!host) throw new Error("a RemovalQuestion must be inside a MapView");
  return host;
}
