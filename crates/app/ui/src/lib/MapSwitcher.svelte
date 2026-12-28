<script lang="ts">
  // Switches at once; a refused pick goes back to the active map (ADR 0016
  // rule 9).
  import { changeAtOnce } from "./atOnce";
  import type { MapEntry, MapId } from "./bindings";

  let {
    maps,
    onSwitch,
    onError,
  }: {
    maps: MapEntry[];
    onSwitch: (mapId: MapId) => Promise<unknown>;
    /** Shows a refused pick in the notices. */
    onError: (e: unknown) => void;
  } = $props();

  const active = $derived(maps.find((m) => m.active));

  function change(select: HTMLSelectElement) {
    const picked = select.value;
    changeAtOnce(select, () => active?.map_id ?? "", () => onSwitch(picked), onError);
  }
</script>

<label class="switcher">
  <span class="visually-hidden">Active map</span>
  <!-- What the select shows, drawn over it: WebKitGTK cuts a select's text
       off without the "…". -->
  <span class="name" aria-hidden="true">{active?.name ?? ""}</span>
  <select
    value={active?.map_id}
    onchange={(e) => change(e.currentTarget)}
    title="Switch the active map"
  >
    {#each maps as map (map.map_id)}
      <option value={map.map_id}>{map.name}</option>
    {/each}
  </select>
</label>

<style>
  /* It gives way first when the bar is short of room, its name cut with
     "…". The bar wraps on this basis, so only once it can't shrink more. */
  .switcher {
    flex: 1 1 5rem;
    min-width: 0;
    max-width: max-content;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-items: center;
  }

  .name,
  select {
    grid-area: 1 / 1;
    max-width: 22rem;
  }

  .name {
    z-index: 1;
    padding: 0 1.8rem 0 0.8rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    font-size: 1.05rem;
    pointer-events: none;
  }

  /* Only the text goes: the arrow takes `color`. */
  select {
    -webkit-text-fill-color: transparent;
    width: 100%;
    font-weight: 600;
    font-size: 1.05rem;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
  }

  option {
    -webkit-text-fill-color: currentcolor;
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
