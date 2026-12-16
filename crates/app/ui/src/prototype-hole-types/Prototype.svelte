<script lang="ts">
  // PROTOTYPE (#251), throwaway: three ways to show possible and inferred
  // hole types, inferred class and size, and contradictions. Pick a case on
  // the left; switch variants with the pink bar or ← / →.
  import { SCENARIOS } from "./scenarios";
  import Switcher from "./Switcher.svelte";
  import VariantA from "./VariantA.svelte";
  import VariantB from "./VariantB.svelte";
  import VariantC from "./VariantC.svelte";

  const VARIANTS = [
    { key: "A", name: "Inline: field + chips" },
    { key: "B", name: "Facts with their source" },
    { key: "C", name: "Candidate table" },
  ];

  const params = new URLSearchParams(location.search);
  let variant = $state(params.get("variant") ?? "A");
  let scenarioId = $state(params.get("scenario") ?? "1");
  const scenario = $derived(SCENARIOS.find((s) => s.id === scenarioId) ?? SCENARIOS[0]);

  $effect(() => {
    const p = new URLSearchParams({ variant, scenario: scenarioId });
    history.replaceState(null, "", `?${p}`);
  });
</script>

<div class="frame">
  <nav>
    <p class="tag">PROTOTYPE #251</p>
    <ol>
      {#each SCENARIOS as s (s.id)}
        <li>
          <button class:on={s.id === scenarioId} onclick={() => (scenarioId = s.id)}>
            {s.id}. {s.title}
          </button>
        </li>
      {/each}
    </ol>
    <p class="story">{scenario.story}</p>
    <p class="note">Controls aren't wired to any rules: pick a case to see its state.</p>
  </nav>
  {#key `${variant}-${scenario.id}`}
    {#if variant === "A"}<VariantA s={scenario} />{/if}
    {#if variant === "B"}<VariantB s={scenario} />{/if}
    {#if variant === "C"}<VariantC s={scenario} />{/if}
  {/key}
</div>

<Switcher variants={VARIANTS} current={variant} onChange={(k) => (variant = k)} />

<style>
  .frame {
    display: grid;
    grid-template-columns: 250px 1fr;
    height: 100vh;
  }
  nav {
    padding: 0.75rem;
    border-right: 2px dashed #ff2d8a;
    overflow-y: auto;
    font-size: 0.85rem;
  }
  .tag {
    margin: 0 0 0.5rem;
    color: #ff2d8a;
    font-weight: 800;
  }
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 2px;
  }
  nav button {
    width: 100%;
    text-align: left;
    border: 1px solid transparent;
    background: none;
    padding: 4px 6px;
    border-radius: 6px;
    font: inherit;
    color: inherit;
    cursor: pointer;
  }
  nav button.on {
    border-color: #ff2d8a;
    background: var(--surface);
  }
  .story {
    margin: 0.75rem 0 0;
  }
  .note {
    color: var(--muted);
    font-style: italic;
  }

  /* The shared stage each variant fills: map stub and the home system's
     signature list on the left, the detail panel on the right. */
  :global(.stage) {
    display: grid;
    grid-template-columns: 1fr 360px;
    min-height: 0;
  }
  :global(.stage .left) {
    display: grid;
    grid-template-rows: auto 1fr;
    gap: 1rem;
    padding: 1rem;
    overflow-y: auto;
  }
  :global(.stage .map) {
    display: flex;
    align-items: center;
    gap: 0;
    min-height: 120px;
    padding: 1rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--bg);
  }
  :global(.stage .sys-card) {
    display: flex;
    width: 168px;
    height: 64px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
    font-size: 12px;
    overflow: hidden;
  }
  :global(.stage .sys-card .badge) {
    flex: none;
    width: 34px;
    display: grid;
    place-items: center;
    border-right: 1px solid var(--border);
    font-weight: 800;
    font-size: 11px;
  }
  :global(.stage .sys-card .body) {
    padding: 4px 6px;
    display: grid;
    align-content: center;
    gap: 2px;
    min-width: 0;
  }
  :global(.stage .sys-card.ghost) {
    border-style: dashed;
    border-color: var(--muted);
    background: none;
    color: var(--muted);
  }
  :global(.stage .edge) {
    flex: 1;
    max-width: 220px;
    position: relative;
    height: 2px;
    background: var(--muted);
  }
  :global(.stage .edge span) {
    position: absolute;
    left: 50%;
    top: -1.3rem;
    transform: translateX(-50%);
    white-space: nowrap;
    font-size: 12px;
    color: var(--muted);
  }
  :global(.stage .sigs) {
    align-self: start;
    max-width: 380px;
    padding: 0.75rem 1rem;
    border: 1px solid var(--border);
    border-radius: 8px;
    background: var(--surface);
  }
  :global(.stage .sigs h3) {
    margin: 0 0 0.4rem;
    font-size: 0.9rem;
  }
  :global(.stage .sigs .other) {
    color: var(--muted);
    font-size: 0.9rem;
    padding: 0.25rem 0;
    border-bottom: 1px solid var(--border);
  }
  :global(.stage aside) {
    display: grid;
    align-content: start;
    gap: 0.75rem;
    padding: 0.75rem 1rem 4rem;
    border-left: 1px solid var(--border);
    background: var(--surface);
    overflow-y: auto;
    font-size: 0.9rem;
  }
  :global(.stage aside h2) {
    margin: 0;
    font-size: 1.1rem;
  }
  :global(.stage aside h3) {
    margin: 0 0 0.3rem;
    font-size: 0.9rem;
  }
  :global(.stage input),
  :global(.stage select) {
    padding: 0.25rem 0.4rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    color: inherit;
    font: inherit;
  }
  :global(.stage code),
  :global(.stage .mono) {
    font-family: ui-monospace, monospace;
  }
  :global(.stage .muted) {
    color: var(--muted);
  }
</style>
