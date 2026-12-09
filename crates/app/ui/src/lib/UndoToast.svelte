<script lang="ts">
  // The undo toast after a cascade removal this installation confirmed
  // (#84 §7). Shows for about 15 s, held while the pointer is over it. Only
  // the latest removal can be undone, so a newer one replaces the toast, and
  // switching maps closes it (Rust drops the record then too). Closing it
  // without Undo, by timing out or its ×, tells Rust to drop the record.
  import { onMount } from "svelte";
  import { commands, events, type MapId, type Notice } from "./bindings";
  import { errorMessage } from "./errors";
  import { holdTimer, removedText, UNDO_MS, type HoldTimer } from "./undo";

  type Removed = Extract<Notice, { kind: "Removed" }>;

  let { activeMap, onError }: { activeMap: MapId | null; onError: (message: string) => void } =
    $props();

  let shown = $state.raw<Removed | null>(null);
  let timer: HoldTimer | null = null;

  function open(notice: Removed) {
    timer?.stop();
    shown = notice;
    timer = holdTimer(UNDO_MS, dismiss);
  }

  function close() {
    timer?.stop();
    timer = null;
    shown = null;
  }

  /** Closes the toast and runs `command` with the removal it showed. */
  async function closeWith(command: (mapId: MapId, token: number) => Promise<null>) {
    const removed = shown;
    close();
    if (removed === null) return;
    try {
      await command(removed.map_id, removed.token);
    } catch (e) {
      onError(errorMessage(e));
    }
  }

  const undo = () => closeWith(commands.undoRemoval);
  const dismiss = () => closeWith(commands.forgetUndo);

  $effect(() => {
    if (shown && shown.map_id !== activeMap) close();
  });

  onMount(() => {
    let stop: (() => void) | undefined;
    let stopped = false;
    events.notice
      .listen(({ payload }) => {
        if (payload.kind === "Removed") open(payload);
      })
      .then((unlisten) => (stopped ? unlisten() : (stop = unlisten)));
    return () => {
      stopped = true;
      stop?.();
      timer?.stop();
    };
  });
</script>

{#if shown}
  <div
    class="toast"
    role="status"
    aria-live="polite"
    onmouseenter={() => timer?.hold()}
    onmouseleave={() => timer?.release()}
  >
    <span>{removedText(shown)}</span>
    <button onclick={undo}>Undo</button>
    <button class="close" onclick={dismiss} aria-label="Dismiss">×</button>
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    left: 50%;
    bottom: 1rem;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.6rem 0.8rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    border-radius: 6px;
    background: var(--surface);
    max-width: min(28rem, calc(100vw - 2rem));
  }

  span {
    flex: 1;
  }

  .close {
    border: none;
    padding: 0 0.25rem;
    background: none;
  }
</style>
