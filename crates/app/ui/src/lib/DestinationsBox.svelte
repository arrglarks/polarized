<script lang="ts">
  // The Destinations list (spec #614 §6): how far each destination is from
  // where the routes start, and beside it the picked one's route (§7). It is
  // part of the main view, so Esc doesn't close it (B8). Its heading folds it
  // to one line (L1), and the route goes with the list. MapCorners places the
  // two over the map, among the notifications and the fold buttons; what is
  // too long for its place scrolls, and the heading stays.
  import { tick } from "svelte";
  import { commands, type Destinations } from "./bindings";
  import DestinationLine from "./DestinationLine.svelte";
  import { startText } from "./destinations";
  import { destinationsState } from "./destinationsState.svelte";
  import { firstOf } from "./focusFallback";
  import { keepFocusAfter, keepFocusInList } from "./leavingControl.svelte";
  import type { PickedRoute } from "./pickedRoute.svelte";
  import { pressesInOrder } from "./pressSteps";
  import RouteRibbon from "./RouteRibbon.svelte";
  import { nextPreference, preferenceText, PREFERENCE } from "./routeSettings";
  import { closesOnEsc, reportingRun } from "./sidePanel";
  import SystemSearch from "./SystemSearch.svelte";

  let {
    destinations,
    route,
    hasCard,
    onCentre,
    onError,
    boxHeight = $bindable(),
    ribbonHeight = $bindable(),
  }: {
    destinations: Destinations;
    route: PickedRoute;
    /** Whether the map can be centred on a system. */
    hasCard: (system: number) => boolean;
    /** Centres the map on a system, without selecting it. */
    onCentre: (system: number) => void;
    onError: (e: unknown) => void;
    /** How high the places of the two are, in px. */
    boxHeight: number;
    ribbonHeight: number;
  } = $props();
  const start = $derived(startText(destinations));
  const preference = $derived(preferenceText(destinations.preference));

  const preferencePresses = pressesInOrder(
    () => destinations.preference,
    commands.setRoutePreference,
    (e) => onError(e),
  );
  // Settings changes it too, so presses count from each push.
  $effect(() => {
    void destinations;
    preferencePresses.pushCame();
  });

  /** Folding takes away what may have focus, so the heading takes it, which a
   * click doesn't do in WebKit on macOS. */
  function pressHeading(event: MouseEvent & { currentTarget: HTMLButtonElement }) {
    event.currentTarget.focus();
    destinationsState.toggleFolded();
  }

  /** The link keeps focus, which a click doesn't give a button in WebKit on
   * macOS. */
  function pressPreference(event: MouseEvent & { currentTarget: HTMLButtonElement }) {
    event.currentTarget.focus();
    void preferencePresses.press(nextPreference);
  }

  const picked = $derived(route.line);
  /** Folded, the box keeps the pick but doesn't show its route. */
  const ribbonShown = $derived(picked !== null && !destinationsState.folded);

  // How high what stays and what scrolls would be, for the least height that
  // MapCorners leaves the box.
  let headHeight = $state(0);
  let bodyHeight = $state(0);

  let root = $state<HTMLElement>();
  let list = $state<HTMLElement>();
  let heading = $state<HTMLElement>();
  const inRibbon = (selector: string) => root?.querySelector<HTMLElement>(`.ribbon ${selector}`);

  /** Closes the ribbon, with focus on its line (B8). */
  function closeRibbon() {
    const line = list?.querySelector<HTMLElement>(`li[data-system="${picked?.system_id}"] > .line`);
    firstOf(() => line, () => heading).focus();
    void route.close();
  }

  const closeRoute = closesOnEsc(() => void route.close());

  const run = reportingRun((e) => onError(e));

  // "+" opens a search that adds a private destination (L8). It stays open
  // after a pick, for the next one.
  const ADD = "Add a private destination";
  let adding = $state(false);
  let addButton = $state<HTMLButtonElement>();
  let search = $state<HTMLElement>();

  async function toggleAdding() {
    if (adding) return stopAdding();
    adding = true;
    await tick();
    search?.querySelector("input")?.focus();
  }

  function stopAdding() {
    // First, so that focus isn't in the search as it goes.
    addButton?.focus();
    adding = false;
  }

  const searchKeydown = closesOnEsc(stopAdding);

  // To the same control of another line. Every line has a private icon, and
  // pressing it changes nothing for anyone else.
  keepFocusInList(
    () => destinations.list,
    () => list,
    (line, held) =>
      line.querySelector<HTMLElement>(held.closest(".line") ? ".line" : "button.private"),
    () => heading,
  );

  // What goes from the ribbon leaves focus to its ×, or if the ribbon goes
  // too, to the heading.
  const ribbonChanged = () => [destinations, route.shown];
  const ribbonOrHeading = firstOf(() => inRibbon("button.icon"), () => heading);
  keepFocusInList(ribbonChanged, () => inRibbon("ol"), () => null, () => ribbonOrHeading);
  keepFocusAfter(ribbonChanged, () => root?.querySelector(".ribbon"), () => ribbonOrHeading);
</script>

<div class="places" bind:this={root}>
  <div
    class="box-place"
    class:folded={destinationsState.folded}
    style:--head-height="{headHeight}px"
    style:--body-height="{bodyHeight}px"
    bind:offsetHeight={boxHeight}
  >
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <section
      class="box"
      aria-labelledby="destinations-heading"
      onkeydown={ribbonShown ? closeRoute : undefined}
    >
      <div class="head" bind:offsetHeight={headHeight}>
        <header>
          <!-- Its button takes focus when the last line goes (B8). -->
          <h2 id="destinations-heading">
            <button
              class="fold"
              aria-expanded={!destinationsState.folded}
              onclick={pressHeading}
              bind:this={heading}>Destinations</button
            >
          </h2>
          {#if !destinationsState.folded}
            <button
              class="link"
              aria-label="{PREFERENCE.label}: {preference}"
              title="Switch between shorter, safer and less secure routes"
              onclick={pressPreference}>{preference}</button
            >
            <button
              class="icon"
              aria-label={ADD}
              title={ADD}
              aria-expanded={adding}
              onclick={toggleAdding}
              bind:this={addButton}>+</button
            >
          {/if}
        </header>
        {#if adding && !destinationsState.folded}
          <!-- Esc that the search has no more use for closes it. -->
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="add" onkeydown={searchKeydown} bind:this={search}>
            <SystemSearch label={ADD} room={() => root?.parentElement} onPick={(hit) => run(() => commands.addPrivateDestination(hit.id))} />
          </div>
        {/if}
      </div>
      {#if !destinationsState.folded}
        <div class="body">
          <div bind:offsetHeight={bodyHeight}>
            {#if start !== null}<p>{start}</p>{/if}
            <ul bind:this={list}>
              {#each destinations.list as destination (destination.system_id)}
                <DestinationLine
                  {destination}
                  {destinations}
                  picked={destination.system_id === picked?.system_id}
                  onPress={() => route.press(destination.system_id)}
                  {onError}
                />
              {/each}
            </ul>
          </div>
        </div>
      {/if}
    </section>
  </div>
  <div class="ribbon-place" bind:offsetHeight={ribbonHeight}>
    {#if picked && ribbonShown}
      <RouteRibbon
        line={picked}
        start={destinations.start}
        {route}
        {hasCard}
        {onCentre}
        onClose={closeRibbon}
      />
    {/if}
  </div>
</div>

<style>
  /* Each has its own place in MapCorners' grid. */
  .places {
    display: contents;
  }

  section {
    pointer-events: auto;
    display: flex;
    flex-direction: column;
    width: 17rem;
    max-width: 100%;
    min-height: 0;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
    font-size: 0.867rem;
    /* No more than at 100%, so that large text has the width. */
    --side: min(0.6rem, 9px);
  }

  .head {
    flex: none;
  }

  header {
    display: flex;
    /* Only in a box narrowed by large text. */
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 0 0.6rem;
    padding-right: var(--side);
  }

  header .icon {
    padding-inline: min(0.4rem, 6px);
  }

  h2 {
    flex: 1 0 auto;
    max-width: 100%;
    margin: 0;
    font-size: inherit;
  }

  /* All of the heading's room, not only its word. */
  .fold {
    display: flex;
    gap: 0.25rem;
    width: 100%;
    padding: 0.35rem 0 0.35rem var(--side);
    border: none;
    background: none;
    font-weight: inherit;
    text-align: left;
  }

  .fold::before {
    content: "▾";
    /* Not read out: aria-expanded says it. */
    content: "▾" / "";
  }

  .fold[aria-expanded="false"]::before {
    transform: rotate(-90deg);
  }

  .add {
    padding: 0 var(--side) 0.4rem;
  }

  .body {
    min-height: 0;
    max-height: 24rem;
    /* Its end doesn't scroll what is behind it. */
    overscroll-behavior: contain;
    overflow: hidden auto;
  }

  p {
    margin: 0;
    padding: 0 var(--side) 0.4rem;
    color: var(--muted);
    overflow-wrap: break-word;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  ul:not(:empty) {
    padding-bottom: 0.3rem;
  }
</style>
