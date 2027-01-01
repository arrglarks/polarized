import { expect, test } from "vitest";
import type { OnScreen } from "./bindings";
import { OnScreenReport } from "./onScreen";

const JITA: OnScreen = { panel: { kind: "System", system_id: 30000142 }, route: null };
const C1: OnScreen = { panel: { kind: "Connection", connection_id: "c1" }, route: null };
const NOTHING: OnScreen = { panel: null, route: null };
const ROUTE: OnScreen = { panel: null, route: "Main" };

/** Lets everything that is only waiting for its turn run. */
const settled = () => new Promise((resolve) => setTimeout(resolve));

/** Reports to a Rust that answers with `answer`. */
function setUp(answer: () => Promise<unknown> = async () => null) {
  const told: OnScreen[] = [];
  const errors: unknown[] = [];
  const rust = { answer };
  const report = new OnScreenReport(
    (_mapId, onScreen) => {
      told.push(onScreen);
      return rust.answer();
    },
    (e) => errors.push(e),
  );
  return { report, rust, told, errors };
}

test("Rust hears of what is on screen first, also if that is nothing, and then of each change", async () => {
  const { report, told } = setUp();
  report.now("map", NOTHING);
  await settled();
  expect(told).toEqual([NOTHING]);
  const same = { ...JITA, panel: { ...JITA.panel! } };
  for (const now of [{ ...NOTHING }, JITA, same, C1, ROUTE]) report.now("map", now);
  await settled();
  expect(told).toEqual([NOTHING, JITA, C1, ROUTE]);
});

test("a change waits for the answer to the one before, as Rust can finish them in any order", async () => {
  let accept!: () => void;
  const { report, rust, told } = setUp(() => new Promise<void>((resolve) => (accept = resolve)));
  report.now("map", JITA);
  report.now("map", NOTHING);
  await settled();
  expect(told).toEqual([JITA]);
  rust.answer = async () => null;
  accept();
  await settled();
  expect(told).toEqual([JITA, NOTHING]);
});

test("a refused one is reported and doesn't hold up the next", async () => {
  const { report, rust, told, errors } = setUp(() => Promise.reject("unknown map"));
  report.now("map", JITA);
  await settled();
  expect(errors).toEqual(["unknown map"]);
  rust.answer = async () => null;
  report.now("map", NOTHING);
  await settled();
  expect(told).toEqual([JITA, NOTHING]);
  expect(errors).toHaveLength(1);
});
