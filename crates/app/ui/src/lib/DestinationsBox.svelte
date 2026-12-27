<script lang="ts">
  // The Destinations list (spec #614 §6): how far each destination is from
  // where the routes start, and beside it the picked one's route (§7). It is
  // part of the main view, so Esc doesn't close it (B8). Its place over the
  // map is MapView's to give; a list too long for that scrolls, and the rest
  // of the box stays.
  import { tick } from "svelte";
  import { commands, type Destinations } from "./bindings";
  import DestinationLine from "./DestinationLine.svelte";
  import { startText } from "./destinations";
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
  }: {
    destinations: Destinations;
    route: PickedRoute;
    /** Whether the map can be centred on a system. */
    hasCard: (system: number) => boolean;
    /** Centres the map on a system, without selecting it. */
    onCentre: (system: number) => void;
    onError: (e: unknown) => void;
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

  /** The link keeps focus, which a click doesn't give a button in WebKit on
   * macOS. */
  function pressPreference(event: MouseEvent & { currentTarget: HTMLButtonElement }) {
    event.currentTarget.focus();
    void preferencePresses.press(nextPreference);
  }

  const picked = $derived(route.line);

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
  let addButton: HTMLButtonElement;
  let search = $state<HTMLElement>();

  async function toggleAdding() {
    if (adding) return stopAdding();
    adding = true;
    await tick();
    search?.querySelector("input")?.focus();
  }

  function stopAdding() {
    // First, so that focus isn't in the search as it goes.
    addButton.focus();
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

<div class="beside" class:with-route={picked !== null} bind:this={root}>
  <div class="column">
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <section
      class="box"
      aria-labelledby="destinations-heading"
      onkeydown={picked ? closeRoute : undefined}
    >
      <header>
        <!-- Focus lands here from code, when the last line goes (B8). -->
        <h2 id="destinations-heading" tabindex="-1" bind:this={heading}>Destinations</h2>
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
      </header>
      {#if adding}
        <!-- Esc that the search has no more use for closes it. -->
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="add" onkeydown={searchKeydown} bind:this={search}>
          <SystemSearch label={ADD} onPick={(hit) => run(() => commands.addPrivateDestination(hit.id))} />
        </div>
      {/if}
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
    </section>
  </div>
  {#if picked}
    <div class="column">
      <RouteRibbon
        line={picked}
        start={destinations.start}
        {route}
        {hasCard}
        {onCentre}
        onClose={closeRibbon}
      />
    </div>
  {/if}
</div>

<style>
  /* The box and the ribbon, side by side, or one above the other where there
     isn't the width. Each takes the height it needs, of what there is. */
  .beside {
    display: flex;
    gap: 10px;
    min-height: 0;
    pointer-events: none;
  }

  .column {
    display: flex;
    flex-direction: column;
    flex: 0 1 auto;
    min-width: 0;
    min-height: 0;
  }

  .column:first-child {
    flex-shrink: 0;
    max-width: 100%;
  }

  /* One above the other they scroll as one, so that neither is squeezed
     away where the map area is low too. */
  @container (max-width: 35rem) {
    .beside {
      flex-direction: column;
    }

    .column:first-child {
      flex-shrink: 1;
    }

    .with-route {
      overflow: hidden auto;
      overscroll-behavior: contain;
    }

    .with-route > .column {
      flex-shrink: 0;
    }

    .with-route ul {
      max-height: 8.5rem;
      overscroll-behavior: auto;
    }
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

  header {
    display: flex;
    /* Only in a box narrowed by large text. */
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 0 0.6rem;
    padding: 0.35rem var(--side);
  }

  header .icon {
    padding-inline: min(0.4rem, 6px);
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: inherit;
  }

  .add {
    padding: 0 var(--side) 0.4rem;
  }

  p {
    margin: 0;
    padding: 0 var(--side) 0.4rem;
    color: var(--muted);
    overflow-wrap: break-word;
  }

  ul {
    min-height: 0;
    max-height: 21rem;
    margin: 0;
    padding: 0;
    /* Its end doesn't scroll what is behind it. */
    overscroll-behavior: contain;
    overflow: hidden auto;
    list-style: none;
  }

  ul:not(:empty) {
    padding-bottom: 0.3rem;
  }
</style>
