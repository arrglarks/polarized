<script lang="ts">
  // What lies over the map area, laid out so that nothing is over anything
  // else, beside the panel and never over it. The notifications are one
  // column in the corner picked in Settings (#447), so in a top corner it
  // runs upwards. The Destinations box has the top-left corner (#614), or the
  // bottom-left one while the notifications are top left (#635), and the
  // picked route's ribbon is next to it. The notifications and the fold
  // buttons are in what those leave, clear of the zoom controls.
  import type { Snippet } from "svelte";
  import type { Corner } from "./arrangement";

  let {
    corner,
    controlsCorner,
    controls,
    low,
    boxOpen,
    wide = $bindable(),
    box,
    notifications,
    folds,
  }: {
    /** The notifications' corner. */
    corner: Corner;
    /** The zoom controls'. */
    controlsCorner: "bottom-left" | "bottom-right";
    /** How many buttons those have. */
    controls: number;
    /** Whether the map area is too low for notifications in a top corner to
     * end above the zoom controls: they go beside them. */
    low: boolean;
    boxOpen: boolean;
    /** Whether the map area is wider than the box with notifications beside
     * it need. */
    wide: boolean;
    /** The open box and the ribbon, as DestinationsBox draws them: a
     * `.box-place` and a `.ribbon-place`, whose layout is here. */
    box: Snippet;
    /** The one nearest the corner last. */
    notifications: Snippet;
    /** "Fold … dead ends", a button for each hub unfolded. */
    folds: Snippet;
  } = $props();

  let foldsHeight = $state(0);
  /** The notifications go below the open box, or above it top left: they have
   * its side, or there isn't the width for both. */
  const stacked = $derived(boxOpen && (!wide || corner.endsWith("left")));
</script>

<div
  class="over-map {corner} controls-{controlsCorner}"
  class:low
  class:beside={boxOpen && !stacked}
  class:stacked
  class:wide
  style:--folds-height="{foldsHeight}px"
  style:--controls={controls}
>
  <div class="spare-width" bind:clientWidth={null, (width) => (wide = (width ?? 0) > 0)}></div>
  <div class="corners">
    {#if boxOpen}{@render box()}{/if}
    <div class="rest">
      <div class="stack">{@render notifications()}</div>
      <div class="folds" bind:offsetHeight={foldsHeight}>{@render folds()}</div>
    </div>
  </div>
</div>

<style>
  /* The Destinations box in a corner on the left, and in the rest of the map
     area the fold buttons and the notifications. */
  .over-map {
    position: absolute;
    inset: 0;
    /* Over the map, but under an open menu or a search's list, whose options
       it would cover: the Settings panel's own, with large text. */
    z-index: 9;
    container-type: inline-size;
    pointer-events: none;
    /* What the zoom controls take up along each side of their corner:
       Svelte Flow's margin, the buttons and a gap. */
    --controls-width: 49px;
    --controls-height: calc(30px + var(--controls) * 26px);
  }

  .spare-width {
    position: absolute;
    width: calc(100% - 40rem);
  }

  .corners {
    display: flex;
    height: 100%;
  }

  /* The Destinations box and the picked route's ribbon, which DestinationsBox
     draws. */
  .corners > :global(.places > *) {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
  }

  .corners > :global(.places > .box-place) {
    grid-area: box;
    padding: 10px;
  }

  .corners > :global(.places > .ribbon-place) {
    grid-area: ribbon;
  }

  /* With the notifications in a bottom corner, one at the top and one at the
     bottom. */
  .rest {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
  }

  /* In a top corner the notifications are beside the fold buttons, or below
     them when there isn't the width for both. */
  :is(.top-left, .top-right) .rest {
    flex-flow: row wrap;
    place-content: flex-start;
    align-items: flex-start;
  }

  .top-left .rest {
    flex-direction: row-reverse;
  }

  .stack {
    position: relative;
    /* Drawn after the fold buttons, though Tab reaches it first. */
    order: 1;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    /* Taller than the room it has, it scrolls. */
    max-height: calc(100% - var(--folds-height));
    overflow: hidden auto;
    padding: 1rem;
  }

  :is(.top-left, .top-right) .stack {
    /* Beside the fold buttons if what it holds now fits there; with room
       to spare, as wide as a notice gets, with the padding. */
    flex: 1 1 auto;
    max-width: min(100%, 33rem);
    /* Upwards, so what is last is nearest the corner here too. */
    flex-direction: column-reverse;
  }

  :is(.top-left, .bottom-left) .stack {
    align-items: flex-start;
  }

  .top-left .stack {
    margin-right: auto;
  }

  .top-right .stack {
    margin-left: auto;
  }

  /* Clear of the zoom controls, beside them. */
  .controls-bottom-left .stack {
    padding-left: max(1rem, var(--controls-width));
  }

  .controls-bottom-right .stack {
    padding-right: max(1rem, var(--controls-width));
  }

  .stack > :global(*) {
    flex-shrink: 0;
    pointer-events: auto;
  }

  /* The same gap between whichever of them show. Five children are always
     there: the map's message and the notices' list, kept while empty so
     their live regions are ready, take no gap then; the live regions of the offers, the kill
     warnings and the undo toast are absolutely positioned, so they take
     none either. */
  .stack > :global(*:not(:first-child):not(:empty)) {
    margin-top: 0.5rem;
  }

  :is(.top-left, .top-right) .stack > :global(*:not(:first-child):not(:empty)) {
    margin-block: 0 0.5rem;
  }

  /* "Fold Thera's N dead ends", one per hub unfolded on this screen: top
     right, or top left while the notifications are there. */
  .folds {
    align-self: flex-end;
    max-width: 100%;
    display: grid;
    gap: 4px;
  }

  :is(.top-left, .top-right) .folds {
    align-self: flex-start;
  }

  .folds:not(:empty) {
    padding: 10px 10px 0;
  }

  .low.controls-bottom-left .folds:not(:empty) {
    padding-left: max(10px, var(--controls-width));
  }

  .low.controls-bottom-right .folds:not(:empty) {
    padding-right: max(10px, var(--controls-width));
  }

  .folds > :global(button) {
    pointer-events: auto;
  }

  /* The open box beside the others. It ends above the zoom controls, or is
     beside them when the map area is low, and the rest is clear of both. The
     ribbon is at the top of the rest. */
  .beside .corners {
    display: grid;
    grid-template-areas: "box ribbon" "box rest";
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: minmax(0, max-content) minmax(50%, 1fr);
  }

  .beside.low .corners {
    padding-left: var(--controls-width);
  }

  .beside .corners > :global(.places > .box-place) {
    align-self: start;
    max-height: calc(100% - var(--controls-height));
  }

  .beside.low .corners > :global(.places > .box-place) {
    max-height: 100%;
  }

  .wide .corners > :global(.places > .ribbon-place:not(:empty)) {
    padding: 10px 10px 0 0;
  }

  .beside .rest {
    grid-area: rest;
    --controls-width: 0px;
    --controls-height: 0px;
  }

  /* Narrower than a notice can be, rather than below the fold buttons. */
  .beside.top-right .stack {
    flex-basis: 20rem;
  }

  /* The open box above the others: the box, the ribbon, the notifications,
     then the fold buttons, or the notifications last, against the bottom, if
     that is their corner. The box and the notifications share the height,
     each scrolling in its part. If even the least of each doesn't fit, all
     of it scrolls. */
  .stacked .corners {
    display: grid;
    grid-template-areas: "box" "ribbon" "stack" "folds";
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows:
      minmax(auto, max-content) max-content minmax(auto, max-content)
      max-content;
    align-content: start;
    overflow: hidden auto;
  }

  .stacked:is(.bottom-left, .bottom-right) .corners {
    grid-template-areas: "box" "ribbon" "folds" "." "stack";
    grid-template-rows:
      minmax(auto, max-content) max-content max-content minmax(0, 1fr)
      minmax(auto, max-content);
  }

  /* With the notifications top left, the other way up, with the box against
     the bottom. The ribbon is above it, so that the pressed line stays where
     it is, and scrolls too, so that a long one leaves the box in view. */
  .stacked.top-left .corners {
    grid-template-areas: "stack" "folds" "." "ribbon" "box";
    grid-template-rows:
      minmax(auto, max-content) max-content minmax(0, 1fr)
      minmax(auto, max-content) minmax(auto, max-content);
  }

  /* As wide as this only with the notifications on the left: they are below
     the box, and the others beside it. */
  .stacked.wide .corners {
    grid-template-areas: "box ribbon" "box folds" "box ." "stack stack";
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: max-content max-content minmax(0, 1fr) fit-content(50%);
  }

  /* Or above it, beside the fold buttons. */
  .stacked.wide.top-left .corners {
    grid-template-areas: "stack stack folds" "box ribbon ribbon";
    grid-template-columns: auto minmax(0, 1fr) auto;
    grid-template-rows: fit-content(50%) minmax(0, 1fr);
  }

  .stacked .rest {
    display: contents;
    /* They have a row of their own. */
    --folds-height: 0px;
  }

  /* What stays, and a line, which has two rows in large text, or two lines.
     The rest is the padding and the border. */
  .stacked .corners > :global(.places > .box-place:not(.folded)) {
    min-height: calc(var(--head-height) + min(var(--body-height), 3.6rem) + 22px);
  }

  .stacked.wide .corners > :global(.places > .box-place) {
    align-self: start;
    max-height: 100%;
  }

  .stacked.wide.top-left .corners > :global(.places > *) {
    align-self: end;
    max-height: 100%;
  }

  .stacked:not(.wide) .corners > :global(.places > .ribbon-place:not(:empty)) {
    padding: 0 10px 10px;
  }

  .stacked.top-left .corners > :global(.places > .ribbon-place:not(:empty)) {
    justify-content: flex-end;
    min-height: 6rem;
    padding: 10px 10px 0;
  }

  .stacked.wide.top-left .corners > :global(.places > .ribbon-place:not(:empty)) {
    min-height: 0;
    padding: 10px var(--controls-width) 10px 0;
  }

  .stacked .folds {
    grid-area: folds;
    place-self: start;
  }

  .stacked:not(.wide) .folds:not(:empty) {
    padding-block: 0 10px;
  }

  .stacked.top-left .folds:not(:empty) {
    padding-block: 10px 0;
  }

  .stacked.wide .folds {
    justify-self: end;
  }

  .stacked .stack {
    grid-area: stack;
    min-height: 3rem;
    max-width: none;
    margin-inline: 0;
    padding-block: 0 10px;
  }

  .stacked.top-left .stack {
    align-self: start;
    padding-block: 1rem 10px;
  }

  /* With nothing in it, it leaves its room to the others. */
  .stacked .stack:not(:has(> :global(:not(:empty, .visually-hidden)))) {
    min-height: 0;
    padding-block: 0;
  }

  /* Above the zoom controls, but for what is in the corner beside them, or
     all beside them when the map area is low, or narrow with the box at the
     bottom. */
  .stacked.top-right:not(.low) .corners {
    padding-bottom: var(--controls-height);
  }

  .stacked:is(.bottom-left, .bottom-right):not(.low) .stack {
    min-height: var(--controls-height);
  }

  /* So they are at the bottom of that room, and can still be scrolled to. */
  :is(.bottom-left, .bottom-right) .stack::before {
    content: "";
    margin-top: auto;
  }

  .stacked.low.controls-bottom-left .corners {
    padding-left: var(--controls-width);
  }

  .stacked.low.controls-bottom-right .corners,
  .stacked.top-left:not(.wide) .corners {
    padding-right: var(--controls-width);
  }

  .stacked:is(.low, .top-left, .top-right) .rest {
    --controls-width: 0px;
    --controls-height: 0px;
  }
</style>
