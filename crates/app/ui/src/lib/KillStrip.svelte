<script lang="ts">
  // The strip at the right edge of a card, opposite the class (spec #382
  // §7.2): how many recent kills, and the latest one's age, coloured by it.
  import { clock } from "./clock.svelte";
  import { heat, stripAge, stripTitle, type CardKills } from "./kills";

  let { kills }: { kills: CardKills } = $props();
  const now = $derived(clock.now);
</script>

<div class="kills {heat(kills.latest_at, now)}" title={stripTitle(kills, now)}>
  <span class="count">{kills.count}</span>
  <span class="age">{stripAge(kills.latest_at, now)}</span>
</div>

<style>
  .kills {
    flex: none;
    width: 34px;
    display: grid;
    align-content: center;
    justify-items: center;
    border-left: 1px solid var(--border);
    background: color-mix(in srgb, var(--heat) 18%, var(--surface));
    color: var(--heat);
    line-height: 1.15;
  }

  .hot {
    --heat: var(--danger);
  }

  .warm {
    --heat: var(--eol-4h);
  }

  .cold {
    --heat: var(--muted);
  }

  .count {
    font-size: 15px;
    font-weight: 700;
  }

  .age {
    font-size: 10px;
  }
</style>
