/**
 * Each map's last picture in the web layout (#688 D30): in memory while the
 * app runs, and saved in the map's own directory, so that it is there again
 * after a restart.
 */
import { commands, type MapId } from "./bindings";
import { errorMessage, isCommandError } from "./errors";
import { restored, textToSave } from "./savedPicture";
import type { Remembered } from "./web/memory";
import type { Picture } from "./web/web";

/** A picture, and the map it is of. */
export type LastPicture =
  | {
      picture: Picture;
      /** The map, the signatures on its lines and the choice of what those show, as text: with the same, it has this picture. */
      key: string;
    }
  /** From a file: without lines, and of a map that isn't known. */
  | { picture: Remembered; key: null };

/** Where the pictures are saved, as text. */
export interface PictureFiles {
  get(mapId: MapId): Promise<string | null>;
  save(mapId: MapId, text: string): Promise<unknown>;
}

const files: PictureFiles = {
  get: (mapId) => commands.getWebPicture(mapId),
  save: (mapId, text) => commands.saveWebPicture(mapId, text),
};

export class WebPictures {
  readonly #files: PictureFiles;
  #byMap = new Map<MapId, LastPicture>();
  /** What each map's file says. */
  #written = new Map<MapId, string>();
  /** The maps whose file is being written, and what it is to say after that.
   * Rust may take two saves at once in any order. */
  #writing = new Set<MapId>();
  #next = new Map<MapId, string>();
  /** Whether the user knows that saving fails. */
  #told = false;

  constructor(from: PictureFiles = files) {
    this.#files = from;
  }

  /** `mapId`'s last picture since the app started. */
  get(mapId: MapId): LastPicture | null {
    return this.#byMap.get(mapId) ?? null;
  }

  /** The same, or else the one in its file. */
  async load(mapId: MapId): Promise<LastPicture | null> {
    const last = this.get(mapId);
    if (last !== null) return last;
    // One that can't be got counts as none (D31).
    const picture = restored(await this.#files.get(mapId).catch(() => null));
    return picture && { picture, key: null };
  }

  /** `last` is `mapId`'s picture from now on, also after a restart. */
  keep(mapId: MapId, last: LastPicture, onError: (e: unknown) => void): void {
    this.#byMap.set(mapId, last);
    this.#next.set(mapId, textToSave(last.picture));
    if (!this.#writing.has(mapId)) void this.#write(mapId, onError);
  }

  /** The maps this installation is in are `mapIds`: Rust has deleted the files
   * of any other, and this forgets their pictures. */
  keepOnly(mapIds: readonly MapId[]): void {
    for (const all of [this.#byMap, this.#written, this.#next]) {
      for (const mapId of all.keys()) if (!mapIds.includes(mapId)) all.delete(mapId);
    }
  }

  async #write(mapId: MapId, onError: (e: unknown) => void): Promise<void> {
    this.#writing.add(mapId);
    for (let text = this.#next.get(mapId); text !== undefined; text = this.#next.get(mapId)) {
      this.#next.delete(mapId);
      if (text === this.#written.get(mapId)) continue;
      try {
        await this.#files.save(mapId, text);
        if (this.#byMap.has(mapId)) this.#written.set(mapId, text);
        this.#told = false;
      } catch (e) {
        this.#tell(e, onError);
      }
    }
    this.#writing.delete(mapId);
  }

  #tell(e: unknown, onError: (e: unknown) => void): void {
    // The map was left, or the app is closing.
    if (isCommandError(e) && (e.kind === "UnknownMap" || e.kind === "ShutDown")) return;
    if (this.#told) return;
    this.#told = true;
    onError(new Error(
      `The picture of the map couldn't be saved, so the map may be arranged differently after a restart: ${errorMessage(e)}`,
    ));
  }
}

/** The app's one store. */
export const webPictures = new WebPictures();
