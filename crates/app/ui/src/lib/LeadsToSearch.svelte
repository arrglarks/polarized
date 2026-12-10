<script lang="ts">
  // "Leads to" (spec #100 §5): names the system a wormhole signature leads
  // to. Rust claims it onto the one connection there whose end is open, or
  // adds a new hole; with several open ends, the member picks here.
  import {
    commands,
    type HolePick,
    type LeadsTo,
    type MapId,
    type OpenHole,
    type SystemHit,
  } from "./bindings";
  import { clock } from "./clock.svelte";
  import { holeText } from "./leadsTo";
  import SystemSearch from "./SystemSearch.svelte";

  let {
    mapId,
    system,
    sigId,
    run,
    onDone,
  }: {
    mapId: MapId;
    /** The system the signature is in. */
    system: number;
    sigId: string;
    /** Runs an edit, showing its error if it fails. */
    run: (edit: () => Promise<unknown>) => Promise<void>;
    /** Called once the signature leads somewhere. */
    onDone?: () => void;
  } = $props();

  /** The named system and its open holes, while the member picks. */
  let choosing = $state<{ target: SystemHit; holes: OpenHole[] } | null>(null);

  async function name(target: SystemHit, pick: HolePick) {
    const answer: { outcome?: LeadsTo } = {};
    await run(async () => {
      answer.outcome = await commands.nameUnknownSystem(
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
      choosing = { target, holes: outcome.holes };
    } else {
      choosing = null;
      onDone?.();
    }
  }
</script>

{#if choosing === null}
  <SystemSearch
    placeholder="Leads to which system?"
    actionLabel="Leads here"
    quickPicks
    search={(q) => commands.searchLeadsTo(mapId, system, q)}
    onPick={(hit) => name(hit, { kind: "Decide" })}
  />
{:else}
  {@const target = choosing.target}
  <div class="choose" role="group" aria-label="Which hole to {target.name}?">
    <p>Which hole to {target.name}?</p>
    {#each choosing.holes as hole (hole.connection_id)}
      <button
        onclick={() =>
          name(target, { kind: "Existing", connection_id: hole.connection_id })}
      >
        {holeText(hole, clock.now)}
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

  .choose .cancel {
    justify-self: start;
    color: var(--muted);
  }
</style>
