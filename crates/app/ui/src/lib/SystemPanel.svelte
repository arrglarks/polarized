<script lang="ts">
  import {
    commands,
    type EveScoutState,
    type MapId,
    type MapView,
    type SystemCard,
    type SystemKills,
  } from "./bindings";
  import EditableField from "./EditableField.svelte";
  import type { Outline } from "./flow";
  import { closesOnEsc, panelSurface, reportingRun } from "./sidePanel";
  import { canvas, type FocusFallback } from "./focusFallback";
  import { keepFocusWhenHidden } from "./leavingControl.svelte";
  import RecentKills from "./RecentKills.svelte";
  import SignaturePanel from "./SignaturePanel.svelte";
  import SystemSearch from "./SystemSearch.svelte";
  import ClassTag from "./ClassTag.svelte";

  let {
    mapId,
    card,
    view,
    eveScout,
    kills,
    mayEditHomes,
    privateDestination,
    onClose,
    onError,
    onOutline,
    onOpenUnknown,
    onSelectSystem,
    editing = $bindable(false),
    fallback,
  }: {
    mapId: MapId;
    card: SystemCard;
    /** The map's view, for the system's wormholes. */
    view: MapView;
    /** How fresh EVE-Scout's feed is here, for an imported connection. */
    eveScout: EveScoutState;
    /** Its recent kills, if it had any. */
    kills: SystemKills | undefined;
    /** Whether this member can add and remove homes (ADR 0018); if not, the
     * home toggle isn't shown. */
    mayEditHomes: boolean;
    /** Whether it is on this installation's own Destinations list. */
    privateDestination: boolean;
    onClose: () => void;
    onError: (e: unknown) => void;
    onOutline: (outline: Outline | null) => void;
    /** Says which unknown system's row is open, by `unknownKey`. */
    onOpenUnknown: (key: string | null) => void;
    /** Selects another system, showing its panel in this one's place. */
    onSelectSystem: (system: number) => void;
    /** Whether a field in the panel is being edited, so the panel's swap
     * can wait for it (rule 6). */
    editing?: boolean;
    /** Settled by the map view once the panel may have gone. */
    fallback: FocusFallback;
  } = $props();

  let panel: HTMLElement;
  let signatures: SignaturePanel;
  let homeToggle = $state<HTMLButtonElement>();
  let pinToggle = $state<HTMLButtonElement>();
  keepFocusWhenHidden(
    () => mayEditHomes,
    () => homeToggle,
    () => pinToggle,
  );
  let removeButton = $state<HTMLButtonElement>();
  keepFocusWhenHidden(
    () => card.can_remove,
    () => removeButton,
    () => pinToggle,
  );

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

  /** Opens a wormhole's row, for a click on its unknown system. */
  export function openRow(sigId: string): Promise<void> {
    return signatures.openRow(sigId);
  }

  /**
   * Runs a home or pin toggle, or Remove system. A toggle's button stays,
   * relabelled, so focus stays on it; but Remove home, Unpin or Remove
   * system can take the system off the view and close the panel, and then
   * focus goes to the canvas (rule 21).
   */
  async function act(edit: () => Promise<unknown>) {
    fallback.leaving(panel, { openerContainer: canvas() });
    if (!(await run(edit))) fallback.cancel();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside aria-label="System {card.name}" onkeydown={keydown} bind:this={panel}>
  <header>
    <!-- Focus lands here from code, when a Connection panel over it closes
         or its "In X" leads here (rule 34). -->
    <h2 tabindex="-1">{card.name}</h2>
    <button class="icon" onclick={onClose} aria-label="Close">×</button>
  </header>
  <p class="facts">
    {#if card.class}<ClassTag cls={card.class} />{:else}Unknown class{/if}{card.region
      ? ` · ${card.region}`
      : ""}
    {#if card.effect}<br />{card.effect}{/if}
    {#if card.statics.length > 0}
      <br />Statics:
      {#each card.statics as s, i (s.code)}
        {s.code}{#if s.class}{" → "}<ClassTag cls={s.class} />{/if}{#if i <
          card.statics.length - 1},{/if}
      {/each}
    {/if}
  </p>

  <!-- One button per toggle, labelled with what pressing it will do, so
       focus stays on it across the change (spec #316 §15.2). -->
  <div class="actions">
    {#if mayEditHomes}
      <button
        bind:this={homeToggle}
        onclick={() =>
          act(() =>
            card.home
              ? commands.removeHome(mapId, card.id)
              : commands.addHome(mapId, card.id),
          )}
      >
        {card.home ? "Remove home" : "Make home"}
      </button>
    {/if}
    <button
      bind:this={pinToggle}
      onclick={() =>
        act(() =>
          card.pinned
            ? commands.unpinSystem(mapId, card.id)
            : commands.pinSystem(mapId, card.id),
        )}
    >
      {card.pinned ? "Unpin" : "Pin"}
    </button>
    <!-- For the private list only, and with no undo toast: pressing it again
         undoes it (spec #614 L12). -->
    <button
      onclick={() =>
        run(() =>
          privateDestination
            ? commands.removePrivateDestination(card.id, false)
            : commands.addPrivateDestination(card.id),
        )}
    >
      {privateDestination ? "Remove destination" : "Make destination"}
    </button>
    <!-- Only for a system nothing else keeps on the map (#582). -->
    {#if card.can_remove}
      <button
        class="danger"
        bind:this={removeButton}
        onclick={() => act(() => commands.removeSystem(mapId, card.id))}
      >
        Remove system
      </button>
    {/if}
  </div>

  <SignaturePanel
    {mapId}
    {card}
    {view}
    {eveScout}
    {run}
    {onError}
    {onOutline}
    {onOpenUnknown}
    {onSelectSystem}
    commitPanel={commit}
    bind:editing={signaturesEditing}
    bind:this={signatures}
  />

  <RecentKills system={card.id} {kills} {run} />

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
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .fields {
    display: grid;
    gap: 0.5rem;
  }
</style>
