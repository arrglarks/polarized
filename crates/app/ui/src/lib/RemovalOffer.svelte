<script lang="ts">
  // One offer to remove the signatures a scan of a system didn't contain
  // (#576), as a popup that follows the undo toast's rules (ADR 0016 rule
  // 14): it goes after 15 s, held while the pointer is over it or focus is
  // inside it. It is also held while the window doesn't have focus, as scans
  // are picked up from the clipboard while the user is in EVE, and while the
  // removal's question is open in it, which waits for an answer (rule 15).
  // Running out, × and Esc all dismiss it: Rust withdraws the offer and
  // changes nothing on the map. A newer scan's offer starts the time again.
  import { onDestroy, untrack } from "svelte";
  import { commands, type MapId, type RemovalOffer, type RemovalTrigger } from "./bindings";
  import { Countdown, POPUP_MS } from "./countdown.svelte";
  import type { Focusable } from "./focusFallback";
  import { isUnhandledEsc } from "./keys";
  import { offerText } from "./paste";
  import { removalHost, sameTrigger } from "./removal";
  import RemovalQuestion from "./RemovalQuestion.svelte";
  import { markHandled } from "./shortcuts";
  import TimeLeft from "./TimeLeft.svelte";

  let {
    mapId,
    system,
    name,
    offer,
    fallback,
    onError,
  }: {
    mapId: MapId;
    system: number;
    /** The system's name. */
    name: string;
    offer: RemovalOffer;
    /** Where focus goes once the popup has gone. */
    fallback: () => Focusable | null;
    onError: (e: unknown) => void;
  } = $props();

  const host = removalHost();
  const trigger = $derived<RemovalTrigger>({ kind: "Paste", system });
  const asking = $derived(sameTrigger(trigger, host.removal?.trigger));

  const countdown = new Countdown();
  countdown.hold("window", !document.hasFocus());
  $effect(() => countdown.hold("question", asking));
  // Every push brings a new `offer`; only a newer scan's has another ID.
  const id = $derived(offer.id);
  $effect(() => {
    const shown = id;
    untrack(() => countdown.start(() => dismiss(shown)));
  });
  onDestroy(() => countdown.stop());

  function dismiss(offerId: number) {
    commands.dismissRemovalOffer(mapId, system, offerId).catch(onError);
  }

  /** With nothing it takes claimed, Rust deletes them at once with one undo;
   * otherwise it previews the cascade removal, and its question takes the
   * button's place. */
  function remove() {
    commands.removeSignatures(mapId, system, offer.sig_ids).catch(onError);
  }

  /** Esc inside it dismisses it, unless its question took the key (rule 16). */
  function keydown(event: KeyboardEvent) {
    if (!isUnhandledEsc(event)) return;
    markHandled(event);
    dismiss(id);
  }
</script>

<svelte:window
  onfocus={() => countdown.hold("window", false)}
  onblur={() => countdown.hold("window", true)}
/>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<li class="offer" data-system={system} {@attach countdown.heldInside} onkeydown={keydown}>
  <div class="head">
    <p>{offerText(name, offer.sig_ids.length)}</p>
    <button
      class="icon dismiss"
      onclick={() => dismiss(id)}
      aria-label="Dismiss the offer for {name}">×</button
    >
  </div>
  <p class="ids">{offer.sig_ids.join(", ")}</p>
  <RemovalQuestion {trigger} {fallback}>
    {#snippet control()}
      <button class="danger" onclick={remove}>Remove</button>
    {/snippet}
  </RemovalQuestion>
  {#key id}
    <TimeLeft ms={POPUP_MS} held={countdown.held} />
  {/key}
</li>

<style>
  .offer {
    position: relative;
    display: grid;
    gap: 0.35rem;
    padding: 0.5rem 0.75rem 0.6rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    border-radius: 6px;
    background: var(--surface);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.15);
    font-size: 0.9rem;
    overflow: hidden;
  }

  .head {
    display: flex;
    align-items: start;
    gap: 0.5rem;
  }

  p {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .ids {
    color: var(--muted);
    font-family: ui-monospace, monospace;
  }

  /* Remove: the grid would stretch it. */
  button {
    justify-self: end;
  }
</style>
