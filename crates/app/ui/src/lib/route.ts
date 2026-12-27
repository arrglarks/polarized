// The picked route's ribbon (spec #614 §7): what it says of the route and of
// each system on it. Rust works out the route; the words and colours are
// chosen here.
import type { Destination, Destinations, RouteSpace, RouteSystem } from "./bindings";
import { classColour } from "./classColour";
import { startText } from "./destinations";
import type { OtherRoute } from "./pickedRoute.svelte";
import { plural } from "./removal";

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
  const jumps = doubtful ? line.doubtful : line.main;
  return {
    title: `${start.system_name} → ${to}`,
    says: jumps === null ? "no route" : routeText({ jumps, doubtful }),
  };
}

/** The link that shows the other route (B2). */
export function switchText(other: OtherRoute): string {
  return `Show ${routeText(other)}${other.doubtful ? "" : " without a doubtful connection"}`;
}

function routeText({ jumps, doubtful }: OtherRoute): string {
  return plural(jumps.jumps, "jump") + (doubtful ? " through a doubtful connection" : "");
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
