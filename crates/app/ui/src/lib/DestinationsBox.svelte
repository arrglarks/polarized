<script lang="ts">
  // The Destinations list (spec #614 §6): how far each destination is from
  // where the routes start. It is part of the main view, so Esc doesn't
  // close it (B8). Its place over the map is MapView's to give; a list too
  // long for that scrolls, and the rest of the box stays.
  import { tick } from "svelte";
  import { commands, type Destinations } from "./bindings";
  import DestinationLine from "./DestinationLine.svelte";
  import { startText } from "./destinations";
  import { keepFocusInList } from "./leavingControl.svelte";
  import { pressesInOrder } from "./pressSteps";
  import { nextPreference, preferenceText, PREFERENCE } from "./routeSettings";
  import { closesOnEsc, reportingRun } from "./sidePanel";
  import SystemSearch from "./SystemSearch.svelte";

  let {
    destinations,
    onError,
  }: { destinations: Destinations; onError: (e: unknown) => void } = $props();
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

  // To the same icon of another line. Every line has it, and pressing it
  // changes nothing for anyone else.
  let list = $state<HTMLElement>();
  let heading: HTMLElement;
  keepFocusInList(
    () => destinations.list,
    () => list,
    (line) => line.querySelector<HTMLElement>("button.private"),
    () => heading,
  );
</script>

<section aria-labelledby="destinations-heading">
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
      <DestinationLine {destination} {destinations} {onError} />
    {/each}
  </ul>
</section>

<style>
  section {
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
