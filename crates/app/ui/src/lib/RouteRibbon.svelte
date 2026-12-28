<script lang="ts">
  // The picked destination's route (spec #614 §7), beside the Destinations
  // box: from and to, the jumps, a square for each system on the way, and the
  // legs in words. A system entered through a connection is a circle with a
  // mark before it.
  // Which of two routes it shows, and the system pointed at, are the
  // `PickedRoute`'s, where the map reads them too.
  import { onMount } from "svelte";
  import type { Destination, Destinations } from "./bindings";
  import type { PickedRoute } from "./pickedRoute.svelte";
  import RouteLegs from "./RouteLegs.svelte";
  import { ribbonText, squareColour, switchText, systemText } from "./route";
  import { closesOnEsc } from "./sidePanel";

  let {
    line,
    start,
    route,
    hasCard,
    onCentre,
    onClose,
  }: {
    /** The picked destination. */
    line: Destination;
    start: Destinations["start"];
    route: PickedRoute;
    hasCard: (system: number) => boolean;
    onCentre: (system: number) => void;
    onClose: () => void;
  } = $props();

  const text = $derived(ribbonText(line, route.doubtful, start));
  const other = $derived(route.other);
  /** None once the start is the destination. */
  const systems = $derived(line.is_start ? [] : (route.shown?.systems ?? []));
  const pointed = $derived(route.pointed);

  // Below the box on a small screen, it may be scrolled out of sight.
  let ribbon = $state<HTMLElement>();
  onMount(() => ribbon?.scrollIntoView({ block: "nearest" }));

  /** Lets go of a square that goes while it is pointed at: it hears no
   * `mouseleave` or `blur`. An action, as an attachment would run again on
   * each push and let go of one that stays. */
  const letGo = (_square: HTMLElement, system: number) => ({
    destroy() {
      route.leave(system);
      route.blur(system);
    },
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  class="ribbon"
  bind:this={ribbon}
  aria-labelledby="route-heading"
  onkeydown={closesOnEsc(() => onClose())}
>
  <header>
    <h2 id="route-heading">{text.title}</h2>
    <span class:doubtful={route.doubtful}>
      {#if route.doubtful}<span aria-hidden="true">⚠</span>{/if}
      {text.says}
    </span>
    {#if other}
      <button class="link other" onclick={() => route.switch()}>{switchText(other)}</button>
    {/if}
    <button class="icon" aria-label="Close" onclick={onClose}>×</button>
  </header>
  {#if systems.length > 0}
    <ol aria-label="Systems on the route">
      {#each systems as system (system.system_id)}
        {@const { system_id, system_name, entered } = system}
        {@const card = hasCard(system_id)}
        <li
          class:hole={entered?.kind === "Connection"}
          class:doubtful={entered?.kind === "Connection" && entered.doubtful}
        >
          <!-- One without a card still names its system. -->
          <button
            class="square"
            style:--class-colour={squareColour(system)}
            aria-label={systemText(system)}
            aria-disabled={!card}
            title={card ? `Centre on ${system_name}` : undefined}
            onclick={() => card && onCentre(system_id)}
            onmouseenter={() => route.hover(system_id)}
            onmouseleave={() => route.leave(system_id)}
            onfocus={() => route.focusOn(system_id)}
            onblur={() => route.blur(system_id)}
            use:letGo={system_id}
          ></button>
        </li>
      {/each}
    </ol>
    <!-- Read out as the square's own name. -->
    <p class="pointed" aria-hidden="true">{pointed ? systemText(pointed) : ""}</p>
    {#if route.shown}<RouteLegs route={route.shown} />{/if}
  {/if}
</section>

<style>
  section {
    pointer-events: auto;
    max-width: 44rem;
    min-height: 0;
    overflow: hidden auto;
    overscroll-behavior: contain;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
    font-size: 0.867rem;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 0.6rem;
    /* Room for the ×, which stays in the corner however the rest wraps. */
    position: relative;
    padding: 0.35rem 2.6rem 0.35rem 0.6rem;
  }

  h2 {
    margin: 0;
    font-size: inherit;
    overflow-wrap: anywhere;
  }

  header .icon {
    position: absolute;
    top: 0.35rem;
    /* Its middle is clear of the ribbon's scrollbar. */
    right: 0.6rem;
  }

  header .doubtful {
    color: var(--eol-4h);
    font-weight: 600;
  }

  .other {
    text-align: left;
  }

  ol {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 0.2rem;
    margin: 0;
    padding: 0.1rem 0.6rem;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 0.15rem;
  }

  .square {
    width: 0.95rem;
    height: 0.95rem;
    padding: 0;
    border: none;
    border-radius: 2px;
    background: var(--class-colour);
    box-shadow: inset 0 0 0 1px var(--class-edge);
  }

  .square[aria-disabled="true"] {
    cursor: default;
  }

  .square:hover:not(:focus-visible) {
    outline: 2px solid var(--text);
  }

  .hole > .square {
    border-radius: 50%;
  }

  .hole::before {
    content: "";
    width: 0.5rem;
    height: 3px;
    border-radius: 2px;
    background: var(--accent);
  }

  .hole.doubtful::before {
    background: var(--eol-4h);
  }

  .pointed {
    /* Kept while nothing is pointed at, so that nothing below it moves. */
    min-height: 1.5em;
    margin: 0;
    padding: 0 0.6rem 0.3rem;
    color: var(--muted);
    line-height: 1.5;
    overflow-wrap: break-word;
  }
</style>
