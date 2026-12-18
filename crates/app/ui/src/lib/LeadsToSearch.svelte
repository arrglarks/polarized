<script lang="ts">
  // "Leads to" (spec #100 §5): names the system a wormhole signature leads
  // to. Rust claims it onto the one connection there whose end is open, or
  // adds a new hole; with several open ends, the member picks here. On a
  // founding signature (spec #100 §8), naming another system or "Unknown"
  // previews the cascade removal of its connection instead: its question
  // (spec #316 §13) takes the search's place, and its verb writes it.
  import {
    commands,
    type ConnectionPick,
    type LeadsTo,
    type MapId,
    type OpenConnection,
    type SystemHit,
  } from "./bindings";
  import { clock } from "./clock.svelte";
  import type { Focusable } from "./focusFallback";
  import RemovalQuestion from "./RemovalQuestion.svelte";
  import { openConnectionText } from "./leadsTo";
  import SystemSearch from "./SystemSearch.svelte";

  let {
    mapId,
    system,
    sigId,
    founding = false,
    run,
    onDone,
    fallback,
  }: {
    mapId: MapId;
    /** The system the signature is in. */
    system: number;
    sigId: string;
    /** The signature founded its connection: it can be set back to
     * "Unknown" here too. */
    founding?: boolean;
    /** Runs an edit, showing its error if it fails. */
    run: (edit: () => Promise<unknown>) => Promise<unknown>;
    /** Called once the signature leads somewhere, or its correction is
     * confirmed. */
    onDone?: () => void;
    /** Where focus goes once a confirmed correction closed the search. */
    fallback?: () => Focusable | null | undefined;
  } = $props();

  /** The named system and its open connections, while the member picks. */
  let choosing = $state<{ target: SystemHit; connections: OpenConnection[] } | null>(null);

  async function name(target: SystemHit, pick: ConnectionPick) {
    const answer: { outcome?: LeadsTo } = {};
    await run(async () => {
      answer.outcome = await commands.leadTo(
        mapId,
        system,
        sigId,
        target.id,
        pick,
      );
    });
    const outcome = answer.outcome;
    if (outcome === undefined) return;
    if (outcome.kind === "Choose") {
      choosing = { target, connections: outcome.connections };
    } else if (outcome.kind === "Previewing") {
      // Its question opens in the search's place.
      choosing = null;
    } else {
      choosing = null;
      onDone?.();
    }
  }

  /** Only a founding signature offers it: it previews its correction,
   * whose question opens in the search's place. */
  function unknown() {
    run(() => commands.leadToUnknown(mapId, system, sigId));
  }
</script>

{#if choosing === null}
  <RemovalQuestion
    trigger={{ kind: "LeadsTo", system, sig_id: sigId }}
    {fallback}
    onAnswered={onDone}
  >
    {#snippet control()}
      <SystemSearch
        label="Leads to which system?"
        quickPicks
        search={(q) => commands.searchLeadsTo(mapId, system, q)}
        onPick={(hit) => name(hit, { kind: "Decide" })}
      />
      {#if founding}
        <button class="unknown" onclick={unknown}>Unknown</button>
      {/if}
    {/snippet}
  </RemovalQuestion>
{:else}
  {@const target = choosing.target}
  <div class="choose" role="group" aria-label="Which hole to {target.name}?">
    <p>Which hole to {target.name}?</p>
    {#each choosing.connections as hole (hole.connection_id)}
      <button
        onclick={() =>
          name(target, { kind: "Existing", connection_id: hole.connection_id })}
      >
        {openConnectionText(hole, clock.now)}
      </button>
    {/each}
    <button onclick={() => name(target, { kind: "New" })}>A new hole</button>
    <button class="cancel" onclick={() => (choosing = null)}>Cancel</button>
  </div>
{/if}

<style>
  .choose {
    display: grid;
    gap: 0.3rem;
    padding: 0.4rem 0.5rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    border-radius: 6px;
    background: var(--bg);
    font-size: 0.9rem;
  }

  .choose p {
    margin: 0;
  }

  .choose button {
    text-align: left;
  }

  .unknown {
    justify-self: start;
  }

  .choose .cancel {
    justify-self: start;
    color: var(--muted);
  }
</style>
