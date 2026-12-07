import { describe, expect, test } from "vitest";
import { subscribe, type TopicEvent } from "./topic";

/** A fake topic event: `push` delivers to whoever is listening. */
function fakeEvent<T>() {
  const listeners = new Set<(e: { payload: T }) => void>();
  let resolveListen: (() => void) | undefined;
  let listenGate: Promise<void> = Promise.resolve();
  const event: TopicEvent<T> & {
    push(v: T): void;
    holdListen(): void;
    releaseListen(): void;
    listening(): number;
  } = {
    async listen(cb) {
      await listenGate;
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
    push(v) {
      for (const cb of listeners) cb({ payload: v });
    },
    holdListen() {
      listenGate = new Promise((r) => (resolveListen = r));
    },
    releaseListen() {
      resolveListen?.();
    },
    listening: () => listeners.size,
  };
  return event;
}

/** A `get_*` call the test answers by hand. */
function deferredGet<T>() {
  const calls: ((v: T) => void)[] = [];
  const get = () => new Promise<T>((r) => calls.push(r));
  return { get, calls };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

describe("subscribe", () => {
  test("listens before calling get, then shows get's value", async () => {
    const event = fakeEvent<string>();
    event.holdListen();
    const { get, calls } = deferredGet<string>();
    const seen: string[] = [];

    subscribe(event, get, (v) => seen.push(v));
    await tick();
    expect(calls).toHaveLength(0);

    event.releaseListen();
    await tick();
    expect(event.listening()).toBe(1);
    expect(calls).toHaveLength(1);
    calls[0]("current");
    await tick();
    expect(seen).toEqual(["current"]);
  });

  test("a push that arrives while get is in flight wins over get's answer", async () => {
    const event = fakeEvent<string>();
    const { get, calls } = deferredGet<string>();
    const seen: string[] = [];

    subscribe(event, get, (v) => seen.push(v));
    await tick();
    event.push("pushed");
    calls[0]("older answer");
    await tick();

    expect(seen).toEqual(["pushed"]);
  });

  test("every later push replaces the value", async () => {
    const event = fakeEvent<number>();
    const seen: number[] = [];

    subscribe(event, async () => 1, (v) => seen.push(v));
    await tick();
    event.push(2);
    event.push(3);

    expect(seen).toEqual([1, 2, 3]);
  });

  test("unsubscribing stops pushes, even before listening has started", async () => {
    const event = fakeEvent<number>();
    event.holdListen();
    const seen: number[] = [];

    const stop = subscribe(event, async () => 1, (v) => seen.push(v));
    stop();
    event.releaseListen();
    await tick();
    event.push(2);

    expect(seen).toEqual([]);
    expect(event.listening()).toBe(0);
  });

  test("a failed get is reported and later pushes still arrive", async () => {
    const event = fakeEvent<number>();
    const seen: number[] = [];
    const errors: unknown[] = [];

    subscribe(
      event,
      async () => {
        throw new Error("no");
      },
      (v) => seen.push(v),
      (e) => errors.push(e),
    );
    await tick();
    event.push(5);

    expect(errors).toHaveLength(1);
    expect(seen).toEqual([5]);
  });
});
