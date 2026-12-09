<script lang="ts">
  // PROTOTYPE (#67) variant C: the map is the confirmation. The subtree is
  // struck out in red on the canvas; a slim bar over it says how much and
  // asks once. Esc cancels. From a paste, a second button removes only the
  // signatures that take nothing with them.
  import { cancel, confirm, plural, type Pending } from "./state.svelte";

  let { pending }: { pending: Pending } = $props();
  const p = $derived(pending.preview);
  /** The signatures whose removal takes no system with it. */
  const safe = $derived(
    pending.sigIds.filter(
      (id) => p.roots.find((r) => r.sig_id === id)?.far_survives ?? true,
    ),
  );

  const headline = $derived.by(() => {
    const what =
      pending.sigIds.length === 1
        ? `${pending.sigIds[0]} (to ${p.roots[0]?.far})`
        : plural(pending.sigIds.length, "signature");
    if (p.systems.length === 0)
      return `Removing ${what} takes only the connection to ${p.roots.map((r) => r.far).join(", ")}`;
    return `Removing ${what} hides ${plural(p.systems.length, "system")} and ${plural(p.connections.length, "connection")}`;
  });
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && cancel()} />

<div class="banner" role="alertdialog" aria-label="Confirm removal">
  <div class="text">
    <strong>{headline}</strong>
    <span class="legend">
      <span class="swatch"></span> on the map
      {#each p.lonely_pins as pin (pin)}· ◆ {pin} stays alone{/each}
      {#each p.characters as c (c.name)}· <span class="warn">⚠ {c.name} is inside</span>{/each}
    </span>
  </div>
  <button class="danger" onclick={() => confirm()}>Remove</button>
  {#if pending.from === "paste" && safe.length > 0 && safe.length < pending.sigIds.length}
    <button onclick={() => confirm(safe)}>Only {safe.join(", ")}</button>
  {/if}
  <button onclick={cancel}>Cancel <kbd>Esc</kbd></button>
</div>

<style>
  .banner {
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
  .warn {
    color: var(--eol);
  }
  .danger {
    border-color: var(--danger);
    background: var(--danger);
    color: var(--surface);
  }
  button {
    white-space: nowrap;
  }
  kbd {
    font-size: 0.75rem;
    color: var(--muted);
  }
</style>
