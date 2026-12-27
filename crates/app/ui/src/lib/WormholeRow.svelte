<!--
  A wormhole's row in the System panel's Wormholes section (spec #585 §2,
  §3): one line that is a button, and under it, once pressed, the fields to
  fill in or change. Which row is open is the panel's (`openRow.svelte.ts`),
  and what a row says comes from `systemWormholes.ts`.
-->
<script lang="ts">
  import { commands, type MapId, type RemovalTrigger } from "./bindings";
  import { inferredClassColour } from "./classColour";
  import ClassTag from "./ClassTag.svelte";
  import { clock } from "./clock.svelte";
  import { innerSurface } from "./closingSurface";
  import { claimantsText, conflictText } from "./conflict";
  import ConflictFix from "./ConflictFix.svelte";
  import EditableField from "./EditableField.svelte";
  import { focusIfLost, heldControl, type Focusable } from "./focusFallback";
  import KindIcon from "./KindIcon.svelte";
  import KindPicker from "./KindPicker.svelte";
  import LeadsToField from "./LeadsToField.svelte";
  import RemovalQuestion from "./RemovalQuestion.svelte";
  import { closesOnEsc } from "./sidePanel";
  import { kindOf, type SignatureKind } from "./signatureKind";
  import type { WormholeRow } from "./systemWormholes";
  import type { Shown } from "./unknown";
  import { connectionLabel, eolStageText, shortState } from "./wormhole";
  import { wormholeEdits } from "./wormholeEdits";
  import WormholeSide from "./WormholeSide.svelte";

  let {
    mapId,
    system,
    row,
    open,
    offered,
    run,
    onPress,
    onEsc,
    onKind,
    onClaim,
    onSelectSystem,
    onLeading,
    onError,
    afterRemoval,
    editing = $bindable(false),
  }: {
    mapId: MapId;
    /** The system the row is in. */
    system: number;
    row: WormholeRow;
    /** Whether its fields show. */
    open: boolean;
    /** Its signature is offered for removal (`RemovalOffers`). */
    offered: boolean;
    /** Runs an edit, reporting a refused one; says whether it worked. */
    run: (edit: () => Promise<unknown>) => Promise<boolean>;
    /** The row's button was pressed. */
    onPress: () => void;
    /** Esc in the opened row that nothing in it handled (W19). */
    onEsc: () => void;
    /** Writes its signature's kind at once. */
    onKind: (kind: SignatureKind) => void;
    /** Sends a claim for either end of its connection, or an un-claim. The
     * row stays open through it. */
    onClaim: (claim: () => Promise<string | null>) => Promise<unknown>;
    /** Selects a system, showing its panel. */
    onSelectSystem: (system: number) => void;
    /** Where it leads is about to be changed. */
    onLeading: () => void;
    /** Shows a refused at-once change in the notices. */
    onError: (e: unknown) => void;
    /** Where focus goes once its removal took the row. */
    afterRemoval: () => Focusable;
    /** Whether a field in it is being edited, so the panel's swap waits. */
    editing?: boolean;
  } = $props();

  const sig = $derived(row.sig);
  const edits = $derived(wormholeEdits(mapId, row.hole));
  /** Which of its fields are being edited. */
  const fieldsEditing = $state({ name: false, near: false, far: false });
  $effect(() => {
    editing = Object.values(fieldsEditing).some(Boolean);
  });
  // A row that has gone holds nothing back.
  $effect(() => () => {
    editing = false;
  });
  /** What the line ends in. */
  const brief = $derived(row.line && shortState(row.line, clock.now));
  /** The same in full, as the wormhole's own panel says it. */
  const inFull = $derived((row.line && connectionLabel(row.line, clock.now)) || undefined);
  const gone = $derived(brief?.life === "expired" || brief?.life === "collapsed");
  /** What removes it: its signature, or the connection of one with none. */
  const removal = $derived.by((): RemovalTrigger => {
    if (sig === null && row.hole.kind === "connection") {
      return { kind: "Connection", connection: row.hole.line.id };
    }
    return { kind: "Signature", system, sig_id: row.sigId ?? "" };
  });
  /** Runs an edit of where it leads. */
  function leadingRun(edit: () => Promise<unknown>): Promise<boolean> {
    onLeading();
    return run(edit);
  }

  const when = (ms: number) => new Date(ms).toLocaleString();

  const commitFields = innerSurface();
  const keydown = closesOnEsc(() => onEsc());

  /** Commits a field being edited in it, as before the row closes (W18).
   * Whether nothing uncommitted is left. */
  export function commit(): Promise<boolean> {
    return commitFields();
  }

  let button: HTMLButtonElement;
  let fields = $state<HTMLElement>();

  /** WebKit on macOS doesn't focus a clicked button, and Esc is only heard
   * from inside the row (rule 16). */
  function press() {
    button.focus();
    onPress();
  }

  // A push can take a control away with focus on it: Clear EOL once the
  // report is cleared, the conflict fix once it is settled. The row's button
  // is the nearest thing left (rule 21).
  let held: unknown = null;
  $effect.pre(() => {
    void row;
    held = fields ? heldControl(fields) : null;
  });
  $effect(() => {
    void row;
    if (held instanceof Element && !held.isConnected) focusIfLost(button);
    held = null;
  });
</script>

{#snippet shown(value: Shown)}
  {#if value.inferred}<i class="inferred">{value.text}</i>{:else}{value.text}{/if}
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="wormhole" class:open onkeydown={open ? keydown : undefined}>
  <button
    type="button"
    class="line"
    class:gone
    aria-expanded={open}
    bind:this={button}
    onclick={press}
  >
    <KindIcon kind="Wormhole" />
    <strong class:offered class:none={row.sigId === null}>{row.sigId ?? "no sig"}</strong>
    <span class="type">{#if row.holeType}{@render shown(row.holeType)}{:else}—{/if}</span>
    <span class="to">
      {#if row.hole.kind === "conflict"}
        <span class="name">{claimantsText(row.hole.claimants)}</span>
      {:else}
        {#if row.class?.inferred}
          <!-- As on a ghost card: a bare .class-tag, toned down, so the class
               keeps its inferred style inside it. -->
          <span class="class-tag" style:--class-colour={inferredClassColour(row.class.text)}
            >{@render shown(row.class)}</span
          >
        {:else if row.class}
          <ClassTag cls={row.class.text} />
        {/if}
        <span class="name">{row.far?.name ?? "?"}</span>
      {/if}
    </span>
    <span class="state">
      {#if row.warning}
        <!-- Facts about its wormhole that can't all be true (#261): the panel
             the row leads to says which. -->
        <span
          class="warn-mark"
          title={row.hole.kind === "conflict"
            ? conflictText(row.hole.claimants)
            : "The facts about this wormhole can't all be true"}>⚠</span
        >
      {/if}
      {#if brief}
        <span class="life-{brief.life}" title={inFull}
          >{#if brief.size}{@render shown(brief.size)}{#if brief.rest}{" · "}{/if}{/if}{brief.rest}</span
        >
      {/if}
    </span>
  </button>

  {#if open}
    <div class="opened" role="group" aria-label="Wormhole {row.sigId ?? `to ${row.far?.name}`}" bind:this={fields}>
      {#if sig && row.hole.kind === "conflict"}
        <div class="wide"><ConflictFix {mapId} {system} {sig} /></div>
      {:else}
        <span class="label">Leads to</span>
        <LeadsToField {mapId} {system} {sig} far={row.far} run={leadingRun} />
        <!-- One side component for a connection and an unknown system: a hole
             type being typed stays when the one becomes the other. -->
        {#if edits && (row.hole.kind === "connection" || row.hole.kind === "unknown")}
          <span class="label tall" aria-hidden={row.hole.kind === "connection"}>This side</span>
          <WormholeSide
            {mapId}
            side="this side"
            wormhole={row.hole.kind === "connection" ? row.hole.near : row.hole.unknown}
            edits={edits.near}
            {run}
            {onClaim}
            {onSelectSystem}
            {onError}
            bind:editing={fieldsEditing.near}
          />
        {:else}
          <span class="label">This side</span>
          <code>{row.sigId}</code>
        {/if}
        {#if row.hole.kind === "connection" && edits?.far}
          <span class="label tall" aria-hidden="true">Far side</span>
          <WormholeSide
            {mapId}
            side="the far side"
            wormhole={row.hole.far}
            edits={edits.far}
            systemName={row.far?.name}
            {run}
            {onClaim}
            {onSelectSystem}
            {onError}
            bind:editing={fieldsEditing.far}
          />
        {/if}
        {#if row.line?.size}
          <span class="label">Size</span>
          <span>{@render shown({ text: row.line.size, inferred: row.line.size_inferred })}</span>
        {/if}
        {#if sig?.eol_reported}
          <!-- Offered here too, as an unknown system its report expired
               can't be opened on the map (#113). -->
          <div class="wide eol">
            {eolStageText(sig.eol_reported.stage)} reported
            {when(sig.eol_reported.at)}
            <button
              type="button"
              onclick={() => run(() => commands.clearSignatureEol(mapId, system, sig.sig_id))}
              aria-label="Clear EOL on {sig.sig_id}">Clear EOL</button
            >
          </div>
        {/if}
      {/if}

      <!-- Each control below has its own name, signature included. -->
      {#if sig}
        <span class="label" aria-hidden="true">Name</span>
        <!-- One field for each signature: what is typed is that one's name. -->
        {#key sig.sig_id}
          <EditableField
            label="Name of {sig.sig_id}"
            labelHidden
            placeholder="Name"
            value={sig.name}
            onCommit={(v) => commands.setSignatureName(mapId, system, sig.sig_id, v)}
            bind:editing={fieldsEditing.name}
          />
        {/key}
        <span class="label" aria-hidden="true">Kind</span>
        <KindPicker
          label="Kind of {sig.sig_id}"
          kind={kindOf(sig.scan_group, sig.group)}
          named
          onPick={onKind}
        />
      {/if}
      <!-- A claimed signature previews its cascade removal, and its question
           takes the button's place; an unclaimed one is deleted at once with
           an undo (Rust decides which). A connection with no signature here
           always asks. -->
      <div class="wide ends">
        <RemovalQuestion trigger={removal} fallback={afterRemoval}>
          {#snippet control()}
            {#if removal.kind === "Connection"}
              {@const { connection } = removal}
              <button
                type="button"
                class="danger"
                onclick={() => run(() => commands.previewConnectionRemoval(mapId, connection, null))}
                >Remove…</button
              >
            {:else if sig}
              <button
                type="button"
                class="danger"
                onclick={() => run(() => commands.removeSignature(mapId, system, sig.sig_id))}
                aria-label="Remove {sig.sig_id}">Remove</button
              >
            {/if}
          {/snippet}
        </RemovalQuestion>
      </div>
    </div>
  {/if}
</div>

<style>
  .wormhole.open {
    border-radius: 6px;
    /* Not a border, which would push its columns out of line. */
    box-shadow: 0 0 0 1px var(--accent);
  }

  /* The columns line up down the list: all but the system's and the state's
     are of a set width. The system's gives way first, by cutting its name
     off; its class never is. */
  .line {
    display: grid;
    grid-template-columns: 1.15rem 3.75rem 2.35rem minmax(min-content, 1fr) auto;
    align-items: center;
    gap: 0.25rem;
    width: 100%;
    padding: 0.28rem 0.2rem;
    border: none;
    border-radius: 5px;
    background: none;
    font-size: 0.85rem;
    text-align: left;
  }

  .line:hover {
    background: var(--bg);
  }

  .open > .line {
    background: color-mix(in srgb, var(--accent) 20%, var(--surface));
  }

  /* Its hole can no longer exist, or is reported gone: kept, dimmed (spec
     #100 §2). The fields under it aren't. */
  .line.gone > * {
    opacity: 0.55;
  }

  strong {
    font-family: ui-monospace, monospace;
    white-space: nowrap;
  }

  strong.offered {
    text-decoration: line-through;
    color: var(--muted);
  }

  /* No signature is known for it here. */
  strong.none {
    font-family: inherit;
    font-weight: normal;
    color: var(--muted);
  }

  .type {
    color: var(--muted);
    white-space: nowrap;
  }

  .to {
    display: flex;
    align-items: baseline;
    gap: 0.25rem;
  }

  .to > :global(.class-tag) {
    flex: none;
  }

  /* No width of its own, so it takes what the others leave. */
  .name {
    flex: 1 1 0;
    width: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .state {
    color: var(--muted);
    font-size: 0.78rem;
    white-space: nowrap;
  }

  .state > [class^="life-"] {
    color: var(--life-colour, inherit);
  }

  .state > .warn-mark {
    color: var(--danger);
  }

  /* An inferred value: italic with a dotted underline (#258). */
  .inferred {
    text-decoration: underline dotted;
    text-underline-offset: 2px;
  }

  .opened {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.45rem 0.7rem;
    padding: 0.4rem 0.6rem 0.6rem;
    font-size: 0.85rem;
  }

  .label {
    color: var(--muted);
    font-size: 0.8rem;
  }

  /* Level with the first line of the side it names. */
  .label.tall {
    align-self: start;
    padding-top: 0.4rem;
  }

  .wide {
    grid-column: 1 / -1;
  }

  .eol {
    color: var(--muted);
  }

  .eol > button {
    padding: 0.1rem 0.5rem;
    color: var(--text);
  }

  .ends {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
  }

  /* Narrow for its text (as MapView's own rules): the system and the state
     go on a line of their own, and each field under its name. */
  @container (max-width: 14rem) {
    .line {
      display: flex;
      flex-wrap: wrap;
      gap: 0 0.15rem;
      padding-inline: 0.1rem;
      font-size: 0.7rem;
    }

    /* Ends the first line. */
    .line::before {
      content: "";
      order: 1;
      flex-basis: 100%;
    }

    .to {
      order: 2;
      flex: 1 1 0;
      min-width: min-content;
    }

    .state {
      order: 2;
      font-size: 0.65rem;
    }

    .opened {
      grid-template-columns: minmax(0, 1fr);
      gap: 0.2rem;
      padding-inline: 0.1rem;
    }

    .label.tall {
      padding-top: 0;
    }

    .wide {
      grid-column: 1;
    }
  }
</style>
