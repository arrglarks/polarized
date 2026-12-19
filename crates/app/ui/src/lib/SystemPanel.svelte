<script lang="ts">
  import { commands, type ConnectionLine, type MapId, type SystemCard } from "./bindings";
  import ConnectionsSection from "./ConnectionsSection.svelte";
  import EditableField from "./EditableField.svelte";
  import type { Outline } from "./flow";
  import { closesOnEsc, panelSurface, reportingRun } from "./sidePanel";
  import { canvas, type FocusFallback } from "./focusFallback";
  import SignaturePanel from "./SignaturePanel.svelte";
  import SystemSearch from "./SystemSearch.svelte";
  import { classColour } from "./classColour";

  let {
    mapId,
    card,
    connections,
    nameOf,
    onOpenConnection,
    onClose,
    onError,
    onOutline,
    editing = $bindable(false),
    fallback,
  }: {
    mapId: MapId;
    card: SystemCard;
    /** Every connection on the map, folded away or not: the Connections
     * section lists those at this system. */
    connections: ConnectionLine[];
    nameOf: (systemId: number) => string;
    /** Opens a connection's panel from its row (rule 34). */
    onOpenConnection: (connectionId: string) => void;
    onClose: () => void;
    onError: (e: unknown) => void;
    onOutline: (outline: Outline | null) => void;
    /** Whether a field in the panel is being edited, so the panel's swap
     * can wait for it (rule 6). */
    editing?: boolean;
    /** Settled by the map view once the panel may have gone. */
    fallback: FocusFallback;
  } = $props();

  let panel: HTMLElement;

  let labelEditing = $state(false);
  let notesEditing = $state(false);
  let signaturesEditing = $state(false);
  $effect(() => {
    editing = labelEditing || notesEditing || signaturesEditing;
  });

  const commitFields = panelSurface();
  const keydown = closesOnEsc(() => onClose());
  const run = reportingRun((e) => onError(e));

  /** Commits a field being edited, as the panel does before it closes or
   * swaps (rule 5). Whether nothing uncommitted is left. */
  export function commit(): Promise<boolean> {
    return commitFields();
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
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside aria-label="System {card.name}" onkeydown={keydown} bind:this={panel}>
  <header>
    <!-- Focus lands here from code, when a Connection panel over it closes
         and its connection has no row here. -->
    <h2 tabindex="-1">{card.name}</h2>
    <button class="icon" onclick={onClose} aria-label="Close">×</button>
  </header>
  <p class="facts">
    {#if card.class}
      <span class="class-tag" style:--class-colour={classColour(card.class)}>{card.class}</span>
    {:else}Unknown class{/if}{card.region ? ` · ${card.region}` : ""}
    {#if card.effect}<br />{card.effect}{/if}
    {#if card.statics.length > 0}
      <br />Statics:
      {#each card.statics as s, i (s.code)}{i > 0 ? ", " : " "}{s.code}{#if s.class}{" → "}<span
            class="class-tag"
            style:--class-colour={classColour(s.class)}>{s.class}</span
          >{/if}{/each}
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

  <ConnectionsSection
    system={card.id}
    {connections}
    {nameOf}
    onOpen={onOpenConnection}
    {onOutline}
  />

  <SignaturePanel
    {mapId}
    {card}
    {run}
    {onError}
    {onOutline}
    commitPanel={commit}
    bind:editing={signaturesEditing}
  />

  <div class="fields">
    <EditableField
      label="Label"
      value={card.label}
      maxlength={40}
      onCommit={(v) => commands.setLabel(mapId, card.id, v)}
      bind:editing={labelEditing}
    />
    <EditableField
      label="Notes"
      value={card.notes}
      multiline
      onCommit={(v) => commands.setNotes(mapId, card.id, v)}
      bind:editing={notesEditing}
    />
  </div>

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

  .fields {
    display: grid;
    gap: 0.5rem;
  }
</style>
