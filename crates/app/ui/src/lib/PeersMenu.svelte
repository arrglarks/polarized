<script lang="ts">
  // The active map's peers (the `active_map_peers` topic) and the map's
  // sharing actions: copy an invite, leave the map.
  import { onMount } from "svelte";
  import {
    commands,
    events,
    type ActiveMapPeers,
    type MapEntry,
  } from "./bindings";
  import { clock, useClock } from "./clock.svelte";
  import { mapRefusalText, peerCountText, peerStateText, syncedText } from "./sharing";
  import { subscribe } from "./topic";

  let {
    map,
    onError,
    onInfo,
    onLeave,
  }: {
    /** The active map's entry in the `maps` topic. */
    map: MapEntry;
    onError: (e: unknown) => void;
    onInfo: (message: string) => void;
    /** The user wants to leave the map; ask first. */
    onLeave: () => void;
  } = $props();

  let peers = $state.raw<ActiveMapPeers | null>(null);
  let open = $state(false);
  let copying = $state(false);

  const list = $derived(peers?.map_id === map.map_id ? peers.peers : []);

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

<div class="peers-menu">
  <button
    class="peers-button"
    onclick={() => (open = !open)}
    aria-expanded={open}
    class:trouble={map.refusal !== null}
    title={map.refusal ? mapRefusalText(map.refusal) : "Who this map syncs with"}
  >
    Peers: {peerCountText(map)}
  </button>
  {#if open}
    <div class="peers-panel" role="region" aria-label="Peers of {map.name}">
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
              <span class="state" class:trouble={peer.state.kind === "Refused"}>
                {peerStateText(peer.state, clock.now)}
              </span>
              <span class="synced">{syncedText(peer.synced_at, clock.now)}</span>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="actions">
        <button class="leave" onclick={onLeave}>Leave map…</button>
        <button
          class="primary copy-invite"
          onclick={copyInvite}
          disabled={copying || !map.arrived}
          title={map.arrived ? undefined : "You can invite others once the map has arrived"}
        >
          {copying ? "Copying…" : "Copy invite"}
        </button>
      </div>
    </div>
  {/if}
</div>

<style>
  .peers-menu {
    position: relative;
  }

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

  .actions {
    display: flex;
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
