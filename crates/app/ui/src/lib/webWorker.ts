/**
 * The web worker that works out the web's pictures, so that the page never
 * freezes (#688 D27). It is only a shell around `web`: it remembers nothing,
 * and `webDrawing.svelte.ts` decides on the page what to ask it for.
 */
import type { LabelWidths } from "./web/labels";
import { web, type Picture, type WebMap } from "./web/web";

/** One picture to work out. The worker answers each order, in turn. */
export interface Order {
  /** The whole picture before, lines included, so that labels stay (D23). */
  previous: Picture | null;
  map: WebMap;
  labelWidths: LabelWidths;
}

export type Answer = { picture: Picture } | { error: string };

self.onmessage = ({ data: { previous, map, labelWidths } }: MessageEvent<Order>) => {
  let answer: Answer;
  try {
    answer = { picture: web(previous, map, { labelWidths }) };
  } catch (e) {
    answer = { error: e instanceof Error ? e.message : String(e) };
  }
  self.postMessage(answer);
};
