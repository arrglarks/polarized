<script lang="ts">
  // PROTOTYPE (#390): the kill settings.
  import { proto } from "./kills.svelte";
  const look = $derived(proto.looks.settings);
  const rangeText = $derived(proto.range === 0 ? "Own system" : `${proto.range} ${proto.range === 1 ? "jump" : "jumps"}`);
  const mode = $derived(!proto.show ? "off" : proto.warn ? "warn" : "show");
  function setMode(m: string) {
    proto.show = m !== "off";
    if (m !== "off") proto.warn = m === "warn";
  }
  const step = (by: number) => (proto.range = Math.min(10, Math.max(0, proto.range + by)));
</script>

{#snippet stepper(off: boolean)}
  <div class="setting" class:off role="group" aria-label="Warning range">
    <span>Warning range</span>
    <div class="stepper">
      <button aria-label="Decrease warning range" disabled={off || proto.range === 0} onclick={() => step(-1)}>−</button>
      <output>{rangeText}</output>
      <button aria-label="Increase warning range" disabled={off || proto.range === 10} onclick={() => step(1)}>+</button>
    </div>
  </div>
{/snippet}

{#if look === "A"}
  <label class="switch"><input type="checkbox" bind:checked={proto.show} /> Show kills from zKillboard</label>
  <div class="sub">
    <label class="switch" class:off={!proto.show}><input type="checkbox" bind:checked={proto.warn} disabled={!proto.show} /> Warn about nearby kills</label>
    <div class="sub">
      {@render stepper(!proto.show || !proto.warn)}
      <label class="switch" class:off={!proto.show || !proto.warn}><input type="checkbox" bind:checked={proto.sound} disabled={!proto.show || !proto.warn} /> Play a sound</label>
      <label class="switch" class:off={!proto.show || !proto.warn}><input type="checkbox" bind:checked={proto.os} disabled={!proto.show || !proto.warn} /> Desktop notification when Polarized isn't in front</label>
    </div>
  </div>
{:else if look === "B"}
  <section class="b">
    <h2>Kills</h2>
    <label class="switch"><input type="checkbox" bind:checked={proto.show} /> Show kills from zKillboard</label>
    {#if proto.show}
      <label class="switch"><input type="checkbox" bind:checked={proto.warn} /> Warn about nearby kills</label>
      {#if proto.warn}
        <label class="slide"><span>Within <b>{rangeText.toLowerCase()}</b> of your characters</span>
          <input type="range" min="0" max="10" bind:value={proto.range} />
        </label>
        <label class="switch"><input type="checkbox" bind:checked={proto.sound} /> Sound</label>
        <label class="switch"><input type="checkbox" bind:checked={proto.os} /> Desktop notification <small>when Polarized isn't in front</small></label>
      {/if}
    {/if}
  </section>
{:else}
  <div class="choice">
    <span>Kills from zKillboard</span>
    <div class="chips" role="radiogroup" aria-label="Kills from zKillboard">
      {#each [["off", "Off"], ["show", "Show"], ["warn", "Show and warn"]] as [v, text] (v)}
        <button class="chip" role="radio" aria-checked={mode === v} onclick={() => setMode(v)}>{text}</button>
      {/each}
    </div>
  </div>
  {#if mode === "warn"}
    {@render stepper(false)}
    <div class="choice">
      <span>Warn with</span>
      <label class="switch"><input type="checkbox" checked disabled /> Notice on the map</label>
      <label class="switch"><input type="checkbox" bind:checked={proto.sound} /> Sound</label>
      <label class="switch"><input type="checkbox" bind:checked={proto.os} /> Desktop notification</label>
    </div>
  {/if}
{/if}

<style>
  .switch { display: flex; align-items: start; gap: 0.4rem; }
  .off { opacity: 0.5; }
  .sub { display: grid; gap: 0.5rem; padding-left: 1.3rem; }
  .setting { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.4rem; }
  .stepper { display: flex; align-items: center; gap: 0.4rem; }
  .stepper button { padding-inline: 0.6rem; }
  output { min-width: 5rem; text-align: center; font-variant-numeric: tabular-nums; }
  .slide { display: grid; gap: 0.2rem; }
  .b { padding-block: 0.75rem; border-block: 1px solid var(--border); }
  small { color: var(--muted); }
  .choice { display: grid; gap: 0.3rem; }
  .chips { display: flex; flex-wrap: wrap; gap: 0.3rem; }
</style>
