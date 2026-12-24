<script lang="ts">
  // The kill warnings of the active map (spec #382 §8.4), in the map area's
  // stack of notifications: one notice per system, the nearest first. Rust
  // says which there are and keeps them current; how old a kill is counts up
  // here. The jump count and the system's name centre the map on it. ×
  // dismisses a system until it would alert again, which is Rust's to decide
  // too.
  import { untrack } from "svelte";
  import { commands, type KillWarning } from "./bindings";
  import ClassTag from "./ClassTag.svelte";
  import { clock } from "./clock.svelte";
  import { canvas, FocusFallback } from "./focusFallback";
  import { killAge, newWarnings, typeText, warningText } from "./kills";

  let {
    warnings,
    onCentre,
    onError,
  }: {
    warnings: KillWarning[];
    /** Centres the map on a system, without selecting it. */
    onCentre: (system: number) => void;
    onError: (e: unknown) => void;
  } = $props();

  let list = $state<HTMLUListElement>();

  // Read out once, as a system's notice appears. The notices themselves
  // aren't a live region: their distances and ages keep changing.
  let announced = $state("");
  let before: KillWarning[] = [];
  $effect(() => {
    const fresh = newWarnings(before, warnings);
    before = warnings;
    untrack(() => {
      if (fresh.length > 0) announced = fresh.map(warningText).join(" ");
      else if (warnings.length === 0) announced = "";
    });
  });

  // Notices go by themselves too, and change places as distances change. If
  // focus was in one that goes, it moves on (ADR 0016 rule 21); in one that
  // only moved, it stays.
  const fallback = new FocusFallback();
  let dismissing: number | null = null;
  let focused: HTMLElement | null = null;
  $effect.pre(() => {
    void warnings;
    const active = document.activeElement;
    focused = active instanceof HTMLElement && list?.contains(active) ? active : null;
    const item = focused?.closest("li");
    if (item) leaving(item);
  });
  $effect(() => {
    const stays = warnings.some((w) => w.system_id === dismissing);
    fallback.settle();
    if (!stays) {
      dismissing = null;
      fallback.cancel();
    }
    if (focused?.isConnected && document.activeElement === document.body) focused.focus();
  });

  /** Plans where focus goes if `item` has it as it leaves: the next
   * notice's ×, the previous one's, or else the canvas. */
  function leaving(item: HTMLElement) {
    const dismissOf = (li: Element | null) => li?.querySelector<HTMLElement>("button.icon") ?? null;
    fallback.leaving(item, {
      next: dismissOf(item.nextElementSibling),
      previous: dismissOf(item.previousElementSibling),
      openerContainer: canvas(),
    });
  }

  async function dismiss(button: HTMLElement, system: number) {
    const item = button.closest("li");
    if (item) leaving(item);
    dismissing = system;
    try {
      // Rust's push then takes the notice away.
      await commands.dismissKillWarning(system);
    } catch (e) {
      dismissing = null;
      fallback.cancel();
      onError(e);
    }
  }

  async function openKill(killmailId: number) {
    try {
      await commands.openKill(killmailId);
    } catch (e) {
      onError(e);
    }
  }
</script>

{#if warnings.length > 0}
  <ul class="warnings" aria-label="Kills nearby" bind:this={list}>
    {#each warnings as warning (warning.system_id)}
      {@const { jumps, latest, count } = warning}
      {@const centre = {
        title: `Centre on ${warning.system_name}`,
        onclick: () => onCentre(warning.system_id),
      }}
      <li class:near={jumps <= 1} data-system={warning.system_id}>
        <div class="jumps">
          <button class="link" {...centre}
            ><b>{jumps}</b> <span>{jumps === 1 ? "jump" : "jumps"}</span></button
          >
        </div>
        <div class="what">
          <div>
            <button class="link name" {...centre}>{warning.system_name}</button>
            <ClassTag cls={warning.class} />
            <span class="muted">from {warning.character}</span>
          </div>
          <div class="muted">
            <button
              class="link"
              title="Open on zKillboard"
              onclick={() => openKill(latest.killmail_id)}>{typeText(latest)}</button
            >
            {killAge(latest.killed_at, clock.now)} ago{#if count > 1},
              <span class="more">+{count - 1} more</span>{/if}
          </div>
        </div>
        <button
          class="icon"
          aria-label={`Dismiss kills in ${warning.system_name}`}
          onclick={(e) => dismiss(e.currentTarget, warning.system_id)}>×</button
        >
      </li>
    {/each}
  </ul>
{/if}
<!-- Present before any warning, so that each is announced as it comes. -->
<div class="visually-hidden" aria-live="polite">{announced}</div>

<style>
  .warnings {
    display: grid;
    gap: 0.5rem;
    width: min(22rem, 100%);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    --distance: var(--eol-4h);
    display: flex;
    align-items: center;
    gap: 0.7rem;
    padding-right: 0.3rem;
    border: 1px solid var(--distance);
    border-radius: 8px;
    background: var(--surface);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.25);
    overflow: hidden;
  }

  li.near {
    --distance: var(--danger);
  }

  /* The colour says how near it is, so it is the notice's, not the
     button's (ADR 0016 rule 26). The link in it, and its focus ring, stand
     out against it. */
  .jumps {
    --accent: var(--accent-text);
    display: grid;
    align-self: stretch;
    width: 3.4rem;
    background: var(--distance);
  }

  /* A link as large as the coloured block, which shows it is one thing. */
  .jumps button {
    display: grid;
    align-content: center;
    justify-items: center;
    padding: 0.4rem 0;
    line-height: 1.05;
    text-decoration: none;
  }

  /* The notice would cut off a ring around it. */
  .jumps button:focus-visible {
    outline-offset: -4px;
  }

  .jumps b {
    font-size: 1.5rem;
  }

  .jumps span {
    font-size: 0.7rem;
  }

  .name {
    font-weight: 700;
  }

  .what {
    flex: 1;
    min-width: 0;
    padding-block: 0.45rem;
    font-size: 0.9rem;
    overflow-wrap: anywhere;
  }

  .more {
    white-space: nowrap;
  }

  .muted {
    color: var(--muted);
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
