<script lang="ts">
  // The offers to remove signatures a scan didn't contain (#576), one popup
  // per system, in the map area's stack of notifications. They are announced
  // through a live region and never take focus as they appear (ADR 0016 rule
  // 14). Once one goes, focus that was in it moves to the next one, the
  // previous one, or else the canvas (rule 21).
  import { untrack } from "svelte";
  import type { MapId, SystemCard } from "./bindings";
  import { canvas, FocusFallback, fallbackTarget, type Places } from "./focusFallback";
  import { offerText } from "./paste";
  import RemovalOffer from "./RemovalOffer.svelte";

  let {
    mapId,
    systems,
    onError,
  }: {
    mapId: MapId;
    systems: SystemCard[];
    onError: (e: unknown) => void;
  } = $props();

  const offers = $derived(
    systems.flatMap(({ id, name, offered_for_removal: offer }) =>
      offer ? [{ system: id, name, offer }] : [],
    ),
  );

  let list = $state<HTMLUListElement>();
  const fallback = new FocusFallback();

  /** Where focus goes if `item` leaves with it. */
  function beside(item: Element | null | undefined): Places {
    const dismissOf = (li: Element | null | undefined) =>
      li?.querySelector<HTMLElement>("button.dismiss") ?? null;
    return {
      next: dismissOf(item?.nextElementSibling),
      previous: dismissOf(item?.previousElementSibling),
      openerContainer: canvas(),
    };
  }

  // Rust's push takes an offer away, whatever withdrew it. The popup about
  // to go is still on the page here.
  $effect.pre(() => {
    const kept = new Set(offers.map(({ system }) => String(system)));
    const going = [...(list?.querySelectorAll<HTMLElement>("li") ?? [])].filter(
      (li) => !kept.has(li.dataset.system ?? ""),
    );
    const item = going.find((li) => li.contains(document.activeElement)) ?? going[0];
    if (item) fallback.leaving(item, beside(item));
  });
  $effect(() => {
    void offers;
    fallback.settle();
  });

  // Read out once, as a scan's offer appears. A newer one can say the same:
  // it is drawn anew, which is what a live region reads.
  let announced = $state.raw({ text: "" });
  let before = new Set<number>();
  $effect(() => {
    const fresh = offers.filter(({ offer }) => !before.has(offer.id));
    before = new Set(offers.map(({ offer }) => offer.id));
    untrack(() => {
      if (fresh.length > 0) {
        const texts = fresh.map(({ name, offer }) => offerText(name, offer.sig_ids.length));
        announced = { text: texts.join(" ") };
      } else if (offers.length === 0) announced = { text: "" };
    });
  });
</script>

{#if offers.length > 0}
  <ul class="offers" aria-label="Signatures not in the scan" bind:this={list}>
    {#each offers as { system, name, offer } (system)}
      <RemovalOffer
        {mapId}
        {system}
        {name}
        {offer}
        fallback={() =>
          fallbackTarget(beside(list?.querySelector(`[data-system="${system}"]`))) ?? null}
        {onError}
      />
    {/each}
  </ul>
{/if}
<!-- Present before any offer, so that each is announced as it comes. -->
<div class="visually-hidden" aria-live="polite">
  {#key announced}<span>{announced.text}</span>{/key}
</div>

<style>
  .offers {
    display: grid;
    gap: 0.5rem;
    width: min(22rem, 100%);
    margin: 0;
    padding: 0;
    list-style: none;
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
