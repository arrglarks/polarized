<!--
  A wormhole's row in the System panel's Wormholes section (spec #585 §2,
  §3): one line that is a button, and under it, once pressed, the fields to
  fill in or change. Which row is open is the panel's (`openRow.svelte.ts`),
  and what a row says comes from `systemWormholes.ts`.
-->
<script lang="ts">
  import {
    commands,
    type EolStage,
    type EveScoutState,
    type MapId,
    type MassState,
    type RemovalTrigger,
    type Size,
  } from "./bindings";
  import { inferredClassColour } from "./classColour";
  import ClassTag from "./ClassTag.svelte";
  import { clock } from "./clock.svelte";
  import { innerSurface } from "./closingSurface";
  import { claimantsText } from "./conflict";
  import ConflictFix from "./ConflictFix.svelte";
  import type { Claim } from "./connectionClaims.svelte";
  import EditableField from "./EditableField.svelte";
  import { checkedText } from "./eveScout";
  import EveScoutSource from "./EveScoutSource.svelte";
  import FieldWarning from "./FieldWarning.svelte";
  import { focusIfLost, heldControl, type Focusable } from "./focusFallback";
  import KindIcon from "./KindIcon.svelte";
  import KindPicker from "./KindPicker.svelte";
  import LeadsToField from "./LeadsToField.svelte";
  import RemovalQuestion from "./RemovalQuestion.svelte";
  import { closesOnEsc } from "./sidePanel";
  import { kindOf, type SignatureKind } from "./signatureKind";
  import { missingFrom, type WormholeRow } from "./systemWormholes";
  import Toggles from "./Toggles.svelte";
  import type { Shown } from "./unknown";
  import ValueSelect from "./ValueSelect.svelte";
  import {
    connectionLabel,
    eolStageText,
    firstSeenAt,
    MASS_LEFT,
    overriddenText,
    reportedText,
    shortState,
    toLocalInput,
  } from "./wormhole";
  import { wormholeEdits } from "./wormholeEdits";
  import WormholeSide from "./WormholeSide.svelte";

  const EOLS: { value: EolStage; text: string; name: string }[] = [
    { value: "Eol4h", text: "4h", name: eolStageText("Eol4h") },
    { value: "Eol1h", text: "1h", name: eolStageText("Eol1h") },
  ];
  const MASSES: { value: MassState; text: string; name: string }[] = [
    { value: "Reduced", text: MASS_LEFT.Reduced, name: "Mass reduced" },
    { value: "Critical", text: MASS_LEFT.Critical, name: "Mass critical" },
  ];

  let {
    mapId,
    system,
    row,
    classes,
    sizes,
    eveScout,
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
    /** The classes that can be set by hand, from the view (`MapView.classes`). */
    classes: string[];
    /** The sizes that can be set by hand, from the view (`MapView.sizes`). */
    sizes: Size[];
    /** How fresh EVE-Scout's feed is here: an import's Checked. */
    eveScout: EveScoutState;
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
    onClaim: (claim: Claim) => Promise<unknown>;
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

  const id = $props.id();
  const sig = $derived(row.sig);
  const edits = $derived(wormholeEdits(mapId, row.hole));
  const collapsed = $derived(row.hole.kind === "connection" && row.hole.line.collapsed);
  /** The EVE-Scout entry it is imported from, if it is. */
  const entry = $derived(row.hole.kind === "connection" ? row.hole.line.eve_scout_entry : null);
  /** Which of its fields are being edited. */
  const fieldsEditing = $state({ name: false, near: false, far: false, firstSeen: false });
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
  /** Why it has a ⚠ and what its dot stands for (W9, W10), as their tooltips
   * and the button's description; empty without one. */
  const warned = $derived(row.warnings.join(" "));
  const missing = $derived(missingFrom(row, clock.now).join(", "));
  const toFill = $derived(missing && `Missing: ${missing}`);
  const about = $derived([warned, toFill].filter(Boolean).join(" "));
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

  // A push can take a control away with focus on it: Collapsed once it is
  // marked, a warning's Clear, the conflict fix once it is settled. The row's
  // button is the nearest thing left (rule 21).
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

<!-- Why a field can't be set by hand (rule 32). -->
{#snippet given(field: "class" | "size")}
  <small id="{id}-{field}-given">from its type</small>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="wormhole" class:open onkeydown={open ? keydown : undefined}>
  <button
    type="button"
    class="line"
    class:gone
    aria-expanded={open}
    aria-describedby={about ? `${id}-about` : undefined}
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
        <span class="name" class:unknown={row.far === null}>{row.far?.name ?? "?"}</span>
      {/if}
    </span>
    <span class="state">
      {#if warned}<span class="warn-mark" title={warned} aria-hidden="true">⚠</span>{/if}
      {#if brief}
        <span class="life-{brief.life}" title={inFull}
          >{#if brief.size}{@render shown(brief.size)}{#if brief.rest}{" · "}{/if}{/if}{brief.rest}</span
        >
      {/if}
      <span class="dot" class:on={toFill} title={toFill || undefined} aria-hidden="true"></span>
    </span>
  </button>
  <!-- Out of the button, or it would be in its name too. -->
  <span id="{id}-about" hidden>{about}</span>

  {#if open}
    <div class="opened" role="group" aria-label="Wormhole {row.sigId ?? `to ${row.far?.name}`}" bind:this={fields}>
      {#if sig && row.hole.kind === "conflict"}
        <div class="wide"><ConflictFix {mapId} {system} {sig} /></div>
      {:else}
        <span class="label">Leads to</span>
        <LeadsToField {mapId} {system} {sig} far={row.far} run={leadingRun} />
        {#if row.hole.kind === "unknown" && edits?.setClass}
          {@const { unknown } = row.hole}
          {@const { setClass } = edits}
          <span class="label" aria-hidden="true">Class</span>
          <div class="control">
            <ValueSelect
              label="Class"
              labelHidden
              describedBy={unknown.class_given ? `${id}-class-given` : undefined}
              value={unknown.class}
              inferred={unknown.class_inferred}
              given={unknown.class_given}
              options={classes}
              onChange={setClass}
              {onError}
            />
            {#if unknown.class_given}{@render given("class")}{/if}
            {#if unknown.overridden_class !== null}
              <FieldWarning
                text={overriddenText("Class", unknown.overridden_class, unknown.class)}
                clear={unknown.overridden_class}
                onClear={() => run(() => setClass(null))}
              />
            {/if}
          </div>
        {/if}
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
        {#if row.line && edits && !collapsed}
          {@const { line } = row}
          {@const { eol, mass } = line.reported}
          {@const { setSize, setEol, setMass } = edits}
          <span class="label" aria-hidden="true">Size</span>
          <div class="control">
            <Toggles
              label="Size"
              options={sizes.map((value) => ({ value, text: value }))}
              value={line.size}
              inferred={line.size_inferred}
              disabled={line.size_given}
              describedBy={line.size_given ? `${id}-size-given` : undefined}
              onPick={(size) => run(() => setSize(size))}
            />
            {#if line.size_given}{@render given("size")}{/if}
            {#if line.overridden_size !== null}
              <FieldWarning
                text={overriddenText("Size", line.overridden_size, line.size)}
                clear={line.overridden_size}
                onClear={() => run(() => setSize(null))}
              />
            {/if}
          </div>
          <!-- An unknown system that its report expired can't be opened on
               the map, so this is where that is cleared (#113). -->
          <span class="label" aria-hidden="true">EOL</span>
          <div class="control">
            <Toggles
              label="EOL"
              options={EOLS}
              value={eol?.stage ?? null}
              badNews
              onPick={(stage) => run(() => setEol(stage))}
            />
            {#if eol}<small>{reportedText(when(eol.at), eol.by_eve_scout)}</small>{/if}
          </div>
          <span class="label" aria-hidden="true">Mass left</span>
          <div class="control">
            <Toggles
              label="Mass left"
              options={MASSES}
              value={mass?.mass ?? null}
              badNews
              onPick={(left) => run(() => setMass(left))}
            />
            {#if mass}<small>{reportedText(when(mass.at))}</small>{/if}
          </div>
        {/if}
        {#if row.line && edits}
          {@const { setFirstSeen } = edits}
          <span class="label" aria-hidden={setFirstSeen !== null}>First seen</span>
          {#if setFirstSeen}
            <div class="date">
              <EditableField
                label="First seen"
                labelHidden
                type="datetime-local"
                value={toLocalInput(row.line.first_seen)}
                onCommit={(text) => setFirstSeen(firstSeenAt(text))}
                bind:editing={fieldsEditing.firstSeen}
              />
            </div>
          {:else}
            <span>{when(row.line.first_seen)}</span>
          {/if}
        {/if}
        {#if entry !== null}
          <span class="label">Source</span>
          <EveScoutSource {entry} {onError} />
          <span class="label">Checked</span>
          <span>{checkedText(eveScout, clock.now)}</span>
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
        <div class="control">
          <KindPicker
            label="Kind of {sig.sig_id}"
            kind={kindOf(sig.scan_group, sig.group)}
            named
            onPick={onKind}
          />
          {#if row.kindWarning}<FieldWarning text={row.kindWarning} />{/if}
        </div>
      {/if}
      <!-- A claimed signature previews its cascade removal, and its question
           takes the button's place; an unclaimed one is deleted at once with
           an undo (Rust decides which). A connection with no signature here
           always asks. -->
      <div class="wide ends">
        {#if edits?.markCollapsed && !collapsed}
          {@const { markCollapsed } = edits}
          <button type="button" class="danger" onclick={() => run(markCollapsed)}>Collapsed</button>
        {/if}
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
     off; its class never is. Once no more than a letter or two of the name
     would be left, what doesn't fit goes on a line of its own instead. */
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.25rem;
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
    flex: none;
    width: 3.75rem;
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
    flex: none;
    width: 2.35rem;
    color: var(--muted);
    white-space: nowrap;
  }

  .to {
    display: flex;
    flex: 1 1 0;
    align-items: baseline;
    gap: 0.25rem;
    min-width: min-content;
  }

  .to > :global(.class-tag) {
    flex: none;
  }

  /* It takes what the others leave. */
  .name {
    flex: 1 1 0;
    width: 0;
    min-width: 2em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name.unknown {
    min-width: min-content;
  }

  .state {
    display: flex;
    align-items: baseline;
    gap: 0.25rem;
    margin-left: auto;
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

  /* Something is still to fill in. Without that it keeps its column. */
  .dot {
    flex: none;
    align-self: center;
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
  }

  .dot.on {
    background: var(--eol-4h);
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

  /* A control, what is said about it beside it, and its warning under it. */
  .control {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem 0.5rem;
  }

  .control > :global(:is(.warn, .disclosure)) {
    flex-basis: 100%;
  }

  .control :global(select) {
    padding-block: 0.1rem;
  }

  small {
    color: var(--muted);
    font-size: 0.75rem;
  }

  .ends {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.4rem;
  }

  /* A date can't wrap: without room for it beside its name, it goes under
     that. */
  @container (max-width: 18rem) {
    .date {
      grid-column: 1 / -1;
    }
  }

  /* Narrow for its text (as MapView's own rules): the system and the state
     go on a line of their own, and each field under its name. */
  @container (max-width: 14rem) {
    .line {
      position: relative;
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

    strong,
    .type {
      width: auto;
    }

    .to {
      order: 2;
    }

    /* Closer together, to fit beside the class with a ⚠ too. */
    .state {
      order: 2;
      gap: 0.1rem;
      font-size: 0.65rem;
      word-spacing: -0.2em;
    }

    /* At the end of the first line, which has no room to give it. */
    .dot {
      position: absolute;
      top: 0.65rem;
      right: 0.1rem;
      width: 0.35rem;
      height: 0.35rem;
    }

    .opened {
      grid-template-columns: minmax(0, 1fr);
      gap: 0.2rem;
      padding-inline: 0.1rem;
    }

    .label.tall {
      padding-top: 0;
    }

    .date,
    .wide {
      grid-column: 1;
    }

    .control > :global(.toggles > button) {
      padding-inline: 0.25rem;
    }
  }
</style>
