<script lang="ts">
  // One destination (L4): how far it is, its name, the unwanted space on the
  // way, and why it is on the list. What a pointer shows as colours and
  // short counts is read out in words. Pressing it picks it, or ends its
  // pick (B1).
  import type { Destination, Destinations } from "./bindings";
  import ClassTag from "./ClassTag.svelte";
  import { classColour } from "./classColour";
  import { lineParts, lineText } from "./destinations";

  let {
    destination,
    destinations,
    picked,
    onPress,
  }: {
    destination: Destination;
    destinations: Destinations;
    /** Whether its route is shown. */
    picked: boolean;
    onPress: () => void;
  } = $props();
  const parts = $derived(lineParts(destination, destinations));
</script>

<li data-system={destination.system_id} class:picked>
  <button
    class="line"
    aria-expanded={picked}
    onclick={(event) => {
      // WebKit doesn't focus a clicked button: Esc then closes the route.
      event.currentTarget.focus();
      onPress();
    }}
  >
    <span class="visually-hidden">{lineText(destination, destinations)}</span>
    <span class="shown" aria-hidden="true">
      {#if parts.main !== null}
        <span
          class="jumps"
          style:--bar={parts.worst === null ? "transparent" : classColour(parts.worst)}
          >{parts.main}</span
        >
      {/if}
      {#if parts.doubtful !== null}
        <span class="doubtful" title="Through a doubtful connection">⚠ {parts.doubtful}</span>
      {/if}
      <span class="name" class:on-map={destination.on_map} title={destination.system_name}>
        {destination.system_name}
        {#if destination.label}<span class="label">{destination.label}</span>{/if}
      </span>
      {#each parts.counts as count (count.cls)}
        <ClassTag cls={count.cls} text={count.text} title={count.words} />
      {/each}
      {#if parts.note !== null}<span class="note">{parts.note}</span>{/if}
    </span>
  </button>
  <!-- Beside the line, not in it: what the line does when it is pressed is
       not what these do. -->
  <div class="sorts">
    {#if destination.home}<span role="img" aria-label="Home" title="Home">⌂</span>{/if}
  </div>
</li>

<style>
  li {
    display: flex;
    align-items: center;
    padding-right: 0.6rem;
  }

  li:hover {
    background: var(--bg);
  }

  li.picked {
    background: color-mix(in srgb, var(--accent) 18%, var(--surface));
  }

  .line {
    /* What is visually hidden in it scrolls with it. */
    position: relative;
    flex: 1;
    min-width: 0;
    padding: 0.15rem 0.4rem 0.15rem 0.6rem;
    border: none;
    background: none;
    text-align: left;
  }

  /* Inside the line, as the list cuts off what is outside it. */
  .line:focus-visible {
    outline-offset: -2px;
  }

  .shown {
    display: flex;
    /* Only in a box narrowed by large text: what follows the name goes below
       it rather than leave the name no room. */
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 0 0.35rem;
  }

  .jumps {
    display: flex;
    align-items: center;
    align-self: stretch;
    justify-content: flex-end;
    min-width: 1.75rem;
    border-left: 4px solid var(--bar);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .doubtful {
    color: var(--eol-4h);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .name {
    flex: 1 1 3rem;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name.on-map {
    font-weight: 700;
  }

  .label {
    color: var(--accent);
    font-weight: 400;
  }

  .note {
    color: var(--muted);
    white-space: nowrap;
  }

  .sorts {
    display: flex;
    gap: 0.15rem;
    color: var(--muted);
    line-height: 1;
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
