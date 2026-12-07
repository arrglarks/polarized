/**
 * Subscribing to a state topic (ADR 0008).
 *
 * Every push carries the topic's whole value and replaces the last one. A
 * component listens first and only then calls the topic's `get_*` command, so
 * it can't miss a change made in between. If a push arrives while `get_*` is
 * still in flight, the push is at least as new, so `get_*`'s answer is dropped.
 *
 * ```ts
 * onMount(() => subscribe(events.maps, commands.getMaps, (v) => (maps = v)));
 * ```
 */

/** The part of a generated `events.x` accessor that `subscribe` uses. */
export interface TopicEvent<T> {
  listen(cb: (event: { payload: T }) => void): Promise<() => void>;
}

/**
 * Calls `onValue` with the topic's current value and then with every push.
 * Returns a function that stops the subscription (safe to call at any time).
 */
export function subscribe<T>(
  event: TopicEvent<T>,
  get: () => Promise<T>,
  onValue: (value: T) => void,
  onError: (error: unknown) => void = console.error,
): () => void {
  let stopped = false;
  let pushed = false;
  let unlisten: (() => void) | undefined;

  event
    .listen(({ payload }) => {
      if (stopped) return;
      pushed = true;
      onValue(payload);
    })
    .then(
      async (stop) => {
        if (stopped) {
          stop();
          return;
        }
        unlisten = stop;
        try {
          const value = await get();
          if (!stopped && !pushed) onValue(value);
        } catch (e) {
          if (!stopped) onError(e);
        }
      },
      (e) => {
        if (!stopped) onError(e);
      },
    );

  return () => {
    stopped = true;
    unlisten?.();
  };
}
