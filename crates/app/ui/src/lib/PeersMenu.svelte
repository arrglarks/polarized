<script lang="ts">
  // The active map's peers (the `active_map_peers` topic) and the map's
  // sharing actions: copy an invite, leave the map. A gated map also shows
  // its access policy, who this member is shown as, and each peer's gate
  // characters as this member last checked them (ADR 0014).
  import { onMount } from "svelte";
  import {
    commands,
    events,
    type ActiveMapPeers,
    type MapEntry,
  } from "./bindings";
  import { clock, useClock } from "./clock.svelte";
  import DisclosureMenu from "./DisclosureMenu.svelte";
  import FollowUpQuestion from "./FollowUpQuestion.svelte";
  import { kindLabel, policyNameText } from "./gated";
  import {
    affiliationText,
    gateStandingText,
    mapRefusalText,
    peerCountText,
    peerStateText,
    shownAsText,
    syncedText,
  } from "./sharing";
  import { subscribe } from "./topic";

  let {
    map,
    onError,
    onInfo,
  }: {
    /** The active map's entry in the `maps` topic. */
    map: MapEntry;
    onError: (e: unknown) => void;
    onInfo: (message: string) => void;
  } = $props();

  let peers = $state.raw<ActiveMapPeers | null>(null);
  let toggleButton = $state<HTMLButtonElement>();
  let copying = $state(false);

  const current = $derived(peers?.map_id === map.map_id ? peers : null);
  const list = $derived(current?.peers ?? []);
  const gate = $derived(current?.gate ?? null);

  onMount(() => {
    const stop = subscribe(
      events.activeMapPeers,
      commands.getActiveMapPeers,
      (v) => (peers = v),
      onError,
    );
    const stopClock = useClock();
    return () => {
      stop();
      stopClock();
    };
  });

  async function copyInvite() {
    copying = true;
    try {
      await commands.copyInvite(map.map_id);
      onInfo(
        "Invite copied. Anyone who has it can join the map, so send it only to the people meant to.",
      );
    } catch (e) {
      onError(e);
    } finally {
      copying = false;
    }
  }
</script>

<DisclosureMenu>
  {#snippet toggle(attrs)}
    <button
      {...attrs}
      class="peers-button"
      bind:this={toggleButton}
      class:trouble={map.refusal !== null}
      title={map.refusal ? mapRefusalText(map.refusal) : "Who this map syncs with"}
    >
      {#if map.gated}<span title="Gated map">🔒</span> {/if}Peers: {peerCountText(map)}
    </button>
  {/snippet}
  {#snippet children(close)}
    <div class="peers-panel" role="region" aria-label="Peers of {map.name}">
      {#if gate}
        <section class="gate" aria-label="Access policy">
          <p><b>Gated:</b> members must be in</p>
          <ul class="policy">
            {#each gate.policy as entry (`${entry.kind}:${entry.id}`)}
              <li><span class="kind">{kindLabel(entry.kind)}</span> {policyNameText(entry)}</li>
            {/each}
          </ul>
          <p class="muted shown-as">{shownAsText(gate.shown_as)}</p>
        </section>
      {/if}
      {#if map.refusal}
        <p class="trouble">{mapRefusalText(map.refusal)}</p>
      {/if}
      {#if list.length === 0}
        <p class="muted">
          Nobody else is on this map yet. Copy an invite and send it privately
          to the people you map with.
        </p>
      {:else}
        <ul class="peer-list">
          {#each list as peer (peer.address)}
            <li data-state={peer.state.kind}>
              <span class="address" title={peer.address}>{peer.short_address}</span>
              <span
                class="state"
                class:trouble={peer.state.kind === "Refused" || peer.state.kind === "Dropped"}
              >
                {peerStateText(peer.state, clock.now)}
              </span>
              <span class="synced">{syncedText(peer.synced_at, clock.now)}</span>
              {#if peer.characters.length > 0}
                <ul class="gate-characters" aria-label="Gate characters">
                  {#each peer.characters as c (c.character_id)}
                    <li class="gate-character" data-gate={c.gate.kind}>
                      <span class="name" class:struck={c.left_out}>
                        {c.name ?? `#${c.character_id}`}
                      </span>
                      <span class="affiliation">{affiliationText(c)}</span>
                      <span class="standing" class:trouble={c.left_out}>
                        {gateStandingText(c.gate, clock.now)}
                      </span>
                    </li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
      <div class="actions">
        <FollowUpQuestion
          message="Leave {map.name}?"
          detail="You'll need a new invite to rejoin."
          verb="Leave map"
          busyVerb="Leaving…"
          danger
          onConfirm={() => commands.leaveMap(map.map_id)}
          onAnswered={close}
          fallback={toggleButton}
        >
          {#snippet control(ask)}
            <button class="danger" onclick={ask}>Leave map…</button>
          {/snippet}
        </FollowUpQuestion>
        <button
          onclick={copyInvite}
          disabled={copying || !map.arrived}
          title={map.arrived ? undefined : "You can invite others once the map has arrived"}
        >
          {copying ? "Copying…" : "Copy invite"}
        </button>
      </div>
    </div>
  {/snippet}
</DisclosureMenu>

<style>
  .peers-panel {
    position: absolute;
    right: 0;
    top: calc(100% + 0.25rem);
    z-index: 10;
    display: grid;
    gap: 0.5rem;
    width: min(26rem, calc(100vw - 2rem));
    padding: 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  ul {
    display: grid;
    gap: 0.4rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: auto 1fr;
    column-gap: 0.75rem;
  }

  .address {
    font-family: ui-monospace, monospace;
    font-weight: 600;
  }

  .state {
    text-align: right;
  }

  .synced {
    grid-column: 1 / span 2;
    color: var(--muted);
    font-size: 0.85rem;
  }

  li[data-state="Connected"] .state {
    color: var(--accent);
  }

  .gate {
    display: grid;
    gap: 0.25rem;
    font-size: 0.9rem;
  }

  .policy {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 0.75rem;
  }

  .policy li {
    display: block;
  }

  .kind {
    color: var(--muted);
    font-size: 0.8rem;
  }

  .gate-characters {
    grid-column: 1 / span 2;
    gap: 0.2rem;
    margin-left: 1rem;
    font-size: 0.85rem;
  }

  .gate-character {
    grid-template-columns: minmax(6rem, auto) 1fr;
  }

  .gate-character .standing {
    grid-column: 2;
    color: var(--muted);
  }

  .gate-character .standing.trouble {
    color: var(--danger);
  }

  .gate-character[data-gate="Grace"] .standing {
    color: var(--eol-4h);
  }

  .struck {
    color: var(--danger);
    text-decoration: line-through;
  }

  .affiliation {
    color: var(--muted);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .trouble {
    color: var(--danger);
  }

  button.trouble {
    border-color: var(--danger);
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--muted);
  }
</style>
