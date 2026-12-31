/**
 * The file a map's last picture in the web layout is kept in (#688 D30), as
 * text: Rust stores it without reading it (D31).
 */
import type { Point } from "./picture";
import { compare } from "./web/cards";
import type { UnfoldedHub, Way } from "./web/hubs";
import type { GoneCard, Memory, Remembered } from "./web/memory";

/**
 * Raise it when a file of the format before would be read wrongly, or a file
 * of this one by an older app. A newer file counts as none. Version 1 had
 * nothing about what has gone from view, nor when a connection was first seen.
 */
const VERSION = 2;

/** Of the cards that have gone from view, how many are saved: those that went last (#745 D44). */
const MOST_GONE = 1000;

/**
 * What the next picture goes on from after a restart. Of the connections that
 * have gone, only those that a saved card left with are in it. Lines and labels
 * follow from the rest.
 */
export function textToSave({ cards, connections, unfolded, removed }: Remembered): string {
  const last = Object.entries(removed.cards).sort(([, p], [, q]) => q.went - p.went).slice(0, MOST_GONE);
  return JSON.stringify({ version: VERSION, cards, connections, unfolded, gone: Object.fromEntries(last) });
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
  if (!isObject(file) || (file.version !== VERSION && file.version !== 1)) return null;
  const { cards, connections, unfolded } = file;
  const gone = file.version === 1 ? {} : file.gone;
  // Checked to the last field: the worker would fail on a wrong one with every
  // change of the map, and the map would show as a tree.
  if (!isRecordOf(cards, isPoint) || !isListOf(connections, isConnection) || !isListOf(unfolded, isUnfoldedHub) ||
    !isRecordOf(gone, isGoneCard)) {
    return null;
  }
  const left = [...new Set(Object.values(gone).flatMap((card) => card.connections))].sort(compare);
  return { cards, connections, unfolded, removed: { connections: left, cards: gone } };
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
  return isObject(v) && isString(v.id) && isNumber(v.a) && isNumber(v.b) &&
    (v.first_seen === undefined || isNumber(v.first_seen));
}

function isGoneCard(v: unknown): v is GoneCard {
  return isPoint(v) && "connections" in v && isListOf(v.connections, isString) && "went" in v && isNumber(v.went);
}

function isUnfoldedHub(v: unknown): v is UnfoldedHub {
  return isObject(v) && isNumber(v.hub) && isNumber(v.turn) && isPoint(v.card) && isListOf(v.out, isString) &&
    isRecordOf(v.madeWay, isWay) && typeof v.same === "boolean";
}
