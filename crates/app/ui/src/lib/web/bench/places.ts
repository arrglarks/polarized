/**
 * Where the web puts every card of the test maps, as text to save and compare
 * (#688, "Saved positions"): a file per map in `places/`, with a section per
 * step and a line per card.
 */
import { web, type Picture } from "../web";
import { writtenOn } from "./labels";
import { TEST_MAPS } from "./maps";
import { play, type TestMap } from "./model";
import { drawingOf, drawnOf, movedBy, webMapOf } from "./rules";
import { score, type Score } from "./score";

const HEADER = `\
Where the web puts every card of this test map: its Svelte Flow ID, then x,y.

If this test fails after a change that wasn't meant to move cards, undo that. If it was meant to:
npm --prefix crates/app/ui run web:save (it prints the averages for the PR, too).`;

/** One of the test maps' pictures, with what it scores. */
interface Played {
  step: string;
  cards: [id: string, x: number, y: number][];
  /** With lines as drawn, and with the straight ones the search works with. */
  drawn: Score;
  straight: Score;
  /** The share of the cards there already that the step moved. */
  moved: number;
  tries: number;
}

/** The first drawing and the picture after each step, each going on from the one before. */
function playThrough(testMap: TestMap): Played[] {
  let previous: Picture | null = null;
  return play(testMap).map((shape, i) => {
    const map = webMapOf(shape);
    const written = writtenOn(map);
    const picture = web(previous, map, written);
    const [drawn, straight] = [score(drawnOf(map, picture, written)), score(drawingOf(map, picture))];
    const cards = Object.entries(picture.cards)
      .map(([id, p]): Played["cards"][0] => [id, p.x, p.y])
      .sort(([p], [q]) => (p < q ? -1 : 1));
    let share = 0;
    if (previous !== null) {
      const { both, moved } = movedBy({ previous, picture });
      share = moved.length / both;
    }
    previous = picture;
    const step = i === 0 ? "Start" : testMap.steps[i - 1].name;
    return { step, cards, drawn, straight, moved: share, tries: picture.tries };
  });
}

function textOf(steps: Played[]): string {
  const sections = steps.map(({ step, cards }) =>
    [`# ${step}`, ...cards.map(([id, x, y]) => `${id}  ${x},${y}`)].join("\n"));
  return `${[HEADER, ...sections].join("\n\n")}\n`;
}

/** Each test map's file, by the map's name, and the averages over them all: as text, and those the tests limit. */
export function places(): { files: Map<string, string>; averages: string; crossings: number; moved: number; covered: number; coveredSignatures: number } {
  const played = TEST_MAPS.map((m) => ({ name: m.name, steps: playThrough(m) }));
  const starts = played.map((m) => m.steps[0]);
  const changes = played.flatMap((m) => m.steps.slice(1));
  return {
    files: new Map(played.map((m) => [m.name, textOf(m.steps)])),
    averages: [
      ...averagesOf("First drawings of the eight test maps", starts),
      ...averagesOf("The pictures after each of their changes", changes),
      `- cards moved per change: ${(100 * mean(changes.map((p) => p.moved))).toFixed(1)}%`,
    ].join("\n"),
    crossings: mean([...starts, ...changes].map((p) => p.drawn.crossings)),
    moved: mean(changes.map((p) => p.moved)),
    covered: mean([...starts, ...changes].map((p) => p.drawn.labels)),
    coveredSignatures: mean([...starts, ...changes].map((p) => p.drawn.signatures)),
  };
}

const mean = (all: number[]) => all.reduce((a, b) => a + b, 0) / all.length;

function averagesOf(title: string, all: Played[]): string[] {
  const of = (f: (p: Played) => number) => mean(all.map(f));
  return [
    `${title}, with lines as drawn (and with straight ones):`,
    `- crossings per picture: ${of((p) => p.drawn.crossings).toFixed(2)} (${of((p) => p.straight.crossings).toFixed(2)})`,
    `- lines behind cards per picture: ${of((p) => p.drawn.behind).toFixed(2)} (${of((p) => p.straight.behind).toFixed(2)})`,
    `- labels covered by a card or another label per picture: ${of((p) => p.drawn.labels).toFixed(2)}`,
    `- signatures covered by a card, a label or another signature per picture: ${of((p) => p.drawn.signatures).toFixed(2)}`,
    `- total length of the lines: ${Math.round(of((p) => p.drawn.length))} px`,
    `- tries: ${Math.round(of((p) => p.tries))}, at most ${Math.max(...all.map((p) => p.tries))}`,
  ];
}
