// Pan and zoom are the user's: the map is fitted to the window only the
// first time a map is shown, and after that the view moves only by the
// fit-view button or the "centre on my character" button (#271). It never
// moves by itself, not even on a jump.
// Each map keeps its own viewport while the app runs, so switching maps
// doesn't carry one map's pan and zoom over to another.
import type { FitViewOptions, Viewport } from "@xyflow/svelte";
import type { MapId } from "./bindings";

/** How the map is fitted, first time and by the button: never past 1:1. */
export const FIT_VIEW: FitViewOptions = { maxZoom: 1 };

export class Viewports {
  #byMap = new Map<MapId, Viewport>();

  get(mapId: MapId): Viewport | undefined {
    return this.#byMap.get(mapId);
  }

  remember(mapId: MapId, viewport: Viewport): void {
    this.#byMap.set(mapId, { ...viewport });
  }
}

/** The app's one store, kept for as long as the window is open. */
export const viewports = new Viewports();
