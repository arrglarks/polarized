<script lang="ts">
  // The System panel's recent kills (spec #382 §7.4): the newest ten, each
  // leading to its page on zKillboard. Nothing is asked of zKillboard here
  // but by a click, as its pages name the system or the kill.
  import { commands, type SystemKills } from "./bindings";
  import { clock } from "./clock.svelte";
  import { heat, iskText, killAge, moreText, sinceText } from "./kills";
  import { canvas, FocusFallback } from "./focusFallback";

  let {
    system,
    kills,
    run,
  }: {
    system: number;
    /** `undefined` if the system had none. */
    kills: SystemKills | undefined;
    /** Runs a command, reporting a refused one. */
    run: (command: () => Promise<unknown>) => Promise<boolean>;
  } = $props();

  const now = $derived(clock.now);
  const more = $derived(kills ? moreText(kills) : null);

  let section = $state<HTMLElement>();
  let heading = $state<HTMLElement>();

  // Kills leave the list by themselves, as they age or newer ones come: a
  // focused link that goes with one hands its focus on (ADR 0016 rule 21).
  const fallback = new FocusFallback();
  $effect.pre(() => {
    void kills;
    const link = document.activeElement;
    if (link instanceof HTMLElement && section?.contains(link)) {
      fallback.leaving(link, {
        container: heading,
        openerContainer: section.closest("aside")?.querySelector("h2") ?? canvas(),
      });
    }
  });
  $effect(() => {
    void kills;
    fallback.settle();
    // One that stayed is no reason to move focus later.
    fallback.cancel();
  });
</script>

{#if kills}
  <section aria-label="Recent kills" bind:this={section}>
    <h3 tabindex="-1" bind:this={heading}>
      Recent kills <small>{sinceText(kills.count)}</small>
    </h3>
    <ul>
      {#each kills.newest as kill (kill.killmail_id)}
        <li>
          <span class="type">
            <button
              class="link"
              title="Open on zKillboard"
              onclick={() => run(() => commands.openKill(kill.killmail_id))}
              >{kill.type_name ?? "Unknown type"}</button
            >
            {#if kill.npc_only}<span class="npc" title="Only NPCs did it">NPC</span>{/if}
          </span>
          <span class="isk" title={kill.isk === null ? null : `${kill.isk.toLocaleString()} ISK`}
            >{kill.isk === null ? "" : iskText(kill.isk)}</span
          >
          <span class="age {heat(kill.killed_at, now)}">{killAge(kill.killed_at, now)}</span>
        </li>
      {/each}
    </ul>
    {#if more !== null}
      <button class="link more" onclick={() => run(() => commands.openSystemKills(system))}
        >{more}</button
      >
    {/if}
  </section>
{/if}

<style>
  h3 {
    margin: 0 0 0.3rem;
    font-size: 0.9rem;
  }

  small {
    color: var(--muted);
    font-weight: 400;
    font-size: 0.8rem;
  }

  ul {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    gap: 0.2rem 0.75rem;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 0.85rem;
  }

  li {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: subgrid;
  }

  .type button {
    text-align: left;
  }

  .npc {
    padding: 0 0.3em;
    border: 1px solid var(--border);
    border-radius: 3px;
    color: var(--muted);
    font-size: 0.7rem;
  }

  .isk,
  .age {
    text-align: right;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .isk,
  .cold {
    color: var(--muted);
  }

  .hot {
    color: var(--danger);
  }

  .warm {
    color: var(--eol-4h);
  }

  .more {
    margin-top: 0.35rem;
    font-size: 0.85rem;
  }
</style>
