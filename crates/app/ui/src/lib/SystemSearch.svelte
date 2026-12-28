<script lang="ts">
  import { commands, type SystemHit } from "./bindings";
  import { SearchBox } from "./searchBox.svelte";
  import ClassTag from "./ClassTag.svelte";

  let {
    label,
    search: find = commands.searchSystems,
    quickPicks = false,
    room,
    onPick,
  }: {
    /** The field's label and placeholder; it names the verb, since the
     * hits don't (rule 31). */
    label: string;
    /** Finds the systems to offer for a query; any system by default. */
    search?: (query: string) => Promise<SystemHit[]>;
    /** Asks `search` with an empty query too, when the field gets focus,
     * for the systems it offers before anything is typed. */
    quickPicks?: boolean;
    /** What the hits can't show past: they go above the field when there is
     * more room there. Below it by default. */
    room?: () => HTMLElement | null | undefined;
    /** Called with the chosen system; the field clears and keeps focus. */
    onPick: (hit: SystemHit) => unknown;
  } = $props();

  const id = $props.id();
  const box = new SearchBox<SystemHit>(
    async (q) => (q.trim() === "" && !quickPicks ? [] : find(q)),
    (hit) => onPick(hit),
  );

  let root: HTMLElement;
  let list = $state<HTMLElement>();

  /** With the hits above the field, how much room they have there, in px. */
  let above = $state<number | null>(null);

  // Before they show, so that they don't jump.
  $effect.pre(() => {
    if (!box.expanded) return;
    const edges = room?.()?.getBoundingClientRect();
    if (!edges) return;
    const field = root.getBoundingClientRect();
    const over = field.top - edges.top;
    above = over > edges.bottom - field.bottom ? over : null;
  });

  // Keeps the active hit in sight as Up and Down move it.
  $effect(() => {
    list?.children[box.active]?.scrollIntoView({ block: "nearest" });
  });

  /** A press outside closes the list; one on a hit keeps focus in the field. */
  function pointerdown(event: PointerEvent) {
    if (!root.contains(event.target as Node)) box.close();
  }
</script>

<svelte:window onpointerdown={pointerdown} />

<div class="search" bind:this={root}>
  <input
    type="text"
    role="combobox"
    aria-label={label}
    aria-expanded={box.expanded}
    aria-controls="{id}-hits"
    aria-autocomplete="list"
    aria-activedescendant={box.expanded ? `${id}-hit-${box.active}` : undefined}
    placeholder={label}
    autocomplete="off"
    spellcheck="false"
    value={box.query}
    oninput={(e) => box.type(e.currentTarget.value)}
    onfocus={() => quickPicks && box.search()}
    onblur={() => box.close()}
    onkeydown={(e) => box.keydown(e)}
  />
  {#if box.expanded}
    <ul
      id="{id}-hits"
      class="options"
      class:above={above !== null}
      style:--room="{above}px"
      role="listbox"
      aria-label="Systems"
      bind:this={list}
    >
      {#each box.hits as hit, i (hit.id)}
        <!-- The field keeps focus and takes the keys (APG combobox), so a
             hit needs only the pointer; pressing it doesn't blur the field. -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="{id}-hit-{i}"
          class="option"
          role="option"
          aria-selected={i === box.active}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => box.pick(hit)}
        >
          <ClassTag cls={hit.class} />
          {hit.name}
          <span class="region">{hit.region ?? ""}</span>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .search {
    position: relative;
  }

  input {
    width: 100%;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  ul {
    position: absolute;
    z-index: 10;
    left: 0;
    right: 0;
    margin-top: 2px;
    background: var(--surface);
    max-height: min(18rem, 40vh);
    overflow-y: auto;
  }

  ul.above {
    bottom: 100%;
    margin-block: 0 2px;
    max-height: min(18rem, 40vh, var(--room) - 2px);
  }

  li.option {
    display: flex;
    flex-wrap: wrap;
    column-gap: 0.4rem;
  }

  li.option:hover {
    background: var(--bg);
  }

  .region {
    /* Beside the name while a word of it fits, else under it. */
    flex: 1 1 0;
    min-width: min-content;
    color: var(--muted);
  }
</style>
