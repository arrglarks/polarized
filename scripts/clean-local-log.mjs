#!/usr/bin/env node
// Cleans a real Local chat log, so that it can become a test fixture in this
// public repository.
//
//   scripts/clean-local-log.mjs LOG FOLDER     writes the cleaned log to FOLDER
//
// It keeps the header and the client's own lines, and only those in LINES
// below. They stay as they were byte for byte, except for:
//
// - the character's name and ID, which become invented ones, in the file's
//   name too;
// - J-codes, which become others, the same one for the same system;
// - the times, which are shifted so that the session starts at START.
//
// Systems with another name, such as Jita, and the time between two lines
// stay. Read the whole result before you commit it.

import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const SYSTEMS = new URL("../crates/sde/data/static.tsv", import.meta.url);

const LISTENER = "Test Pilot";
/** Greater than any character's. */
const CHARACTER_ID = "9999999999";
/** The same for every log, so that nobody can tell how far it was shifted. */
const START = "2026.01.01 12:00:00";

/** What the client may say in each language, by its sender. */
const LINES = new Map([
  [
    "EVE System",
    [
      /^Channel changed to Local ?[:：] ?(?<system>.+?)\*?$/d,
      /^Connection to chat server lost$/,
      /^Reconnected to chat server$/,
    ],
  ],
  ["EVE-System", [/^Chatkanal geändert zu Lokal ?[:：] ?(?<system>.+?)\*?$/d]],
  // Not confirmed by a real log of ours, from here on.
  ["Système EVE", [/^Canal changé en Local ?[:：] ?(?<system>.+?)\*?$/d]],
  ["Sistema EVE", [/^El canal ha cambiado a Local ?[:：] ?(?<system>.+?)\*?\.?$/d]],
  ["Система EVE", [/^Канал изменен на Локальный ?[:：] ?(?<system>.+?)\*?$/d]],
  ["EVE系统", [/^频道更换为本地 ?[:：] ?(?<system>.+?)\*?$/d]],
  [
    "EVE システム",
    [
      /^チャンネル名が ?ローカル ?[:：] ?(?<system>.+?)\*? ?に変更されました$/d,
      /^変更後のチャンネル名 ?[:：] ?ローカル ?[:：] ?(?<system>.+?)\*?$/d,
    ],
  ],
  [
    "이브 시스템",
    [
      /^지역 ?[:：] ?(?<system>.+?)\*? ?채널로 변경$/d,
      /^채널 이름 변경됨 ?[:：] ?지역 ?[:：] ?(?<system>.+?)\*?$/d,
    ],
  ],
]);

/** What the client calls a system it doesn't name, in each language. */
const UNKNOWN = ["Unknown", "Unbekannt", "Inconnu", "Desconocido", "Неизвестно", "未知", "不明", "알 수 없음"];

const J_CODE = /^J\d{6}$/;
const HEADER_FIELD = /^( *(Channel ID|Channel Name|Listener|Session started): *)(.*?)( *\r?\n)$/;
const MESSAGE = /^(\ufeff\[ )(\d{4}\.\d\d\.\d\d \d\d:\d\d:\d\d)( \] (.+?) > )(.*)(\r\n)$/;

/** The system names in `crates/sde/data/static.tsv`, whose format its crate documents. */
export function systemsIn(tsv) {
  const names = new Set(UNKNOWN);
  const jCodes = [];
  for (const line of tsv.split("\n")) {
    const [record, , name, , , , , , ...translated] = line.split("\t");
    if (record !== "s") continue;
    for (const each of [name, ...translated]) if (each) names.add(plainSpaces(each));
    if (J_CODE.test(name)) jCodes.push(name);
  }
  return { names, jCodes };
}

/**
 * The log `bytes`, whose file is called `name`, without anything that tells
 * whose it is. `kept` counts its messages; `unknown` has the numbers of the
 * lines that seem to be the client's but aren't in {@link LINES}.
 */
export function clean(bytes, name, systems) {
  const file = name.match(/^(.+)_(\d{8})_(\d{6})_\d+\.txt$/);
  if (!file) throw new Error("the file isn't named like a chat log with a character's ID");
  // Every unit is kept as it is, byte order marks included.
  const log = bytes.toString("utf16le");
  const lines = log.split(/(?<=\n)/);
  const messages = lines.findIndex((line) => line.startsWith("\ufeff[ "));
  const headerLines = messages === -1 ? lines : lines.slice(0, messages);

  const header = headerLines.map((line, i) => {
    const field = line.match(HEADER_FIELD);
    if (!field && !/^[\s-]*$/.test(line)) throw new Error(`line ${i + 1} of the header isn't one this script knows`);
    return field ?? [line];
  });
  const value = (key) => {
    const found = header.filter((field) => field[2] === key);
    if (found.length !== 1) throw new Error(`the header doesn't have one ${key}`);
    return found[0][3];
  };
  value("Listener");
  if (value("Channel ID") !== "local") throw new Error("the log isn't from the Local channel");
  const shift = seconds(START) - seconds(value("Session started"));
  const shifted = (time) => eveTime(seconds(time) + shift);

  const cleaned = header.map(([line, before, key, value, after]) => {
    if (key === "Listener") return before + LISTENER + after;
    if (key === "Session started") return before + shifted(value) + after;
    return line;
  });

  // Not the log's own J-codes, so that none of them is in the result.
  const own = new Set(log.match(/J\d{6}/g));
  const spare = systems.jCodes.filter((code) => !own.has(code));
  const swapped = new Map();
  const swap = (system) => {
    if (!J_CODE.test(system)) return system;
    if (!swapped.has(system)) swapped.set(system, spare[swapped.size]);
    return swapped.get(system);
  };

  const unknown = [];
  let kept = 0;
  for (const [i, line] of lines.entries()) {
    if (i < headerLines.length) continue;
    const [, mark, time, sender, by, text, end] = line.match(MESSAGE) ?? [];
    const allowed = LINES.get(by);
    if (!allowed) continue;
    const match = allowed.map((pattern) => text.match(pattern)).find(Boolean);
    const system = match?.groups?.system;
    if (!match || (system && !systems.names.has(plainSpaces(system)))) {
      unknown.push(i + 1);
      continue;
    }
    let words = text;
    if (system) {
      const [from, to] = match.indices.groups.system;
      words = text.slice(0, from) + swap(system) + text.slice(to);
    }
    cleaned.push(mark + shifted(time) + sender + words + end);
    kept += 1;
  }

  const [, channel, date, clock] = file;
  const started = shifted(`${date.replace(/(....)(..)(..)/, "$1.$2.$3")} ${clock.replace(/(..)(..)(..)/, "$1:$2:$3")}`);
  return {
    name: `${channel}_${started.replace(/[.:]/g, "").replace(" ", "_")}_${CHARACTER_ID}.txt`,
    bytes: Buffer.from(cleaned.join(""), "utf16le"),
    kept,
    unknown,
  };
}

/** A name can have a no-break space, such as `Wächter MZ`. */
function plainSpaces(name) {
  return name.replaceAll("\u00a0", " ");
}

/** `2026.08.27 19:25:21` in seconds. */
function seconds(time) {
  const at = Date.parse(`${time.replaceAll(".", "-").replace(" ", "T")}Z`) / 1000;
  if (Number.isNaN(at)) throw new Error("a time isn't written as the client writes it");
  return at;
}

/** The reverse of {@link seconds}. */
function eveTime(at) {
  return new Date(at * 1000).toISOString().slice(0, 19).replaceAll("-", ".").replace("T", " ");
}

function main([log, folder]) {
  if (!folder) {
    console.error("usage: scripts/clean-local-log.mjs LOG FOLDER");
    process.exit(2);
  }
  const systems = systemsIn(readFileSync(fileURLToPath(SYSTEMS), "utf8"));
  const { name, bytes, kept, unknown } = clean(readFileSync(log), basename(log), systems);
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, name), bytes, { flag: "wx" });
  console.log(`${name}: ${kept} lines of the client kept.`);
  if (unknown.length > 0) {
    console.log(`Left out ${unknown.length} that seem to be the client's but aren't in the script's list: line ${unknown.join(", ")}.`);
  }
  console.log("Read the whole file before you commit it.");
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    console.error(`clean-local-log: ${error.message}`);
    process.exit(1);
  }
}
