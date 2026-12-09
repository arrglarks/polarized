<script lang="ts">
  // The slim bar over the map while a cascade removal is previewed (#84
  // §6): what goes, then Remove or Cancel (Esc). From a paste, a second
  // button may remove only the missing signatures that take no systems.
  // When no home is reached, Keep ‹A› / Keep ‹B› replace Remove: each
  // previews its end on hover or focus, and a click confirms it. Rust holds
  // the preview; this only asks.
  import { commands, type MapId, type PasteScope, type PresenceEntry, type RemovalPreview } from "./bindings";
  import { removalHeadline, removalNotes, sparingLabel } from "./removal";

  let {
    mapId,
    removal,
    nameOf,
    characters,
    onError,
  }: {
    mapId: MapId;
    removal: RemovalPreview;
    nameOf: (systemId: number) => string;
    characters: PresenceEntry[];
    onError: (e: unknown) => void;
  } = $props();

  const headline = $derived(removalHeadline(removal, nameOf));
  const notes = $derived(removalNotes(removal, nameOf, characters));

  async function run(action: () => Promise<unknown>) {
    try {
      await action();
    } catch (e) {
      onError(e);
    }
  }

  const cancel = () => run(() => commands.cancelRemoval(mapId));
  const confirm = () => run(() => commands.confirmRemoval(mapId));

  function preview(keep: number) {
    if (removal.keep?.kept === keep) return;
    run(() => commands.previewConnectionRemoval(mapId, removal.connection, keep));
  }

  function keep(end: number) {
    run(async () => {
      await commands.previewConnectionRemoval(mapId, removal.connection, end);
      await commands.confirmRemoval(mapId);
    });
  }

  // A paste's Remove: Remove takes every missing signature, the second
  // button only those that take no systems. Each previews its set on
  // hover or focus, and a click confirms it.
  const sparing = $derived(sparingLabel(removal.paste));

  function previewPaste(scope: PasteScope) {
    const paste = removal.paste;
    if (!paste || paste.scope === scope) return Promise.resolve();
    return commands.previewMissingRemoval(mapId, removal.from, paste.missing, scope);
  }

  function removePaste(scope: PasteScope) {
    run(async () => {
      await previewPaste(scope);
      await commands.confirmRemoval(mapId);
    });
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && cancel()} />

<div class="bar" role="alertdialog" aria-label="Confirm removal">
  <div class="text">
    <strong>{headline}</strong>
    <span class="legend">
      <span class="swatch"></span> on the map
      {#each notes as note (note)}· {note}{/each}
    </span>
  </div>
  {#if removal.keep}
    {#each removal.keep.ends as end (end)}
      <button
        class="danger"
        class:chosen={removal.keep.kept === end}
        onmouseenter={() => preview(end)}
        onfocus={() => preview(end)}
        onclick={() => keep(end)}
      >
        Keep {nameOf(end)}
      </button>
    {/each}
  {:else if removal.paste && sparing}
    <button
      class="danger"
      class:chosen={removal.paste.scope === "All"}
      onmouseenter={() => run(() => previewPaste("All"))}
      onfocus={() => run(() => previewPaste("All"))}
      onclick={() => removePaste("All")}
    >
      Remove
    </button>
    <button
      class="danger"
      class:chosen={removal.paste.scope === "OnlySparing"}
      onmouseenter={() => run(() => previewPaste("OnlySparing"))}
      onfocus={() => run(() => previewPaste("OnlySparing"))}
      onclick={() => removePaste("OnlySparing")}
    >
      {sparing}
    </button>
  {:else}
    <button class="danger" onclick={confirm}>Remove</button>
  {/if}
  <button onclick={cancel}>Cancel <kbd>Esc</kbd></button>
</div>

<style>
  .bar {
    position: absolute;
    top: 0.75rem;
    left: 50%;
    transform: translateX(-50%);
    z-index: 10;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    max-width: calc(100% - 2rem);
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--danger);
    border-radius: 8px;
    background: var(--surface);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.15);
    font-size: 0.9rem;
  }

  .text {
    display: grid;
  }

  .legend {
    color: var(--muted);
    font-size: 0.8rem;
  }

  .swatch {
    display: inline-block;
    width: 0.8rem;
    height: 0.8rem;
    vertical-align: middle;
    border: 2px dashed var(--danger);
    border-radius: 3px;
  }

  button {
    white-space: nowrap;
  }

  .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: var(--surface);
  }

  .danger.chosen {
    outline: 2px solid var(--danger);
    outline-offset: 2px;
  }

  kbd {
    font-size: 0.75rem;
    color: var(--muted);
  }
</style>
