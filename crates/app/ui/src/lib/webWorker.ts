/**
 * The web worker that works out the web's pictures, so that the page never
 * freezes (#688 D27). It is only a shell around `web`: it remembers nothing,
 * and `webDrawing.svelte.ts` decides on the page what to ask it for.
 */
import type { LabelWidths } from "./web/labels";
import type { Remembered } from "./web/memory";
import type { SignaturesInto } from "./web/signatures";
import { web, type Occasion, type Picture, type WebMap } from "./web/web";

/** One picture to work out, on some `Occasion`. The worker answers each
 * order, in turn. */
export interface Order extends Occasion {
  /** The whole picture before, lines included, so that labels stay (D23). One
   * from a file has none. */
  previous: Remembered | null;
  map: WebMap;
  labelWidths: LabelWidths;
  signatures: SignaturesInto;
  /** Whether the map hasn't shown as a web since `previous` (D32). */
  away: boolean;
}

export type Answer = { picture: Picture } | { error: string };

self.onmessage = ({ data: { previous, map, ...occasion } }: MessageEvent<Order>) => {
  let answer: Answer;
  try {
    answer = { picture: web(previous, map, occasion) };
  } catch (e) {
    answer = { error: e instanceof Error ? e.message : String(e) };
  }
  self.postMessage(answer);
};
