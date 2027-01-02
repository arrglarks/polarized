<!-- PROTOTYPE, throwaway. C: no list at the side. Every character is a name,
     a status and its maps as chips to press; the rest unfolds. -->
<script lang="ts">
  import MenuPanel from "../lib/MenuPanel.svelte";
  import { unusedText } from "./health";
  import LoginButton from "./LoginButton.svelte";
  import LoginState from "./LoginState.svelte";
  import LogOut from "./LogOut.svelte";
  import MapSwitch from "./MapSwitch.svelte";
  import { type Model, shortStatus, troubled } from "./model.svelte";
  import OthersSee from "./OthersSee.svelte";

  let { model }: { model: Model } = $props();
  let open = $state.raw<number[]>([]);
  const toggle = (id: number) => (open = open.includes(id) ? open.filter((o) => o !== id) : [...open, id]);
</script>

<MenuPanel label="Characters" name="characters-panel" width="30rem">
  <div class="top">
    <h2>Characters</h2>
    <LoginButton {model} />
  </div>
  {#each model.list.length > 0 ? model.unused : [] as m (m.map_id)}
    <p class="mild">{unusedText(m)}</p>
  {/each}
  {#if model.list.length === 0}
    <p class="muted">Log in your EVE characters so their jumps can be mapped.</p>
  {/if}
  {#each model.list as c (c.character_id)}
    {@const status = shortStatus(c)}
    {@const unfolded = open.includes(c.character_id)}
    <div class="character">
      <div class="head">
        <b>{c.name}</b>
        <!-- What is wrong is said in full below. -->
        {#if !status.trouble}<span class="status">{status.text}</span>{/if}
        <button class="more" aria-expanded={unfolded} aria-label="Details of {c.name}" onclick={() => toggle(c.character_id)}>
          {unfolded ? "▾" : "▸"} Details
        </button>
      </div>
      <div class="chips">
        {#each model.rows(c) as row (row.mapId)}
          <MapSwitch {model} character={c} {row} label={row.name} chip />
        {/each}
      </div>
      {#if troubled(c) && !unfolded}<LoginState {model} character={c} source={false} />{/if}
      <div class="details" hidden={!unfolded}>
        <LoginState {model} character={c} />
        {#each model.rows(c).filter((r) => r.on) as row (row.mapId)}
          <OthersSee character={c} {row} named />
        {/each}
        <LogOut character={c} />
      </div>
    </div>
  {/each}
</MenuPanel>

<style>
  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  .character {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.35rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--border);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 0.6rem;
  }

  .status {
    color: var(--muted);
    font-size: 0.85rem;
  }

  .more {
    margin-left: auto;
    padding: 0;
    border: none;
    background: none;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }

  .details:not([hidden]) {
    display: grid;
    gap: 0.5rem;
    padding: 0.5rem 0.6rem;
    border-radius: 6px;
    background: var(--bg);
  }

  p {
    margin: 0;
    font-size: 0.9rem;
  }

  .muted {
    color: var(--muted);
  }

  .mild {
    color: var(--eol-4h);
  }
</style>
