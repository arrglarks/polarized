// The Destinations list over the map (spec #614 §6): what its lines say.
// Rust works out the routes and the order (the `destinations` topic); the
// words and colours are chosen here.
import type { Destination, Destinations, MapId, RouteCounts, RoutePreference } from "./bindings";
import { plural } from "./plural";

/** The destinations of `mapId`; `null` until they come, and while `topic` is another map's. */
export function destinationsOf(topic: Destinations | null, mapId: MapId): Destinations | null {
  return topic?.map_id === mapId ? topic : null;
}

/** What the box says about where routes start (L6), or `null` when the
 * map shows it as the selected system. */
export function startText({ start }: Pick<Destinations, "start">): string | null {
  if (start === null) return "Select a system to see routes.";
  if (start.character === null) return null;
  return `From ${start.system_name}, where ${start.character} is.`;
}

/** How many systems of one space a route enters. */
export interface SpaceCount {
  /** The class whose colour it has. */
  cls: string;
  text: string;
  words: string;
}

/** What a line shows beside the name (L4). */
export interface LineParts {
  /** The main route's jumps: "–" if there is none, empty for the start
   * itself, and `null` when there is no start. */
  main: string | null;
  /** The doubtful route's jumps, if there is one. */
  doubtful: string | null;
  /** The least secure space entered, as the class whose colour the bar has:
   * J-space counts as null-sec. */
  worst: "HS" | "LS" | "NS" | null;
  counts: SpaceCount[];
  /** Said in place of counts. */
  note: string | null;
}

/** What `destination`'s line shows in the list `topic`. */
export function lineParts(
  { is_start, main, doubtful }: Pick<Destination, "is_start" | "main" | "doubtful">,
  { start, preference }: Pick<Destinations, "start" | "preference">,
): LineParts {
  const nothing: LineParts = { main: null, doubtful: null, worst: null, counts: [], note: null };
  if (start === null) return nothing;
  if (is_start) return { ...nothing, main: "", note: "you are here" };
  const route = main ?? doubtful;
  if (route === null) return { ...nothing, main: "–", note: "no route" };
  return {
    main: main === null ? "–" : String(main.jumps),
    doubtful: doubtful === null ? null : String(doubtful.jumps),
    worst: worstSpace(route),
    counts: spaceCounts(route, preference),
    note: null,
  };
}

/** What pressing a line's private icon does: the verb, and what it acts on. */
export function privateToggleText({
  system_name,
  private: isPrivate,
}: Pick<Destination, "system_name" | "private">): string {
  return isPrivate
    ? `Remove private destination ${system_name}`
    : `Make ${system_name} a private destination`;
}

/** What a line's map-wide icon is (L11): a button for whoever may edit
 * map-wide destinations, and a mark for others if it is one. A home has none:
 * it is on everyone's list already, and can't be added. */
export function mapWideIcon(
  { home, map_wide }: Pick<Destination, "home" | "map_wide">,
  { may_edit_map_wide }: Pick<Destinations, "may_edit_map_wide">,
): "button" | "mark" | null {
  if (home) return null;
  if (may_edit_map_wide) return "button";
  return map_wide ? "mark" : null;
}

/** What pressing a line's map-wide icon does, worded as for the private one. */
export function mapWideToggleText({
  system_name,
  map_wide,
}: Pick<Destination, "system_name" | "map_wide">): string {
  return map_wide
    ? `Remove map-wide destination ${system_name}`
    : `Make ${system_name} a map-wide destination`;
}

/** Whether `system` is a private destination, by the topic last pushed. */
export function isPrivateDestination(topic: Destinations | null, system: number): boolean {
  return topic?.list.some((line) => line.system_id === system && line.private) ?? false;
}

/** A line in full, to be read out. */
export function lineText(
  destination: Destination,
  topic: Pick<Destinations, "start" | "preference">,
): string {
  const { system_name, label, main, doubtful } = destination;
  const { counts, note } = lineParts(destination, topic);
  const parts = [label === null ? system_name : `${system_name} ${label}`];
  if (note !== null) parts.push(note);
  else if (main !== null) {
    parts.push(jumpsText(main));
    if (doubtful !== null) parts.push(`or ${jumpsText(doubtful)} through a doubtful connection`);
  } else if (doubtful !== null) {
    parts.push(jumpsText(doubtful), "only through a doubtful connection");
  }
  return [...parts, ...counts.map((c) => c.words)].join(", ");
}

function jumpsText({ jumps }: RouteCounts): string {
  return plural(jumps, "jump");
}

function worstSpace({ low_sec, null_sec, j_space }: RouteCounts): LineParts["worst"] {
  if (null_sec + j_space > 0) return "NS";
  return low_sec > 0 ? "LS" : "HS";
}

/** The spaces that count against a route, and high-sec where it does. */
function spaceCounts(route: RouteCounts, preference: RoutePreference): SpaceCount[] {
  const high = preference === "LessSecure" ? route.high_sec : 0;
  // The J tells J-space from null-sec without its colour, a middle class's.
  const spaces = [
    { cls: "HS", n: high, mark: "", space: "high-sec" },
    { cls: "LS", n: route.low_sec, mark: "", space: "low-sec" },
    { cls: "NS", n: route.null_sec, mark: "", space: "null-sec" },
    { cls: "C5", n: route.j_space, mark: "J", space: "J-space" },
  ];
  return spaces
    .filter(({ n }) => n > 0)
    .map(({ cls, n, mark, space }) => ({ cls, text: `${mark}${n}`, words: `${n} ${space}` }));
}
