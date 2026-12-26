<script lang="ts">
  // Draws the window's notices (`noticeList.svelte.ts`) where it is placed: in
  // the map area's stack of notifications, between the signature prompts and
  // the undo toast, or in a corner of the window when no map shows. Its container
  // positions it.
  import { tick } from "svelte";
    import { errorMessage } from "./errors";
  import { canvas, FocusFallback } from "./focusFallback";
  import { notices, type Shown, type Standing } from "./noticeList.svelte";

  let list = $state<HTMLUListElement>();
  const fallback = new FocusFallback();

  /** Plans where focus goes if `item` has it as it leaves (rule 21): the
   * next notice's ×, the previous one's, or else the canvas. */
  function leaving(item: HTMLElement) {
    const dismissOf = (li: Element | null) => li?.querySelector<HTMLElement>("button.icon") ?? null;
    fallback.leaving(item, {
      next: dismissOf(item.nextElementSibling),
      previous: dismissOf(item.previousElementSibling),
      openerContainer: canvas(),
    });
  }

  async function dismiss({ id, standing }: Shown) {
    const item = list?.querySelector<HTMLElement>(`[data-notice="${id}"]`);
    if (item) leaving(item);
    if (standing) {
      // Rust remembers it, then takes the notice away through the topic.
      if (!(await run(standing.dismiss))) fallback.cancel();
      return;
    }
    notices.dismiss(id);
    await tick();
    fallback.settle();
  }

  /** Runs `command`, and says whether it succeeded. Its failure is a notice
   * of its own. */
  async function run(command: () => Promise<unknown>): Promise<boolean> {
    try {
      await command();
      return true;
    } catch (e) {
      notices.show(errorMessage(e));
      return false;
    }
  }

  /** A notice's button was pressed. It takes focus, which a click doesn't
   * give a button in WebKit on macOS, so that focus moves on from there if
   * the notice goes. */
  function act(button: HTMLButtonElement, standing: Standing) {
    button.focus();
    void run(standing.act);
  }

  // Good news goes by itself, and a standing notice when Rust says so: if it
  // had focus, focus moves on too.
  $effect.pre(() => {
    void notices.shown;
    const active = document.activeElement;
    const item = [...(list?.children ?? [])].find((li) => li.contains(active));
    if (item instanceof HTMLElement) leaving(item);
  });
  $effect(() => {
    void notices.shown;
    fallback.settle();
  });
</script>

<ul class="notices" aria-live="polite" bind:this={list}>
  {#each notices.shown as notice (notice.id)}
    <li class:info={notice.info} data-notice={notice.id}>
      <span>
        {notice.text}
        {#if notice.standing}
          {@const standing = notice.standing}
          <button class="link" onclick={(e) => act(e.currentTarget, standing)}>
            {standing.label}
          </button>
        {/if}
      </span>
      <button class="icon" onclick={() => dismiss(notice)} aria-label="Dismiss">×</button>
    </li>
  {/each}
</ul>

<style>
  .notices {
    display: grid;
    gap: 0.5rem;
    margin: 0;
    padding: 0;
    list-style: none;
    width: min(28rem, 100%);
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
    /* A folder's path can be one long word. */
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
