// The page's side of the web worker (#688 D27): which pictures of a map it
// is asked for, and which one shows.

import type { MapId } from "./bindings";
import { errorMessage } from "./errors";
import type { Picture, WebMap } from "./web/web";
import type { Answer, Order } from "./webWorker";

export type { Answer, Order } from "./webWorker";

/** What is used of a `Worker`. */
type Drawer = Pick<Worker, "terminate"> & {
  postMessage(order: Order): void;
  onmessage: ((event: MessageEvent<Answer>) => void) | null;
  onerror: ((event: ErrorEvent) => void) | null;
};

// `new URL` is how Vite finds the worker's script and builds a file of it,
// which the content security policy lets load, as it comes with the app.
const startWorker = (): Drawer => new Worker(new URL("./webWorker.ts", import.meta.url), { type: "module" });

/** A picture, and the map it is of. */
interface Drawn {
  picture: Picture;
  /** `keyOf` the map. */
  key: string;
}

/** Each map's last picture. */
export class WebPictures {
  #byMap = new Map<MapId, Drawn>();

  get(mapId: MapId): Drawn | null {
    return this.#byMap.get(mapId) ?? null;
  }

  keep(mapId: MapId, drawn: Drawn): void {
    this.#byMap.set(mapId, drawn);
  }
}

/** The app's one store, kept for as long as the window is open. */
const webPictures = new WebPictures();

/** A map to work out. */
interface Wanted extends Omit<Order, "previous"> {
  key: string;
}

/** One map's web while that map shows. */
export class WebDrawing {
  readonly #mapId: MapId;
  readonly #pictures: WebPictures;
  readonly #start: () => Drawer;
  readonly #onError: (e: unknown) => void;
  #drawn: Drawn | null = $state.raw(null);
  #failed = $state(false);
  #worker: Drawer | null = null;
  /** What the worker is on, and what it is to do after that. */
  #current: Wanted | null = null;
  #next: Wanted | null = null;
  /** The last map the worker couldn't draw. */
  #failedKey: string | null = null;

  constructor(
    mapId: MapId,
    {
      onError,
      pictures = webPictures,
      start = startWorker,
    }: { onError: (e: unknown) => void; pictures?: WebPictures; start?: () => Drawer },
  ) {
    this.#mapId = mapId;
    this.#onError = onError;
    this.#pictures = pictures;
    this.#start = start;
    this.#drawn = pictures.get(mapId);
  }

  /** The last picture worked out; `null` until there is one. */
  get picture(): Picture | null {
    return this.#drawn?.picture ?? null;
  }

  /** Whether the map couldn't be drawn as it is now, so that `picture` lacks
   * what has come since. */
  get failed(): boolean {
    return this.#failed;
  }

  /**
   * The map has become `map`. A change during a calculation waits for it to
   * finish, and then everything since is worked out as one update (D34). A
   * map drawn already isn't worked out again: only its labels can say
   * something else, and then they stay where they are (D23).
   */
  draw(map: WebMap, labelWidths: Order["labelWidths"]): void {
    const wanted = { map, labelWidths, key: JSON.stringify(map) };
    if (this.#current !== null) {
      this.#next = wanted;
    } else if (wanted.key === this.#drawn?.key) {
      this.#failed = false;
    } else if (wanted.key !== this.#failedKey) {
      this.#ask(wanted);
    }
  }

  /** Drops what is being worked out, as when the map leaves the page. */
  stop(): void {
    this.#worker?.terminate();
    this.#worker = this.#current = this.#next = null;
  }

  #ask(wanted: Wanted): void {
    const { map, labelWidths } = wanted;
    this.#current = wanted;
    try {
      this.#worker ??= this.#started();
      this.#worker.postMessage({ previous: this.picture, map, labelWidths });
    } catch (e) {
      this.#breakDown(errorMessage(e));
    }
  }

  #started(): Drawer {
    const worker = this.#start();
    worker.onmessage = ({ data }) => this.#answered(data);
    // The worker catches what `web` throws, so the script itself is at fault:
    // most likely it didn't load, which browsers say without a message.
    worker.onerror = (event) => this.#breakDown(event.message || "its worker didn't start");
    return worker;
  }

  #breakDown(error: string): void {
    this.#worker?.terminate();
    this.#worker = null;
    this.#answered({ error });
  }

  #answered(answer: Answer): void {
    const { key } = this.#current!;
    this.#current = null;
    if ("picture" in answer) {
      this.#drawn = { picture: answer.picture, key };
      this.#pictures.keep(this.#mapId, this.#drawn);
      [this.#failed, this.#failedKey] = [false, null];
    } else {
      const told = this.#failed;
      [this.#failed, this.#failedKey] = [true, key];
      if (!told) this.#onError(new Error(`The web can't be drawn, so the map shows as a tree: ${answer.error}`));
    }
    const next = this.#next;
    this.#next = null;
    if (next !== null) this.draw(next.map, next.labelWidths);
  }
}
