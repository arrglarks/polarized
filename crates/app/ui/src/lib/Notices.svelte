<script lang="ts">
  import { onMount, tick } from "svelte";
  import { events, type Notice } from "./bindings";
  import { canvas, FocusFallback } from "./focusFallback";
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
    if (notice.kind === "Undoable") return;
    show(noticeText(notice), notice.kind === "PasteAccepted");
  }

  let list: HTMLUListElement;
  const fallback = new FocusFallback();

  /**
   * Takes notice `id` away. If it had focus, focus goes to the next
   * notice's ×, the previous one's, or else the canvas (rule 21).
   */
  async function dismiss(id: number) {
    const item = list.querySelector<HTMLElement>(`[data-notice="${id}"]`);
    if (item) {
      const dismissOf = (li: Element | null) => li?.querySelector<HTMLElement>("button") ?? null;
      fallback.leaving(item, {
        next: dismissOf(item.nextElementSibling),
        previous: dismissOf(item.previousElementSibling),
        openerContainer: canvas(),
      });
    }
    shown = shown.filter((n) => n.id !== id);
    await tick();
    fallback.settle();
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

<ul class="notices" aria-live="polite" bind:this={list}>
  {#each shown as notice (notice.id)}
    <li class:info={notice.info} data-notice={notice.id}>
      <span>{notice.text}</span>
      <button class="icon" onclick={() => dismiss(notice.id)} aria-label="Dismiss">×</button>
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
</style>
