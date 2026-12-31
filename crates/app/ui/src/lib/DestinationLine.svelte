<script lang="ts">
  // One destination (L4): how far it is, its name, the unwanted space on the
  // way, and why it is on the list. What a pointer shows as colours and
  // short counts is read out in words. Pressing it picks it, or ends its
  // pick (B1).
  import { commands, type Destination, type Destinations } from "./bindings";
  import ClassTag from "./ClassTag.svelte";
  import { classColour } from "./classColour";
  import {
    lineParts,
    lineText,
    mapWideIcon,
    mapWideToggleText,
    privateToggleText,
  } from "./destinations";
  import { keepFocusWhenHidden } from "./leavingControl.svelte";
  import { reportingRun } from "./sidePanel";

  let {
    destination,
    destinations,
    picked,
    onPress,
    onError,
  }: {
    destination: Destination;
    destinations: Destinations;
    /** Whether its route is shown. */
    picked: boolean;
    onPress: () => void;
    onError: (e: unknown) => void;
  } = $props();
  const parts = $derived(lineParts(destination, destinations));
  const privateToggle = $derived(privateToggleText(destination));
  const mapWide = $derived(mapWideIcon(destination, destinations));
  const mapWideToggle = $derived(mapWideToggleText(destination));
  const run = reportingRun((e) => onError(e));

  // The map-wide button goes when this member may no longer edit them, or the
  // system becomes a home. The private one is always there.
  let mapWideButton = $state<HTMLButtonElement>();
  let privateButton: HTMLButtonElement;
  keepFocusWhenHidden(
    () => mapWide === "button",
    () => mapWideButton,
    () => privateButton,
  );

  /** Puts it on every member's list or takes it off, with an undo as for a
   * private one. */
  function toggleMapWide() {
    const { system_id, map_wide } = destination;
    const { map_id } = destinations;
    if (map_id === null) return;
    void run(() =>
      map_wide
        ? commands.removeMapDestination(map_id, system_id, true)
        : commands.addMapDestination(map_id, system_id),
    );
  }

  /** Puts it on this installation's own list or takes it off. If the line
   * goes with that, Rust offers an undo. */
  function togglePrivate() {
    const { system_id, private: isPrivate } = destination;
    void run(() =>
      isPrivate
        ? commands.removePrivateDestination(system_id, true)
        : commands.addPrivateDestination(system_id),
    );
  }
</script>

{#snippet users()}
  <!-- Lucide's users. -->
  <svg viewBox="0 0 24 24" aria-hidden="true">
    <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
    <path d="M16 3.128a4 4 0 0 1 0 7.744" />
    <path d="M22 21v-2a4 4 0 0 0-3-3.87" />
    <circle cx="9" cy="7" r="4" />
  </svg>
{/snippet}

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
      <span class="name" class:showing={destination.showing} title={destination.system_name}>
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
    {#if mapWide === "button"}
      <button
        class="icon map-wide"
        class:on={destination.map_wide}
        aria-label={mapWideToggle}
        title={mapWideToggle}
        onclick={toggleMapWide}
        bind:this={mapWideButton}>{@render users()}</button
      >
    {:else if mapWide === "mark"}
      <span class="mark" role="img" aria-label="Map-wide destination" title="Map-wide destination"
        >{@render users()}</span
      >
    {/if}
    <button
      class="icon private"
      class:on={destination.private}
      aria-label={privateToggle}
      title={privateToggle}
      onclick={togglePrivate}
      bind:this={privateButton}
    >
      <!-- Lucide's user: filled while it is on the list. -->
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d="M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2" />
        <circle cx="12" cy="7" r="4" />
      </svg>
    </button>
  </div>
</li>

<style>
  li {
    display: flex;
    align-items: center;
    /* On Linux the list's scrollbar takes the presses on this much of it. */
    padding-right: max(0.4rem, 17px);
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
    padding: 0.15rem 0.4rem 0.15rem var(--side);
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

  .name.showing {
    font-weight: 700;
  }

  .label {
    color: var(--accent);
    font-weight: 400;
  }

  .note {
    color: var(--muted);
    text-align: right;
  }

  .sorts {
    display: flex;
    align-items: center;
    gap: 0.15rem;
    color: var(--muted);
    line-height: 1;
  }

  .sorts button {
    padding: 0.2rem;
    color: inherit;
  }

  .sorts button.on {
    color: var(--accent);
  }

  svg {
    display: block;
    width: 0.95rem;
    height: 0.95rem;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .on svg,
  .mark svg {
    fill: currentColor;
  }

  /* As large as the button it is in place of. */
  .mark {
    padding: 0.2rem;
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
