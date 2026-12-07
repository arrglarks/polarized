<script lang="ts">
  import { onMount } from "svelte";
  import { events, type Notice } from "./bindings";
  import { mapsLinkedText } from "./characters";

  type Shown = { id: number; text: string };

  let shown = $state<Shown[]>([]);
  let next = 0;

  function text(notice: Notice): string {
    switch (notice.kind) {
      case "BackgroundFailure":
        return notice.message;
      case "MapsLinked":
        return mapsLinkedText(notice.character, notice.maps);
    }
  }

  /** Shows a notice; the app can also call this for its own failures. */
  export function show(message: string) {
    shown = [...shown, { id: next++, text: message }];
  }

  function dismiss(id: number) {
    shown = shown.filter((n) => n.id !== id);
  }

  // Notices are one-off events, not a topic: there is nothing to `get`.
  onMount(() => {
    let stop: (() => void) | undefined;
    let stopped = false;
    events.notice
      .listen(({ payload }) => show(text(payload)))
      .then((unlisten) => (stopped ? unlisten() : (stop = unlisten)));
    return () => {
      stopped = true;
      stop?.();
    };
  });
</script>

<ul class="notices" aria-live="polite">
  {#each shown as notice (notice.id)}
    <li>
      <span>{notice.text}</span>
      <button onclick={() => dismiss(notice.id)} aria-label="Dismiss">×</button>
    </li>
  {/each}
</ul>

<style>
  .notices {
    position: fixed;
    right: 1rem;
    bottom: 1rem;
    display: grid;
    gap: 0.5rem;
    margin: 0;
    padding: 0;
    list-style: none;
    max-width: min(28rem, calc(100vw - 2rem));
  }

  li {
    display: flex;
    align-items: start;
    gap: 0.75rem;
    padding: 0.6rem 0.8rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--danger);
    border-radius: 6px;
    background: var(--surface);
  }

  span {
    flex: 1;
  }

  button {
    border: none;
    padding: 0 0.25rem;
    background: none;
  }
</style>
