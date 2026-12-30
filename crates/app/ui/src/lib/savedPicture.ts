/**
 * The file a map's last picture in the web layout is kept in (#688 D30), as
 * text: Rust stores it without reading it (D31).
 */
import type { Point } from "./picture";
import type { UnfoldedHub, Way } from "./web/hubs";
import type { Memory, Remembered } from "./web/memory";

/**
 * Raise it when a file of the format before would be read wrongly, or a file
 * of this one by an older app. A file with any other version counts as none.
 */
const VERSION = 1;

/**
 * What the next picture goes on from after a restart. What has been removed is
 * remembered only while the app runs (D6), and so is when a connection was first
 * seen, which tells whether a removed one is back. Lines and labels follow from
 * the rest.
 */
export function textToSave({ cards, connections, unfolded }: Remembered): string {
  const pairs = connections.map(({ id, a, b }) => ({ id, a, b }));
  return JSON.stringify({ version: VERSION, cards, connections: pairs, unfolded });
}

/** The picture in a file's `text`. `null` if there is none, or none that can be used: the map is drawn from scratch then. */
export function restored(text: string | null): Remembered | null {
  if (text === null) return null;
  let file: unknown;
  try {
    file = JSON.parse(text);
  } catch {
    return null;
  }
  if (!isObject(file) || file.version !== VERSION) return null;
  const { cards, connections, unfolded } = file;
  // Checked to the last field: the worker would fail on a wrong one with every
  // change of the map, and the map would show as a tree.
  if (!isRecordOf(cards, isPoint) || !isListOf(connections, isConnection) || !isListOf(unfolded, isUnfoldedHub)) {
    return null;
  }
  return { cards, connections, unfolded, removed: { connections: [], cards: {} } };
}

type Fields = Record<string, unknown>;

const isObject = (v: unknown): v is Fields => typeof v === "object" && v !== null && !Array.isArray(v);
const isString = (v: unknown): v is string => typeof v === "string";
const isNumber = (v: unknown): v is number => Number.isFinite(v);

function isListOf<T>(v: unknown, is: (item: unknown) => item is T): v is T[] {
  return Array.isArray(v) && v.every(is);
}

function isRecordOf<T>(v: unknown, is: (item: unknown) => item is T): v is Record<string, T> {
  return isObject(v) && Object.values(v).every(is);
}

const isPoint = (v: unknown): v is Point => isObject(v) && isNumber(v.x) && isNumber(v.y);
const isWay = (v: unknown): v is Way => isObject(v) && isPoint(v.from) && isPoint(v.to);

function isConnection(v: unknown): v is Memory["connections"][0] {
  return isObject(v) && isString(v.id) && isNumber(v.a) && isNumber(v.b);
}

function isUnfoldedHub(v: unknown): v is UnfoldedHub {
  return isObject(v) && isNumber(v.hub) && isNumber(v.turn) && isPoint(v.card) && isListOf(v.out, isString) &&
    isRecordOf(v.madeWay, isWay) && typeof v.same === "boolean";
}
