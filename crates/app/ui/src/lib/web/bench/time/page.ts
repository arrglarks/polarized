/**
 * Times the web as the app has it worked out: cards, lines and labels in its
 * worker, from the order to the answer (#688 D35). `time.mjs` opens this page
 * in a browser and sums up what it sends back.
 */
import type { Answer, Order } from "../../../webWorker";
import { systemOf } from "../../cards";
import type { Picture } from "../../web";
import { labelWidthsOf } from "../labels";
import { generate } from "../generate";
import { RANDOM_MAPS, TEST_MAPS } from "../maps";
import { beginningOf, play, type Shape } from "../model";
import { bulk } from "../recipes";
import { webMapOf } from "../rules";

/** A `join` is one of the changes around chains without a home that get
 * connected (#688 D11), which come last on a random map and bring 30 systems.
 * A `tidyBoth` is a tidy up that takes in a change made meanwhile (D49). */
export type Kind = "first" | "change" | "join" | "sync" | "tidy" | "tidyBoth";

export interface Timed {
  kind: Kind;
  /** The map and what happened to it. Without it, nothing is noted. */
  what: string;
  /** How many systems have a card of their own, so not a folded hub's dead ends. */
  systems: number;
  /** In ms, each time it was measured. */
  took: number[];
}

/** D35, in ms. A sync that brings most of a map is a change like any other.
 * D35 doesn't name a tidy up, which draws the map from scratch as well. */
const MOST: Record<Kind, number> = { first: 2000, change: 1500, join: 1500, sync: 1500, tidy: 2000, tidyBoth: 2000 };
/** What takes too long is measured so often in all, as other programs may have slowed it down. */
const TIMES = 4;
/** The limits are for 100 systems. Some random maps grow well beyond that. */
const LARGE = 110;

const worker = new Worker(new URL("../../../webWorker.ts", import.meta.url), { type: "module" });
worker.onerror = (e) => void send({ error: e.message || "the worker didn't start" });

/** The picture of `shape` after `previous`, and how long that takes. */
async function draw(kind: Kind, what: string, previous: Picture | null, shape: Shape): Promise<Picture> {
  const map = webMapOf(shape);
  const order: Order = {
    previous, map, labelWidths: labelWidthsOf(map), away: false, tidyUp: kind.startsWith("tidy"),
  };
  const took: number[] = [];
  let picture: Picture;
  let systems: number;
  do {
    const from = performance.now();
    const answer = await new Promise<Answer>((done) => {
      worker.onmessage = ({ data }) => done(data);
      worker.postMessage(order);
    });
    took.push(performance.now() - from);
    if ("error" in answer) throw new Error(`${what}: ${answer.error}`);
    picture = answer.picture;
    systems = Object.keys(picture.cards).filter((id) => systemOf(id) !== null).length;
  } while (systems <= LARGE && Math.min(...took) > MOST[kind] && took.length < TIMES);
  if (what !== "") await send({ timed: { kind, what, systems, took } });
  return picture;
}

async function measure(): Promise<void> {
  const maps = [...TEST_MAPS, ...RANDOM_MAPS];
  // These have 100 systems once the chains without a home are there.
  const upTo100 = bulk(4)
    .filter((r) => r.systems === 100)
    .map((r) => generate({ ...r, name: `72 systems, ${r.loops} loops`, systems: 72 }));
  // The worker's script is loaded and its code warm, as after a map or two.
  for (const m of TEST_MAPS.slice(0, 2)) await draw("first", "", null, m.start);

  for (const m of [...maps.filter((m) => m.name.startsWith("100")), ...upTo100]) {
    const shapes = play(m);
    const joins = m.steps.findIndex((step) => step.changes.some((c) => c.do === "appear"));
    // Before they have 100 systems, those aren't timed.
    const what = (then: string) => (upTo100.includes(m) ? "" : m.name + then);
    let picture = await draw("first", what(""), null, shapes[0]);
    for (const [i, step] of m.steps.entries()) {
      if (i === joins) await draw("first", what(", before chains without a home appear"), null, shapes[i]);
      const isJoin = joins !== -1 && i >= joins;
      // The next picture doesn't go on from a tidy up, so the changes stay what they were.
      if (!upTo100.includes(m)) {
        if (i === joins) await draw("tidy", `${m.name}, before chains without a home appear`, picture, shapes[i]);
        else if (!isJoin) await draw("tidyBoth", `${m.name}: ${step.name}, during a tidy up`, picture, shapes[i + 1]);
      }
      const name = isJoin ? `${m.name}: ${step.name}` : what(`: ${step.name}`);
      picture = await draw(isJoin ? "join" : "change", name, picture, shapes[i + 1]);
    }
    await draw("first", `${m.name}, after its changes`, null, shapes.at(-1)!);
    await draw("tidy", `${m.name}, after its changes`, picture, shapes.at(-1)!);
  }
  // A map that only had a few systems, and is on screen, gets the rest at once.
  for (const m of maps) {
    const few = await draw("first", "", null, beginningOf(m.start, 5));
    await draw("sync", `${m.name}, all but 6 systems at once`, few, m.start);
  }
  await send({ done: true });
}

function send(result: { timed: Timed } | { done: true } | { error: string }): Promise<Response> {
  return fetch("/result", { method: "POST", body: JSON.stringify(result) });
}

measure().catch((e: unknown) => send({ error: String(e) }));
