<script lang="ts">
  import { commands, type MapId, type SystemCard } from "./bindings";
  import type { Outline } from "./flow";
  import { canvas, type FocusFallback } from "./focusFallback";
  import SignaturePanel from "./SignaturePanel.svelte";
  import SystemSearch from "./SystemSearch.svelte";

  let {
    mapId,
    card,
    onClose,
    onError,
    onOutline,
    fallback,
  }: {
    mapId: MapId;
    card: SystemCard;
    onClose: () => void;
    onError: (e: unknown) => void;
    onOutline: (outline: Outline | null) => void;
    /** Settled by the map view once the panel may have gone. */
    fallback: FocusFallback;
  } = $props();

  let panel: HTMLElement;

  // The panel is keyed by system, so these start from the card once.
  // svelte-ignore state_referenced_locally
  let label = $state(card.label ?? "");
  // svelte-ignore state_referenced_locally
  let notes = $state(card.notes ?? "");
  const edited = $derived(
    label !== (card.label ?? "") || notes !== (card.notes ?? ""),
  );

  /** Runs an edit, reporting a refused one; says whether it worked, so a
   * form can stay open with its draft when it didn't (#294). */
  async function run(edit: () => Promise<unknown>): Promise<boolean> {
    try {
      await edit();
      return true;
    } catch (e) {
      onError(e);
      return false;
    }
  }

  /**
   * Runs a home or pin toggle. Its button stays, relabelled, so focus stays
   * on it; but Remove home or Unpin can take the system off the view and
   * close the panel, and then focus goes to the canvas (rule 21).
   */
  async function toggle(edit: () => Promise<unknown>) {
    fallback.leaving(panel, { openerContainer: canvas() });
    if (!(await run(edit))) fallback.cancel();
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    run(() => commands.setLabelAndNotes(mapId, card.id, label, notes));
  }
</script>

<aside aria-label="System {card.name}" bind:this={panel}>
  <header>
    <h2>{card.name}</h2>
    <button class="icon" onclick={onClose} aria-label="Close">×</button>
  </header>
  <p class="facts">
    {card.class ?? "Unknown class"}{card.region ? ` · ${card.region}` : ""}
    {#if card.effect}<br />{card.effect}{/if}
    {#if card.statics.length > 0}
      <br />Statics:
      {card.statics
        .map((s) => (s.class ? `${s.code} → ${s.class}` : s.code))
        .join(", ")}
    {/if}
  </p>

  <!-- One button per toggle, labelled with what pressing it will do, so
       focus stays on it across the change (spec #316 §15.2). -->
  <div class="actions">
    <button
      onclick={() =>
        toggle(() =>
          card.home
            ? commands.removeHome(mapId, card.id)
            : commands.addHome(mapId, card.id),
        )}
    >
      {card.home ? "Remove home" : "Make home"}
    </button>
    <button
      onclick={() =>
        toggle(() =>
          card.pinned
            ? commands.unpinSystem(mapId, card.id)
            : commands.pinSystem(mapId, card.id),
        )}
    >
      {card.pinned ? "Unpin" : "Pin"}
    </button>
  </div>

  <SignaturePanel {mapId} {card} {run} {onOutline} />

  <form onsubmit={save}>
    <label>
      Label
      <input bind:value={label} maxlength="40" />
    </label>
    <label>
      Notes
      <textarea bind:value={notes} rows="4"></textarea>
    </label>
    <button type="submit" disabled={!edited}>Save</button>
  </form>

  <section>
    <h3>Connect to</h3>
    <SystemSearch
      label="Connect to a system"
      onPick={(hit) => run(() => commands.connect(mapId, card.id, hit.id))}
    />
  </section>
</aside>

<style>
  aside {
    display: grid;
    align-content: start;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
    border-left: 1px solid var(--border);
    background: var(--surface);
    overflow-y: auto;
  }

  header {
    display: flex;
    align-items: center;
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: 1.15rem;
  }

  h3 {
    margin: 0 0 0.3rem;
    font-size: 0.9rem;
  }

  .facts {
    margin: 0;
    color: var(--muted);
    font-size: 0.9rem;
  }

  .actions {
    display: flex;
    gap: 0.5rem;
  }

  form {
    display: grid;
    gap: 0.5rem;
  }

  label {
    display: grid;
    gap: 0.2rem;
    font-size: 0.9rem;
  }

  input,
  textarea {
    padding: 0.3rem 0.5rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
    resize: vertical;
  }

  form button {
    justify-self: start;
  }
</style>
