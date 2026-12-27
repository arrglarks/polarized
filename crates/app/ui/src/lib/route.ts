// The picked route's ribbon (spec #614 §7): what it says of the route and of
// each system on it. Rust works out the route; the words and colours are
// chosen here.
import type {
  Destination,
  Destinations,
  RouteConnection,
  RouteNote,
  RouteSpace,
  RouteSystem,
} from "./bindings";
import { classColour } from "./classColour";
import { startText } from "./destinations";
import type { OtherRoute } from "./pickedRoute.svelte";
import { plural } from "./removal";
import { connectionLabel, type LifeState, lifeState } from "./wormhole";

/** What the ribbon says of the route to `line`'s destination from `start`:
 * from and to, and how long it is or why there is none (B2, B6). `doubtful`
 * is whether it shows the doubtful one. */
export function ribbonText(
  line: Pick<Destination, "system_name" | "is_start" | "main" | "doubtful">,
  doubtful: boolean,
  start: Destinations["start"],
): { title: string; says: string } {
  const to = line.system_name;
  if (start === null) return { title: to, says: startText({ start }) ?? "" };
  if (line.is_start) return { title: to, says: "you are here" };
  const counts = doubtful ? line.doubtful : line.main;
  return {
    title: `${start.system_name} → ${to}`,
    says: counts === null ? "no route" : routeText({ counts, doubtful }),
  };
}

/** The link that shows the other route (B2). */
export function switchText(other: OtherRoute): string {
  return `Show ${routeText(other)}${other.doubtful ? "" : " without a doubtful connection"}`;
}

function routeText({ counts, doubtful }: OtherRoute): string {
  return plural(counts.jumps, "jump") + (doubtful ? " through a doubtful connection" : "");
}

/** What a square says of its system (B3): its name, security or class, and
 * region, and the connection it is entered through. */
export function systemText(system: RouteSystem): string {
  const { system_name, region, security, entered } = system;
  const kind = system.space === "JSpace" ? system.class : security;
  const named = kind === null || kind === system_name ? system_name : `${system_name} (${kind})`;
  const parts = region === null ? [named] : [named, region];
  if (entered?.kind === "Connection") {
    parts.push(entered.doubtful ? "through a doubtful connection" : "through a connection");
  }
  return parts.join(", ");
}

/** The class whose colour a system without one has. */
const SPACE: Record<RouteSpace, string | null> = {
  HighSec: "HS",
  LowSec: "LS",
  NullSec: "NS",
  JSpace: null,
};

/** A square's colour: its system's class's, or else its security's (T3). */
export function squareColour({ class: cls, space }: Pick<RouteSystem, "class" | "space">): string {
  return classColour(cls ?? SPACE[space]);
}

/** A part of the route that is flown one way, and the system it ends in: a
 * connection, or all the gates in a row. */
export type Leg = { to: string } & (
  | { kind: "connection"; connection: RouteConnection }
  | { kind: "gates"; text: string }
);

/** The legs of the route through `systems`, the start being the first (B4). */
export function legsOf(systems: RouteSystem[]): Leg[] {
  const legs: Leg[] = [];
  let gates = 0;
  for (const { system_name: to, entered } of systems) {
    if (entered?.kind === "Connection") {
      gates = 0;
      legs.push({ kind: "connection", connection: entered, to });
    } else if (entered?.kind === "Gate") {
      if (gates++ > 0) legs.pop();
      legs.push({ kind: "gates", text: plural(gates, "gate"), to });
    }
  }
  return legs;
}

/** What a leg says of its connection at `now` (B4): the signature to warp
 * to, and its size, end of life and mass as its line on the map has them.
 * `life` gives the colour. */
export function connectionText(
  { sig_id, size, mass, estimate }: RouteConnection,
  now: number,
): { sig: string; life: LifeState; state: string } {
  const line = { estimate, size, reported: { mass: mass === null ? null : { mass } } };
  const state = [size, connectionLabel(line, now)].filter(Boolean).join(" · ");
  return { sig: sig_id ?? "No sig", life: lifeState(line, now), state };
}

/** A note on the route (B5). */
export function noteText(note: RouteNote): string {
  switch (note.kind) {
    case "GateLock":
      return "You may be locked to the gate you came into Zarzakh by.";
    case "Standing":
      return `${note.system_name} needs standing to enter by gate.`;
  }
}
