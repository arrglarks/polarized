<script lang="ts">
  import { onMount } from "svelte";
  import { events, type Notice } from "./bindings";
  import { noticeText } from "./paste";

  type Shown = { id: number; text: string; info: boolean };

  let shown = $state<Shown[]>([]);
  let next = 0;

  /** How long good news stays up. */
  const INFO_MS = 6000;

  /** Shows a notice; the app can also call this for its own failures. */
  export function show(message: string, info = false) {
    shown = [...shown, { id: next++, text: message, info }];
    // Good news goes away by itself; problems stay until dismissed.
    if (info) {
      const id = next - 1;
      setTimeout(() => dismiss(id), INFO_MS);
    }
  }

  function received(notice: Notice) {
    // The undo toast shows these.
    if (notice.kind === "Removed") return;
    show(noticeText(notice), notice.kind === "PasteAccepted");
  }

  function dismiss(id: number) {
    shown = shown.filter((n) => n.id !== id);
  }

  // Notices are one-off events, not a topic: there is nothing to `get`.
  onMount(() => {
    let stop: (() => void) | undefined;
    let stopped = false;
    events.notice
      .listen(({ payload }) => received(payload))
      .then((unlisten) => (stopped ? unlisten() : (stop = unlisten)));
    return () => {
      stopped = true;
      stop?.();
    };
  });
</script>

<ul class="notices" aria-live="polite">
  {#each shown as notice (notice.id)}
    <li class:info={notice.info}>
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

  li.info {
    border-left-color: var(--accent);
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
