<script lang="ts">
  // The Destinations list (spec #614 §6): how far each destination is from
  // where the routes start, and beside it the picked one's route (§7). It is
  // part of the main view, so Esc doesn't close it (B8). Its place over the
  // map is MapView's to give; a list too long for that scrolls, and the rest
  // of the box stays.
  import { commands, type Destinations } from "./bindings";
  import DestinationLine from "./DestinationLine.svelte";
  import { startText } from "./destinations";
  import { FocusFallback, firstOf } from "./focusFallback";
  import type { PickedRoute } from "./pickedRoute.svelte";
  import { pressesInOrder } from "./pressSteps";
  import RouteRibbon from "./RouteRibbon.svelte";
  import { nextPreference, preferenceText, PREFERENCE } from "./routeSettings";
  import { closesOnEsc } from "./sidePanel";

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
  let heading = $state<HTMLElement>();

  function lineOf(system: number | string | undefined): HTMLElement | null {
    return root?.querySelector<HTMLElement>(`li[data-system="${system}"] > .line`) ?? null;
  }

  /** Closes the ribbon, with focus on its line (B8). */
  function closeRibbon() {
    firstOf(() => lineOf(picked?.system_id), () => heading).focus();
    void route.close();
  }

  const closeRoute = closesOnEsc(() => void route.close());

  // Lines and squares also go or change places by themselves. If focus was
  // in one that goes, it moves on (ADR 0016 rule 21); in one that only
  // moved, it stays.
  const fallback = new FocusFallback();
  let focused: HTMLElement | null = null;
  $effect.pre(() => {
    void destinations;
    void route.shown;
    const active = document.activeElement;
    focused = active instanceof HTMLElement && root?.contains(active) ? active : null;
    if (!focused) return;
    const line = focused.closest<HTMLElement>("li[data-system]");
    const beside = (li: Element | null | undefined) =>
      lineOf((li as HTMLElement | null | undefined)?.dataset.system);
    // From the ribbon to its ×, or if it goes too, to its line.
    const system = picked?.system_id;
    fallback.leaving(focused, {
      next: beside(line?.nextElementSibling),
      previous: beside(line?.previousElementSibling),
      container: firstOf(
        () => (line ? null : root?.querySelector<HTMLElement>(".ribbon button.icon")),
        () => lineOf(system),
        () => heading,
      ),
    });
  });
  $effect(() => {
    void destinations;
    void route.shown;
    fallback.settle();
    fallback.cancel();
    if (focused?.isConnected && document.activeElement === document.body) focused.focus();
  });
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
        <h2 id="destinations-heading" tabindex="-1" bind:this={heading}>Destinations</h2>
        <button
          class="link"
          aria-label="{PREFERENCE.label}: {preference}"
          title="Switch between shorter, safer and less secure routes"
          onclick={pressPreference}>{preference}</button
        >
      </header>
      {#if start !== null}<p>{start}</p>{/if}
      <ul>
        {#each destinations.list as destination (destination.system_id)}
          <DestinationLine
            {destination}
            {destinations}
            picked={destination.system_id === picked?.system_id}
            onPress={() => route.press(destination.system_id)}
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
  }

  header {
    display: flex;
    /* Only in a box narrowed by large text. */
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.6rem;
    padding: 0.35rem 0.6rem;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: inherit;
  }

  p {
    margin: 0;
    padding: 0 0.6rem 0.4rem;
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
