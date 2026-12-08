<script lang="ts">
  import type { MapEntry, MapId } from "./bindings";

  let {
    maps,
    onSwitch,
  }: { maps: MapEntry[]; onSwitch: (mapId: MapId) => void } = $props();

  const active = $derived(maps.find((m) => m.active));
</script>

<label class="switcher">
  <span class="visually-hidden">Active map</span>
  <select
    value={active?.map_id}
    onchange={(e) => onSwitch(e.currentTarget.value)}
    title="Switch the active map"
  >
    {#each maps as map (map.map_id)}
      <option value={map.map_id}>{map.name}</option>
    {/each}
  </select>
</label>

<style>
  select {
    font-weight: 600;
    font-size: 1.05rem;
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
    max-width: 22rem;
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
