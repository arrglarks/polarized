<!-- PROTOTYPE, throwaway: what a map's other members see of a character. -->
<script lang="ts">
  import { commands, type CharacterEntry, type ShipShown } from "../lib/bindings";
  import { othersSeeText, type SwitchRow } from "../lib/characters";
  let { character, row, named = false }: { character: CharacterEntry; row: SwitchRow; named?: boolean } = $props();
  let open = $state(false);
  const id = $props.id();
  const set = (change: Partial<SwitchRow["shown"]>) =>
    commands.setPresenceShown(character.character_id, row.mapId, { ...row.shown, ...change });
</script>

<div class="shown">
  <button class="summary" aria-expanded={open} aria-controls={id} onclick={() => (open = !open)}>
    {open ? "▾" : "▸"} {named ? `${row.name}: ` : ""}{othersSeeText(row.shown)}
  </button>
  <div {id} hidden={!open}>
    <label>
      <input type="checkbox" checked={row.shown.location} onchange={(e) => set({ location: e.currentTarget.checked })} />
      Location
    </label>
    <label>
      Ship
      <select value={row.shown.ship} onchange={(e) => set({ ship: e.currentTarget.value as ShipShown })}>
        <option value="WithName">with its name</option>
        <option value="WithoutName">without its name</option>
        <option value="Hidden">hidden</option>
      </select>
    </label>
    {#if !row.shown.location}<small>Its jumps still show on the map.</small>{/if}
  </div>
</div>

<style>
  .shown {
    flex-basis: 100%;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .summary {
    padding: 0;
    border: none;
    background: none;
    text-align: left;
  }

  label {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin: 0.25rem 0 0 0.9rem;
    color: var(--text);
  }
</style>
