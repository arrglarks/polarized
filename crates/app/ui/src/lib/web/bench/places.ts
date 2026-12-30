/**
 * Where the web puts every card of the test maps, as text to save and compare
 * (#688, "Saved positions"): a file per map in `places/`, with a section per
 * step and a line per card.
 */
import { web } from "../web";
import { TEST_MAPS } from "./maps";
import type { TestMap } from "./model";
import { drawingOf, webMapOf } from "./rules";
import { score } from "./score";

const HEADER = `\
Where the web puts every card of this test map: its Svelte Flow ID, then x,y.

If this test fails after a change that wasn't meant to move cards, undo that. If it was meant to:
npm --prefix crates/app/ui run web:save (it prints the averages for the PR, too).`;

/** One of the test maps' pictures, with what it scores. */
interface Played {
  step: string;
  cards: [id: string, x: number, y: number][];
  crossings: number;
  behind: number;
  length: number;
  tries: number;
}

// Updates that go on from the picture before, step by step, come with #694.
function playThrough({ start }: TestMap): Played[] {
  const map = webMapOf(start);
  const picture = web(null, map);
  const { crossings, behind, length } = score(drawingOf(map, picture));
  const cards = Object.entries(picture.cards)
    .map(([id, p]): Played["cards"][0] => [id, p.x, p.y])
    .sort(([p], [q]) => (p < q ? -1 : 1));
  return [{ step: "Start", cards, crossings, behind, length, tries: picture.tries }];
}

function textOf(steps: Played[]): string {
  const sections = steps.map(({ step, cards }) =>
    [`# ${step}`, ...cards.map(([id, x, y]) => `${id}  ${x},${y}`)].join("\n"));
  return `${[HEADER, ...sections].join("\n\n")}\n`;
}

/** Each test map's file, by the map's name, and the averages over them all. */
export function places(): { files: Map<string, string>; averages: string } {
  const played = TEST_MAPS.map((m) => ({ name: m.name, steps: playThrough(m) }));
  const mean = (f: (p: Played) => number) => {
    const all = played.flatMap((m) => m.steps).map(f);
    return all.reduce((a, b) => a + b, 0) / all.length;
  };
  const top = Math.max(...played.flatMap((m) => m.steps).map((p) => p.tries));
  return {
    files: new Map(played.map((m) => [m.name, textOf(m.steps)])),
    averages: [
      "First drawings of the eight test maps, with straight lines:",
      `- crossings per picture: ${mean((p) => p.crossings).toFixed(2)}`,
      `- lines behind cards per picture: ${mean((p) => p.behind).toFixed(2)}`,
      `- total length of the lines: ${Math.round(mean((p) => p.length))} px`,
      `- tries: ${Math.round(mean((p) => p.tries))}, at most ${top}`,
    ].join("\n"),
  };
}
